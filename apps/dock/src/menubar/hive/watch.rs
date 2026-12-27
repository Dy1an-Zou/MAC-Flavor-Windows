//! One read-only watcher shared by every display. No I/O on the UI thread.
//! Idle: one SQLite data_version and file stats. No per-frame window messages.
use super::{
    life::{Preferences, Rooms},
    links::Links,
    model::{Activity, Choice, Selection, Snapshot, State, label},
    tail::Tail,
};
use muelle_shell::codex::{Index, Thread, index_file};
use std::{
    collections::{HashMap, HashSet},
    env,
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex, PoisonError,
        atomic::{AtomicBool, AtomicI64, AtomicUsize, Ordering},
        mpsc::{self, Receiver, Sender},
    },
    thread,
    time::{Duration, Instant},
};
use windows::Win32::{
    Foundation::{HWND, LPARAM, WPARAM},
    UI::WindowsAndMessaging::PostMessageW,
};

pub(super) enum Command {
    Task(Option<String>),
    Follow(String, Option<String>),
    Refresh,
    Wake,
    SaveRoom,
}

#[derive(Default)]
struct Shared {
    state: Mutex<Arc<Snapshot>>,
    rooms: Rooms,
    panels: AtomicUsize,
    displays: AtomicUsize,
    deadline: AtomicI64,
    queued: AtomicBool,
}

#[derive(Clone)]
pub(super) struct Feed {
    shared: Arc<Shared>,
    tx: Sender<Command>,
}
/// One lease per visible capsule. Hidden or crowded displays do not
/// keep the worker polling SQLite or opening rollout files.
pub(super) struct Visible(Feed);
impl Drop for Visible {
    fn drop(&mut self) {
        if self.0.shared.displays.fetch_sub(1, Ordering::AcqRel) == 1 {
            self.0.command(Command::Wake);
        }
    }
}

