//! The quota monitor, one for the menu bar and the Dock's card, and the
//! short-lived worker process that queries the providers.

use reqwest::blocking::Client;
use std::{
    cell::Cell,
    env,
    io::Read,
    os::windows::{io::AsRawHandle, process::CommandExt},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::{Duration, Instant, SystemTime},
};
use windows::Win32::{
    Foundation::{HANDLE, HWND, LPARAM, WAIT_TIMEOUT, WPARAM},
    System::Threading::WaitForSingleObject,
    UI::WindowsAndMessaging::PostMessageW,
};

use super::{
    Provider, ProviderUsage, Snapshot, State,
    claude::fetch_claude,
    clients::{ActiveClients, active_clients},
    codex::fetch_codex,
    gemini::fetch_gemini,
    opencode::fetch_opencode,
    unavailable_snapshot,
    zai::fetch_zai,
};

const REFRESH_INTERVAL: Duration = Duration::from_secs(5 * 60);
/// How long a scan of the running clients stands. The menu bar refreshes on
/// most window events (several times per minimize), and a scan walks every
/// process: 8-23 ms each, which held the Dock's genie (issue #120).
const CLIENTS_FRESH: Duration = Duration::from_secs(3);
/// Upper bound for one `--usage-worker` run. Providers are queried one after
/// another with a 6 s timeout per request, so a healthy run finishes well
/// inside this. A worker that outlives it is killed, so a hung child can never
/// keep `running` set and stop every later refresh.
const WORKER_DEADLINE_MS: u32 = 60_000;
/// Where the last readings wait for the next start: percentages and reset
/// times only. Tests never touch the user's copy.
fn cache_path() -> Option<PathBuf> {
    if cfg!(test) {
        return None;
    }
    Some(PathBuf::from(env::var_os("LOCALAPPDATA")?).join("Muelle\\usage.json"))
}

/// Never substitute a weekly limit for a reset primary window. A secondary
/// limit can reset earlier and must disappear independently.
pub(super) fn expire_resets(usage: &mut ProviderUsage, now: SystemTime) -> bool {
    let expired = |w: &super::Window| w.resets_at.is_some_and(|at| SystemTime::from(at) <= now);
    if usage.windows.first().is_some_and(expired) {
        *usage = ProviderUsage::default();
        return true;
    }
    let before = usage.windows.len();
    usage.windows.retain(|window| !expired(window));
    usage.windows.len() != before
}

pub(super) fn load_cache(path: &Path) -> Snapshot {
    let mut snapshot: Snapshot = std::fs::read(path)
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default();
    let now = SystemTime::now();
    for usage in &mut snapshot.providers {
        expire_resets(usage, now);
    }
    snapshot
}

pub(super) fn save_cache(path: &Path, mut kept: Snapshot) {
    for usage in &mut kept.providers {
        // A Desktop observation is tied to the running app: never stored.
        if usage.windows.is_empty() || usage.local_account.is_some() {
            *usage = ProviderUsage::default();
        }
    }
    if let Ok(text) = serde_json::to_vec(&kept) {
        let _ = std::fs::write(path, text);
    }
}

pub struct Monitor {
    pub(super) current: Arc<Mutex<Snapshot>>,
    pub(super) running: Arc<AtomicBool>,
    pub(super) alive: Arc<AtomicBool>,
    pub(super) last_started: Cell<Option<Instant>>,
    pub(super) last_active: Cell<ActiveClients>,
    /// The last scan of the running clients, and when it was made.
    pub(super) clients: Arc<Mutex<(ActiveClients, Option<Instant>)>>,
    pub(super) scanning: Arc<AtomicBool>,
    pub(super) hwnd: isize,
    pub(super) changed_message: u32,
}

impl Monitor {
    pub fn new(hwnd: isize, changed_message: u32) -> Self {
        Self {
            current: Arc::new(Mutex::new(
                cache_path().map_or_else(Snapshot::default, |path| load_cache(&path)),
            )),
            running: Arc::new(AtomicBool::new(false)),
            alive: Arc::new(AtomicBool::new(true)),
            last_started: Cell::new(None),
            last_active: Cell::new(ActiveClients::default()),
            clients: Arc::new(Mutex::new((ActiveClients::default(), None))),
            scanning: Arc::new(AtomicBool::new(false)),
            hwnd,
            changed_message,
        }
    }

