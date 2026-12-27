use muelle_shell::codex::Thread;
use std::collections::HashMap;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum State {
    #[default]
    Unknown,
    Working,
    Done,
    Stopped,
    Offline,
}
impl State {
    pub fn label(self) -> &'static str {
        match self {
            Self::Unknown => "待同步",
            Self::Working => "工作中",
            Self::Done => "已完成",
            Self::Stopped => "已中断",
            Self::Offline => "离线",
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Member {
    pub id: String,
    pub path: String,
    pub name: String,
    pub queen: bool,
    pub state: State,
    pub start: i64,
    pub end: i64,
    pub updated: i64,
    pub activity: &'static str,
}
impl Member {
    pub fn independent(&self) -> bool {
        self.path
            .strip_prefix("/task/")
            .is_some_and(|id| id == self.id)
    }
    pub fn short_name(&self) -> &str {
        if !self.independent() {
            return &self.name;
        }
        let name = self
            .name
            .rsplit_once('｜')
            .map_or(self.name.as_str(), |(_, tail)| tail.trim());
        if name.is_empty() { &self.name } else { name }
    }
    // Agent paths are local to their controller. Rebase nested paths on
    // independent tasks so a second "/root/review" cannot shadow the first.
    pub fn local_path(&self, path: &str) -> Option<String> {
        if path.len() > 192 || !(path == "/root" || path.starts_with("/root/")) {
            return None;
        }
        if let Some(t) = self.path.strip_prefix("/task/") {
            let id = t.split('/').next()?;
            Some(format!("/task/{id}{}", &path[5..]))
        } else {
            Some(path.to_owned())
        }
    }
    pub fn from_row(row: &Thread, queen: bool) -> Self {
        Self {
            id: row.id.clone(),
            path: if queen {
                "/root".into()
            } else {
                row.path.clone()
            },
            name: if queen {
                "蜂后".into()
            } else if !row.name.is_empty() {
                label(&row.name)
            } else {
                label(row.path.rsplit('/').next().unwrap_or("工蜂"))
            },
            queen,
            ..Self::default()
        }
    }
    pub fn reset(&mut self) {
        self.state = State::Unknown;
        self.activity = "";
        self.updated = 0;
        self.start = 0;
        self.end = 0;
    }
    // Give the outgoing actor enough time for a visit and the whole
    // settling pose. Explicit clicks always take precedence.
    pub fn resting_until(&self, now: i64) -> Option<i64> {
        let end = self.updated.saturating_add(10_800);
        (self.state == State::Done && self.updated <= now && now < end).then_some(end)
    }
    pub fn elapsed(&self, now: i64) -> String {
        if self.start <= 0 || matches!(self.state, State::Offline | State::Unknown) {
            return "--:--".into();
        }
        let until = if self.state == State::Working {
            now
        } else {
            self.end
        };
        if until < self.start {
            return "--:--".into();
        }
        let span = until - self.start;
        if span < 3600 {
            format!("{:02}:{:02}", span / 60, span % 60)
        } else {
            format!("{}:{:02}:{:02}", span / 3600, span / 60 % 60, span % 60)
        }
    }
}

pub(super) fn label(name: &str) -> String {
    let low = name.to_ascii_lowercase();
    if [
        "sk-",
        "ghp_",
        "github_pat_",
        "bearer ",
        "password",
        "secret=",
        "token=",
        "api_key",
        "gAAAAA",
    ]
    .iter()
    .any(|term| low.contains(&term.to_ascii_lowercase()))
    {
        return "已隐藏名称".into();
    }
    name.chars()
        .filter(|c| !c.is_control())
        .take(88)
        .collect::<String>()
        .trim()
        .to_owned()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Action {
    Assign,
    Guide,
    Report,
    Message,
    Deliver,
    Return,
    Stop,
}
impl Action {
    pub fn label(self) -> &'static str {
        match self {
            Self::Assign => "派工",
            Self::Guide => "指示",
            Self::Report => "回报",
            Self::Message => "消息",
            Self::Deliver => "交付",
            Self::Return => "完成",
            Self::Stop => "中断",
        }
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Activity {
    pub at: i64,
    pub action: Action,
    pub from: String,
    pub to: String,
}
impl Activity {
    pub fn new(at: i64, action: Action, from: &str, to: &str) -> Self {
        Self {
            at,
            action,
            from: from.into(),
            to: to.into(),
        }
    }
    pub fn involves(&self, path: &str) -> bool {
        self.from == path || self.to == path
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Choice {
    pub id: String,
    pub name: String,
    pub workers: usize,
}
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Snapshot {
    pub online: bool,
    pub choices: std::sync::Arc<[Choice]>,
    pub selected: usize,
    pub automatic: bool,
    pub members: Vec<Member>,
    pub focus: usize,
    pub locked: bool,
    pub events: Vec<Activity>,
}
impl Snapshot {
    pub fn task(&self) -> Option<&Choice> {
        self.choices.get(self.selected)
    }
    pub fn current(&self) -> Option<&Member> {
        self.members.get(self.focus)
    }
    pub fn name(&self, path: &str) -> &str {
        self.members
            .iter()
            .find(|m| m.path == path)
            .map_or("工蜂", Member::short_name)
    }
    pub fn reconcile(&mut self, selection: &mut Selection) {
        let Some(root) = self.members.first().map(|m| m.id.clone()) else {
            return;
        };
        self.events.sort_by_key(|e| std::cmp::Reverse(e.at));
        self.events.truncate(24);
        // A final answer and its agent-completed notification often arrive
        // together. Both communicate one delivery, never two trips.
        for member in self.members.iter_mut().skip(1) {
            let latest = self.events.iter().find(|e| {
                e.from == member.path
                    && e.to == "/root"
                    && matches!(e.action, Action::Deliver | Action::Return | Action::Stop)
            });
            if let Some(e) =
                latest.filter(|e| e.at >= member.updated && e.at / 1000 >= member.start)
            {
                member.state = if e.action == Action::Stop {
                    State::Stopped
                } else {
                    State::Done
                };
                member.activity = if e.action == Action::Stop {
                    "执行中断"
                } else {
                    "已交付"
                };
                member.end = e.at / 1000;
                member.updated = e.at;
            }
        }
        let pinned = selection
            .pins
            .get(&root)
            .and_then(|id| self.members.iter().position(|m| m.id == *id));
        self.locked = pinned.is_some();
        // Keep following the same active child until it has finished.
        let prior = self
            .members
            .iter()
            .position(|m| m.id == selection.last && !m.queen);
        let active = |i: usize| self.members[i].state == State::Working;
        let now = chrono::Utc::now().timestamp_millis();
        self.focus = pinned
            .or_else(|| {
                prior.filter(|&i| active(i) || self.members[i].resting_until(now).is_some())
            })
            .or_else(|| (1..self.members.len()).find(|&i| active(i)))
            .or_else(|| {
                prior.filter(|&i| {
                    self.members[0].state != State::Working
                        || self.members[i].updated / 1000 >= self.members[0].start
                })
            })
            .or_else(|| {
                (1..self.members.len())
                    .max_by_key(|&i| self.members[i].updated)
                    .filter(|&i| {
                        self.members[0].state != State::Working
                            || self.members[i].updated / 1000 >= self.members[0].start
                    })
            })
            .unwrap_or_default();
        if let Some(current) = self.current() {
            selection.last = current.id.clone()
        }
    }
}

#[derive(Default)]
pub(super) struct Selection {
    pub root: Option<String>,
    pub pins: HashMap<String, String>,
    pub last: String,
}