pub(super) struct Open(Arc<Shared>);
impl Drop for Open {
    fn drop(&mut self) {
        self.0.panels.fetch_sub(1, Ordering::Relaxed);
    }
}
impl Feed {
    pub fn start(hwnd: isize) -> Option<Self> {
        if cfg!(test) || env::var_os("MUELLE_DISABLE_HIVE").is_some() {
            return None;
        }
        let home = env::var_os("CODEX_HOME")
            .filter(|s| !s.is_empty())
            .map(PathBuf::from)
            .or_else(|| env::var_os("USERPROFILE").map(|p| PathBuf::from(p).join(".codex")))?;
        let shared = Arc::new(Shared::default());
        let (tx, rx) = mpsc::channel();
        let inner = shared.clone();
        thread::Builder::new()
            .name("muelle-hive".into())
            .spawn(move || run(home, hwnd, inner, rx))
            .ok()?;
        Some(Self { shared, tx })
    }
    pub fn command(&self, cmd: Command) {
        let _ = self.tx.send(cmd);
    }
    pub fn preferences(&self) -> (Preferences, bool) {
        self.shared.rooms.current()
    }
    pub fn save_room(&self, prefs: Preferences) {
        self.shared.rooms.change(prefs);
        self.command(Command::SaveRoom);
    }
    pub fn snapshot(&self) -> Arc<Snapshot> {
        self.shared.queued.store(false, Ordering::Release);
        self.shared
            .state
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
    pub fn show(&self) -> Visible {
        if self.shared.displays.fetch_add(1, Ordering::AcqRel) == 0 {
            self.command(Command::Wake);
        }
        Visible(self.clone())
    }
    pub fn open(&self) -> Open {
        self.shared.panels.fetch_add(1, Ordering::Relaxed);
        self.command(Command::Wake);
        Open(self.shared.clone())
    }
    pub fn wake_at(&self, ms: i64) {
        self.shared.deadline.fetch_max(ms, Ordering::Relaxed);
        self.command(Command::Wake);
    }
}

/// Rebuild the task picker only when SQLite's rows actually change. The
/// counts and the selected tree share the same bounded, cycle-safe traversal.
#[derive(Default)]
struct Directory {
    choices: Arc<[Choice]>,
    members: HashMap<String, HashSet<String>>,
}

impl Directory {
    fn from_rows(rows: &[Thread]) -> Self {
        let mut children: HashMap<&str, Vec<&str>> = HashMap::new();
        for row in rows.iter().filter(|r| {
            (r.path.starts_with("/root/") || r.path.starts_with("/task/")) && !r.parent.is_empty()
        }) {
            children.entry(&row.parent).or_default().push(&row.id);
        }
        let mut result = Self::default();
        let mut choices = Vec::new();
        for row in rows
            .iter()
            .filter(|r| r.parent.is_empty() && !r.independent)
        {
            let mut queue = vec![row.id.as_str()];
            let mut ids = HashSet::from([row.id.clone()]);
            let mut index = 0;
            while index < queue.len() && queue.len() < 96 {
                if let Some(next) = children.get(queue[index]) {
                    for &id in next {
                        if ids.insert(id.to_owned()) {
                            queue.push(id);
                            if queue.len() == 96 {
                                break;
                            }
                        }
                    }
                }
                index += 1;
            }
            let mut name = label(&row.name);
            if name.is_empty() {
                name = format!(
                    "未命名任务 · {}",
                    row.id.chars().take(8).collect::<String>()
                );
            }
            choices.push(Choice {
                id: row.id.clone(),
                name,
                workers: ids.len() - 1,
            });
            result.members.insert(row.id.clone(), ids);
        }
        choices.sort_by(|a, b| b.id.cmp(&a.id));
        result.choices = choices.into();
        result
    }
}

#[test]
fn picker_counts_nested_workers_once_and_excludes_unrelated_rows() {
    let row = |id: &str, parent: &str, path: &str| Thread {
        id: id.to_owned(),
        independent: false,
        parent: parent.to_owned(),
        path: path.to_owned(),
        name: String::new(),
        rollout: PathBuf::new(),
        updated: 0,
    };
    let tree = Directory::from_rows(&[
        row("root", "", "/root"),
        row("child", "root", "/root/c"),
        row("nested", "child", "/root/c/n"),
        row("child", "nested", "/root/c"),
        row("hidden", "root", "/somewhere"),
    ]);
    assert_eq!(tree.choices[0].workers, 2);
    assert_eq!(tree.members["root"].len(), 3);
}

fn same_tree(a: &[Thread], b: &[Thread]) -> bool {
    a.len() == b.len()
        && a.iter().zip(b).all(|(a, b)| {
            a.id == b.id
                && a.name == b.name
                && a.path == b.path
                && a.parent == b.parent
                && a.independent == b.independent
        })
}

// Each event owns two strings. Only copy the 24 records that can appear in
// a snapshot, even if all 96 members have reached their history limit.
fn latest_events<'a>(events: impl Iterator<Item = &'a Activity>) -> Vec<Activity> {
    let mut top: Vec<&Activity> = Vec::with_capacity(24);
    for event in events {
        if top.len() == 24 {
            if event.at <= top[23].at {
                continue;
            }
            top.pop();
        }
        let position = top.partition_point(|e| e.at >= event.at);
        top.insert(position, event);
    }
    top.into_iter().cloned().collect()
}

#[test]
fn visible_event_history_matches_a_stable_sort_with_ties() {
    use super::model::Action;
    let mut all: Vec<_> = (0..96 * 24)
        .map(|n| Activity::new(n % 37, Action::Message, &n.to_string(), "/root"))
        .collect();
    let visible = latest_events(all.iter());
    all.sort_by_key(|e| std::cmp::Reverse(e.at));
    assert_eq!(visible, &all[..24]);
    assert!(latest_events(std::iter::empty()).is_empty());
}

struct Reader {
    index: Index,
    links: Links,
    sessions: PathBuf,
    rows: Vec<Thread>,
    directory: Directory,
    tails: HashMap<String, Tail>,
    version: Option<i64>,
    last_query: Instant,
    handoff: Option<i64>,
    pub selection: Selection,
}
impl Reader {
    fn open(home: &Path) -> Option<Self> {
        Some(Self {
            index: Index::open(&index_file(home)?)?,
            links: Links::default(),
            sessions: home.join("sessions").canonicalize().ok()?,
            rows: Vec::new(),
            directory: Directory::default(),
            tails: HashMap::new(),
            version: None,
            last_query: Instant::now(),
            handoff: None,
            selection: Selection::default(),
        })
    }

    fn apply(&mut self, command: Command) {
        match command {
            Command::Task(id) => self.selection.root = id,
            Command::Follow(root, Some(id)) => {
                self.selection.root = Some(root.clone());
                self.selection.pins.insert(root, id);
            }
            Command::Follow(root, None) => {
                self.selection.pins.remove(&root);
            }
            Command::Refresh | Command::Wake | Command::SaveRoom => {}
        }
    }