    pub fn snapshot(&self) -> Snapshot {
        let mut snapshot = self
            .current
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let now = SystemTime::now();
        snapshot.providers[Provider::Claude as usize].expire_local(now);
        let mut visible = snapshot.clone();
        drop(snapshot);
        for usage in &mut visible.providers {
            expire_resets(usage, now);
        }
        visible
    }

    pub fn is_refreshing(&self) -> bool {
        self.running.load(Ordering::Acquire)
    }

    /// Hidden bars keep their last layout without waking a process scanner.
    /// When shown, one scan result drives both visibility and refresh.
    pub fn poll(&self, shown: bool) -> super::ActiveProviders {
        if !shown {
            return self
                .clients
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .0
                .providers;
        }
        let active = self.active();
        self.refresh_for(active, false);
        active.providers
    }

    /// The AI clients running, from the last scan. A stale scan is redone on
    /// a worker, never on the caller's (UI) thread; when the answer changes,
    /// the Dock gets `changed_message` and refreshes with it.
    pub(super) fn active(&self) -> ActiveClients {
        let (active, scanned) = *self
            .clients
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let stale = scanned.is_none_or(|at| at.elapsed() >= CLIENTS_FRESH);
        if stale && !self.scanning.swap(true, Ordering::AcqRel) {
            let clients = Arc::clone(&self.clients);
            let scanning = Arc::clone(&self.scanning);
            let alive = Arc::clone(&self.alive);
            let (hwnd, message) = (self.hwnd, self.changed_message);
            let spawned = thread::Builder::new()
                .name("muelle-clients".into())
                .spawn(move || {
                    let fresh = active_clients();
                    let changed = {
                        let mut stored = clients
                            .lock()
                            .unwrap_or_else(std::sync::PoisonError::into_inner);
                        let changed = stored.0 != fresh;
                        *stored = (fresh, Some(Instant::now()));
                        changed
                    };
                    scanning.store(false, Ordering::Release);
                    if changed && alive.load(Ordering::Acquire) {
                        // SAFETY: The window is the live Dock's; posting is asynchronous.
                        unsafe {
                            let _ = PostMessageW(
                                Some(HWND(hwnd as *mut _)),
                                message,
                                WPARAM(0),
                                LPARAM(0),
                            );
                        }
                    }
                });
            if spawned.is_err() {
                self.scanning.store(false, Ordering::Release);
            }
        }
        active
    }

    pub fn mark_inactive(&self) {
        self.last_active.set(ActiveClients::default());
    }

    pub(super) fn record_active(&self, active: ActiveClients) {
        let last = self.last_active.replace(active);
        if !active.claude_desktop || !last.claude_desktop {
            let mut stored = self
                .current
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            let claude = &mut stored.providers[Provider::Claude as usize];
            if claude.local_account.is_some() {
                *claude = ProviderUsage::default();
            }
        }
        if active.providers.has(Provider::Gemini)
            && (!last.providers.has(Provider::Gemini) || active.antigravity != last.antigravity)
        {
            // A stale quota from Gemini CLI cannot stand in for Antigravity
            // (or vice versa) while the newly active client is unavailable.
            self.current
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .providers[Provider::Gemini as usize] = ProviderUsage::default();
        }
    }

    pub fn refresh(&self, force: bool) {
        self.refresh_for(self.active(), force);
    }

    fn refresh_for(&self, active: ActiveClients, force: bool) {
        if self.is_refreshing() {
            return;
        }
        if !active.providers.any() {
            self.mark_inactive();
            return;
        }
        if !force
            && active == self.last_active.get()
            && self
                .last_started
                .get()
                .is_some_and(|then| then.elapsed() < REFRESH_INTERVAL)
        {
            // Consume each reset once. The response may still describe the old
            // period, so merge filters those results before another refresh.
            let now = SystemTime::now();
            let mut current = self
                .current
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            let mut reset = false;
            for provider in Provider::ALL {
                if active.providers.has(provider) {
                    reset |= expire_resets(&mut current.providers[provider as usize], now);
                }
            }
            if !reset {
                return;
            }
        }
        self.running.store(true, Ordering::Release);
        self.last_started.set(Some(Instant::now()));
        self.record_active(active);
        let current = Arc::clone(&self.current);
        let running = Arc::clone(&self.running);
        let alive = Arc::clone(&self.alive);
        let hwnd = self.hwnd;
        let message = self.changed_message;
        let started = thread::Builder::new()
            .name("muelle-usage".into())
            .spawn(move || {
                let fetched = fetch_in_child();
                let save = {
                    let mut stored = current
                        .lock()
                        .unwrap_or_else(std::sync::PoisonError::into_inner);
                    for (previous, fetched) in stored.providers.iter_mut().zip(fetched.providers) {
                        merge(previous, fetched);
                    }
                    cache_path().map(|path| (path, stored.clone()))
                };
                // File I/O must not block the UI thread's snapshot mutex.
                if let Some((path, snapshot)) = save {
                    save_cache(&path, snapshot);
                }
                running.store(false, Ordering::Release);
                if alive.load(Ordering::Acquire) {
                    // SAFETY: The window is owned by the live menu bar; posting is asynchronous.
                    unsafe {
                        let _ =
                            PostMessageW(Some(HWND(hwnd as *mut _)), message, WPARAM(0), LPARAM(0));
                    }
                }
            });
        if started.is_err() {
            self.running.store(false, Ordering::Release);
        }
    }
}

pub fn worker_main() -> anyhow::Result<()> {
    serde_json::to_writer(std::io::stdout().lock(), &fetch_all())?;
    // This one-shot process exits before the Dock's normal log drain runs.
    muelle_shell::log::flush();
    Ok(())
}

pub(super) fn fetch_in_child() -> Snapshot {
    let Ok(executable) = env::current_exe() else {
        return unavailable_snapshot();
    };
    let Ok(mut child) = Command::new(executable)
        .arg("--usage-worker")
        .creation_flags(0x0800_0000)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
    else {
        return unavailable_snapshot();
    };
    // Drain stdout on its own thread so a large snapshot can't fill the pipe
    // and block the worker while this thread waits for it to exit.
    let reader = child.stdout.take().map(|mut stdout| {
        thread::spawn(move || {
            let mut bytes = Vec::new();
            let _ = stdout.read_to_end(&mut bytes);
            bytes
        })
    });
    // SAFETY: `child` owns this process handle throughout the bounded wait.
    let timed_out = unsafe {
        WaitForSingleObject(HANDLE(child.as_raw_handle()), WORKER_DEADLINE_MS) == WAIT_TIMEOUT
    };
    if timed_out {
        muelle_shell::log::line("uso de IA: el proceso auxiliar no terminó en 60 s; se detuvo");
        // Killing closes the pipe, which also ends the reader thread.
        let _ = child.kill();
    }
    let status = child.wait();
    let stdout = reader
        .and_then(|reader| reader.join().ok())
        .unwrap_or_default();
    if timed_out || !status.is_ok_and(|status| status.success()) {
        return unavailable_snapshot();
    }
    serde_json::from_slice(&stdout).unwrap_or_else(|_| unavailable_snapshot())
}

impl Drop for Monitor {
    fn drop(&mut self) {
        self.alive.store(false, Ordering::Release);
    }
}

pub(super) fn merge(previous: &mut ProviderUsage, mut fetched: ProviderUsage) {
    let now = SystemTime::now();
    expire_resets(&mut fetched, now);
    expire_resets(previous, now);
    // Offline rollouts can contain an older quota than the last API
    // reading. A change of account, logout or reset always wins.
    if previous.codex_scope.is_some()
        && previous.codex_scope == fetched.codex_scope
        && !previous.windows.is_empty()
        && fetched.state == State::Ready
        && previous.fetched_at > fetched.fetched_at
    {
        return;
    }
    // A logout (`SignIn`) does clear it.
    if fetched.state == State::Unavailable
        && previous.local_account.is_none()
        && (fetched.codex_scope.is_none() || previous.codex_scope == fetched.codex_scope)
        && !previous.windows.is_empty()
    {
        previous.state = State::Unavailable;
    } else {
        *previous = fetched;
    }
}