    fn update(&mut self, force: bool, running: bool) -> Option<bool> {
        let now = chrono::Utc::now().timestamp_millis();
        let expired = self.handoff.is_some_and(|until| until <= now);
        let mut dirty = force || expired;
        if dirty
            || self.version.is_none()
            || self.last_query.elapsed() >= Duration::from_secs(if running { 2 } else { 3 })
        {
            self.last_query = Instant::now();
            let version = self.index.revision()?;
            if dirty || self.version != Some(version) {
                let mut rows = self.index.directory()?;
                self.links.resolve(&self.sessions, &mut rows);
                self.version = Some(version);
                let changed = rows != self.rows;
                if changed {
                    // Updating only a timestamp has no
                    // effect on worker counts. Reuse immutable picker entries.
                    if !same_tree(&rows, &self.rows) {
                        self.directory = Directory::from_rows(&rows);
                    }
                    self.rows = rows;
                }
                if changed || dirty {
                    self.choose_tree(force);
                    dirty = true;
                }
            }
        }
        for tail in self.tails.values_mut() {
            if dirty || tail.member.queen || tail.member.state != State::Done {
                dirty |= tail.refresh();
            }
        }
        Some(dirty)
    }

    fn choose_tree(&mut self, force: bool) {
        // Parallel threads update this index every few seconds. Keep a
        // live camera steady instead of re-opening multi-MiB files on each
        // reordering. A user selection or an archived thread overrides it.
        let now = chrono::Utc::now().timestamp_millis();
        let keep = self.tails.values().find(|t| t.member.queen).filter(|t| {
            !force
                && (t.member.state == State::Working
                    || t.member.resting_until(now).is_some()
                    || self.handoff.is_some_and(|until| until > now))
        });
        let chosen = self
            .selection
            .root
            .as_ref()
            .or_else(|| keep.map(|t| &t.member.id));
        let root = self
            .rows
            .iter()
            .find(|r| {
                r.parent.is_empty()
                    && !r.independent
                    && Some(&r.id) == chosen
                    && (self.selection.root.is_some() || r.updated > (now / 1000) - 120)
            })
            .or_else(|| {
                self.selection.root = None;
                self.rows
                    .iter()
                    .find(|r| r.parent.is_empty() && !r.independent)
            });
        let Some(root) = root else {
            self.tails.clear();
            return;
        };
        let Some(ids) = self.directory.members.get(&root.id) else {
            return;
        };
        self.tails.retain(|id, _| ids.contains(id));
        for row in self.rows.iter().filter(|row| ids.contains(&row.id)) {
            let need = self.tails.get(&row.id).is_none_or(|t| {
                t.member.state == State::Offline
                    || (force && t.member.state == State::Unknown)
                    || (!t.member.queen && t.member.path != row.path)
            });
            if need {
                let controller = if row.independent {
                    self.rows.iter().find(|p| p.id == row.parent).map(|p| {
                        if p.id == root.id {
                            "/root".to_owned()
                        } else {
                            p.path.clone()
                        }
                    })
                } else {
                    None
                };
                self.tails.insert(
                    row.id.clone(),
                    Tail::new(row, &self.sessions, row.id == root.id, controller),
                );
            } else if !row.name.is_empty()
                && row.independent
                && let Some(t) = self.tails.get_mut(&row.id)
            {
                t.member.name = label(&row.name);
            }
        }
    }

    fn snapshot(&mut self) -> Snapshot {
        let mut view = Snapshot {
            online: true,
            automatic: self.selection.root.is_none(),
            ..Snapshot::default()
        };
        view.choices.clone_from(&self.directory.choices);
        view.selected = view
            .choices
            .iter()
            .position(|choice| self.tails.contains_key(&choice.id))
            .unwrap_or(0);
        view.members = self.tails.values().map(|t| t.member.clone()).collect();
        let initial = self
            .rows
            .iter()
            .filter(|r| r.independent && self.tails.contains_key(&r.id))
            .filter_map(|r| {
                let parent = &self.tails.get(&r.parent)?.member.path;
                self.links.dispatch(&r.id, parent, &r.path)
            })
            .collect::<Vec<_>>();
        view.events = latest_events(
            self.tails
                .values()
                .flat_map(|t| &t.events)
                .chain(initial.iter()),
        );
        if view
            .members
            .iter()
            .any(|m| m.queen && m.state == State::Offline)
        {
            view.online = false;
        }

        view.members
            .sort_by(|a, b| b.queen.cmp(&a.queen).then(a.id.cmp(&b.id)));
        view.reconcile(&mut self.selection);
        let now = chrono::Utc::now().timestamp_millis();
        self.handoff = [view.current(), view.members.first()]
            .into_iter()
            .flatten()
            .filter_map(|m| m.resting_until(now))
            .max();
        view
    }
}