pub(super) fn fetch_all() -> Snapshot {
    let Ok(client) = Client::builder().timeout(Duration::from_secs(6)).build() else {
        return unavailable_snapshot();
    };
    let active = active_clients();
    Snapshot {
        providers: std::array::from_fn(|index| {
            let provider = Provider::ALL[index];
            if !active.providers.has(provider) {
                return ProviderUsage::default();
            }
            match provider {
                Provider::Claude => fetch_claude(&client, active.claude_desktop),
                Provider::Codex => fetch_codex(&client),
                Provider::OpenCode => fetch_opencode(&client),
                Provider::Gemini => fetch_gemini(&client, active.antigravity),
                Provider::Zai => fetch_zai(&client),
            }
        }),
    }
}

#[cfg(test)]
mod cache_tests {
    use super::*;
    use crate::usage::Window;

    fn reading(resets_in: i64) -> ProviderUsage {
        ProviderUsage {
            state: State::Ready,
            windows: vec![Window {
                label: None,
                minutes: 300,
                used_percent: 42,
                resets_at: Some(chrono::Utc::now() + chrono::Duration::minutes(resets_in)),
            }],
            fetched_at: Some(SystemTime::now()),
            local_account: None,
            codex_scope: None,
        }
    }

    #[test]
    fn the_last_reading_survives_a_restart_until_it_resets() {
        let path = env::temp_dir().join(format!("muelle-usage-{}.json", std::process::id()));
        let mut snapshot = Snapshot::default();
        snapshot.providers[0] = reading(60);
        snapshot.providers[1] = reading(-1);
        save_cache(&path, snapshot);
        let loaded = load_cache(&path);
        assert_eq!(loaded.providers[0].compact_text(), "58%");
        assert_eq!(loaded.providers[1].compact_text(), "—");
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn codex_cache_cannot_regress_or_follow_a_different_account() {
        let mut last = reading(60);
        last.codex_scope = Some(1);
        let mut older = last.clone();
        older.fetched_at = Some(SystemTime::now() - Duration::from_secs(120));
        older.windows[0].used_percent = 10;
        merge(&mut last, older.clone());
        assert_eq!(last.compact_text(), "58%");
        older.codex_scope = Some(2);
        merge(&mut last, older);
        assert_eq!(last.compact_text(), "90%");
        merge(&mut last, super::super::sign_in());
        assert!(last.windows.is_empty());
    }

    #[test]
    fn a_rejected_query_keeps_the_percentage() {
        let mut previous = reading(60);
        merge(
            &mut previous,
            ProviderUsage {
                state: State::Unavailable,
                ..ProviderUsage::default()
            },
        );
        assert_eq!(previous.compact_text(), "58%");
        assert_eq!(previous.indicator_text(false), "≈58%");
    }

    #[test]
    fn reset_boundaries_apply_to_live_primary_and_secondary_readings() {
        let mut usage = reading(60);
        let mut weekly = reading(30).windows.remove(0);
        weekly.minutes = 10080;
        weekly.used_percent = 89;
        let edge = weekly
            .resets_at
            .map(SystemTime::from)
            .unwrap_or(SystemTime::UNIX_EPOCH);
        usage.windows.push(weekly);
        assert!(!expire_resets(&mut usage, edge - Duration::from_millis(1)));
        assert_eq!(usage.indicator_text(true), "58% · 11%");
        assert!(expire_resets(&mut usage, edge));
        assert_eq!(usage.indicator_text(true), "58%");
        assert!(!expire_resets(&mut usage, edge));
        let mut old = reading(-1);
        old.windows.push(usage.windows.remove(0));
        let monitor = Monitor::new(0, 0);
        monitor
            .current
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .providers[Provider::Codex as usize] = old.clone();
        assert_eq!(
            monitor.snapshot().get(Provider::Codex).indicator_text(true),
            "—"
        );
        merge(&mut old, super::super::unavailable());
        assert!(old.windows.is_empty());
        let mut fresh = reading(10);
        merge(&mut fresh, reading(-1));
        assert_eq!(fresh.indicator_text(false), "—");
    }

    #[test]
    fn hidden_refreshes_neither_scan_nor_query() {
        let monitor = Monitor::new(0, 0);
        let mut active = ActiveClients::default();
        active.providers.0[Provider::Codex as usize] = true;
        *monitor
            .clients
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = (active, None);
        for _ in 0..100 {
            assert!(monitor.poll(false).has(Provider::Codex));
            assert!(!monitor.scanning.load(Ordering::Acquire));
            assert!(!monitor.is_refreshing());
        }
        assert!(monitor.last_started.get().is_none());
    }
}