fn run(home: PathBuf, hwnd: isize, shared: Arc<Shared>, rx: Receiver<Command>) {
    let room_path = muelle_config::default_path().with_file_name("hive-life.json");
    shared.rooms.load(&room_path);
    let mut reader: Option<Reader> = None;
    let mut force = true;
    let mut tick = 0;
    let mut working = false;
    let mut missing = 0;
    loop {
        // Suspending retains the user's task selection. Reactivation wakes
        // immediately, with one refresh to account for any missed changes.
        if shared.displays.load(Ordering::Acquire) == 0 {
            match rx.recv() {
                Ok(Command::SaveRoom) => {
                    shared.rooms.save(&room_path);
                    continue;
                }
                Ok(cmd) => {
                    if let Some(r) = reader.as_mut() {
                        r.apply(cmd);
                    }
                    force = true;
                    continue;
                }
                Err(_) => break,
            }
        }
        let now = chrono::Utc::now().timestamp_millis();
        let open = shared.panels.load(Ordering::Relaxed) > 0;
        let mut send = open && now / 1000 != tick;
        tick = now / 1000;
        let deadline = shared.deadline.load(Ordering::Relaxed);
        if deadline != 0 && deadline <= now {
            let _ =
                shared
                    .deadline
                    .compare_exchange(deadline, 0, Ordering::Relaxed, Ordering::Relaxed);
            send = true;
        }
        if reader.is_none() {
            reader = Reader::open(&home)
        }
        let next = match reader.as_mut().and_then(|r| r.update(force, working)) {
            Some(dirty) => {
                missing = 0;
                dirty
                    .then(|| reader.as_mut().map(Reader::snapshot))
                    .flatten()
            }
            None => {
                missing += 1;
                if missing >= 2 {
                    reader = None;
                    Some(Snapshot::default())
                } else {
                    None
                }
            }
        };
        if let Some(state) = next {
            working = state.members.iter().any(|m| m.state == State::Working);
            let mut slot = shared.state.lock().unwrap_or_else(PoisonError::into_inner);
            if **slot != state {
                *slot = Arc::new(state);
                send = true
            }
        }
        if send && !shared.queued.swap(true, Ordering::AcqRel) {
            // SAFETY: Value-only wakeup to the primary bar. No worker-owned
            // pointer is sent and the HWND is never dereferenced.
            if unsafe {
                PostMessageW(
                    Some(HWND(hwnd as *mut _)),
                    super::super::HIVE_CHANGED,
                    WPARAM(0),
                    LPARAM(0),
                )
            }
            .is_err()
            {
                break;
            }
        }
        force = false;
        let mut delay: i64 = if open {
            500
        } else if working {
            850
        } else if reader.is_none() {
            8000
        } else {
            2400
        };
        if open {
            delay = delay.min(1005 - now.rem_euclid(1000))
        }
        if deadline > now {
            delay = delay.min(deadline - now + 5)
        }
        match rx.recv_timeout(Duration::from_millis(delay.max(20) as u64)) {
            Ok(Command::SaveRoom) => {
                shared.rooms.save(&room_path);
                tick = 0;
            }
            Ok(Command::Wake) | Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
            Ok(cmd) => {
                force = true;
                if let Some(r) = reader.as_mut() {
                    r.apply(cmd);
                }
            }
        }
    }
}
#[test]
fn watcher_only_wakes_on_first_show_and_last_hide() {
    let (feed, rx) = Feed::fixture(Snapshot::default());
    let first = feed.show();
    let second = feed.show();
    assert!(matches!(rx.try_recv(), Ok(Command::Wake)));
    drop(first);
    assert!(rx.try_recv().is_err());
    drop(second);
    assert!(matches!(rx.try_recv(), Ok(Command::Wake)));
    assert_eq!(feed.shared.displays.load(Ordering::Acquire), 0);
}

#[cfg(test)]
impl Feed {
    pub fn fixture(s: Snapshot) -> (Self, Receiver<Command>) {
        let (tx, rx) = mpsc::channel();
        (
            Self {
                tx,
                shared: Arc::new(Shared {
                    state: Mutex::new(Arc::new(s)),
                    ..Shared::default()
                }),
            },
            rx,
        )
    }
}
#[cfg(all(test, feature = "motion-lab"))]
#[test]
fn reads_this_codex_install_without_exporting_chat_content() -> anyhow::Result<()> {
    use anyhow::Context;
    let Some(folder) = env::var_os("MUELLE_HIVE_PREVIEW") else {
        return Ok(());
    };
    let home = PathBuf::from(env::var_os("USERPROFILE").context("profile")?).join(".codex");
    let t0 = Instant::now();
    let mut r = Reader::open(&home).context("open Codex index")?;
    r.update(true, true).context("read Codex")?;
    let one = r.snapshot();
    anyhow::ensure!(one.online && !one.members.is_empty() && !one.choices.is_empty());
    let first = r.tails.values().map(|t| t.bytes).sum::<u64>();
    let t1 = Instant::now();
    let mut stable = 0;
    for _ in 0..50 {
        if r.update(false, true) == Some(false) {
            stable += 1
        }
    }
    let t2 = Instant::now();
    let delta = r.tails.values().map(|t| t.bytes).sum::<u64>() - first;
    let other = one
        .choices
        .iter()
        .find(|c| {
            c.workers > 0
                && c.id != one.members[0].id
                && r.rows
                    .iter()
                    .any(|row| row.parent == c.id && row.path.starts_with("/root/"))
        })
        .context("thread tree")?;
    r.selection.root = Some(other.id.clone());
    r.update(true, true).context("switch tree")?;
    let view = r.snapshot();
    anyhow::ensure!(
        view.members.len() >= 2 && view.members[0].id == other.id && view.members[0].queen
    );
    let actual = view
        .members
        .iter()
        .filter(|m| m.state == State::Done)
        .count();
    let report = serde_json::json!({"roots":one.choices.len(),"members":view.members.len(),"done":actual,"recent_events":view.events.len(),"first_read_bytes":first,"incremental_50_reads":delta,"unchanged":stable,"first_us":(t1-t0).as_micros(),"fifty_us":(t2-t1).as_micros(),"current":format!("{:?}",one.members[0].state),"timed":one.members[0].start>0});
    std::fs::write(
        PathBuf::from(folder).join("reader.json"),
        serde_json::to_vec_pretty(&report)?,
    )?;
    anyhow::ensure!(stable > 40 && actual > 0);
    if let Some(id) = env::var_os("MACFLAVOR_TEST_HIVE_ROOT") {
        let id = id.to_string_lossy().into_owned();
        r.apply(Command::Task(Some(id.clone())));
        let start = Instant::now();
        r.update(true, true).context("controller")?;
        let control = r.snapshot();
        anyhow::ensure!(
            control
                .task()
                .is_some_and(|c| c.id == id && c.workers + 1 == control.members.len())
        );
        anyhow::ensure!(
            control
                .members
                .first()
                .is_some_and(|m| m.queen && m.id == id)
        );
        let separate = control.members.iter().filter(|m| m.independent()).count();
        let count = |a| control.events.iter().filter(|e| e.action == a).count();
        let report = serde_json::json!({
            "independent":separate,"agents":control.members.len().saturating_sub(separate+1),
            "assign":count(super::model::Action::Assign),"instructions":count(super::model::Action::Guide),
            "reports":count(super::model::Action::Report),"online":control.online,
            "timed":control.members.iter().filter(|m|m.start>0).count(),
            "controller_timed":control.members[0].start>0,
            "read_bytes":r.tails.values().map(|t|t.bytes).sum::<u64>(),
            "open_us":start.elapsed().as_micros()
        });
        std::fs::write(
            PathBuf::from(env::var_os("MUELLE_HIVE_PREVIEW").context("output")?)
                .join("dispatch.json"),
            serde_json::to_vec_pretty(&report)?,
        )?;
        anyhow::ensure!(
            control.online && separate > 0 && control.members[0].start > 0,
            "no verified independent tasks or missing controller time"
        );
        for e in &control.events {
            if e.action == super::model::Action::Guide || e.action == super::model::Action::Report {
                let (source, dest) = if e.action == super::model::Action::Guide {
                    (&e.from, &e.to)
                } else {
                    (&e.to, &e.from)
                };
                let worker = control
                    .members
                    .iter()
                    .find(|m| &m.path == dest)
                    .context("worker")?;
                let parent = control
                    .members
                    .iter()
                    .find(|m| &m.path == source)
                    .context("parent")?;
                anyhow::ensure!(
                    worker.independent()
                        && r.rows
                            .iter()
                            .any(|row| row.id == worker.id && row.parent == parent.id)
                );
            }
        }
    }
    Ok(())
}
