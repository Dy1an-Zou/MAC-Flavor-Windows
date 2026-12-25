//! A bounded, incremental reader for one rollout. Everything used by the
//! animation is derived from public event types, never from response text.
use super::model::{Action, Activity, Member, State};
use muelle_shell::codex::Thread;
use serde_json::Value;
use std::{
    fs::File,
    io::{Read, Seek, SeekFrom},
    path::{Path, PathBuf},
    time::SystemTime,
};

const WINDOW: u64 = 192 * 1024;
const MAX_LINE: usize = 128 * 1024;

#[derive(Default)]
pub(super) struct Tail {
    pub member: Member,
    location: PathBuf,
    offset: u64,
    modified: Option<SystemTime>,
    partial: Vec<u8>,
    skipping: bool,
    turn: String,
    pub events: Vec<Activity>,
    #[cfg(test)]
    pub bytes: u64,
}

fn uuid(id: &str) -> bool {
    id.len() == 36
        && id.bytes().enumerate().all(|(i, b)| {
            if matches!(i, 8 | 13 | 18 | 23) {
                b == b'-'
            } else {
                b.is_ascii_hexdigit()
            }
        })
}

pub(super) fn trusted(path: &Path, sessions: &Path, id: &str) -> Option<PathBuf> {
    if !uuid(id) {
        return None;
    }
    let allowed = |p: &Path| {
        p.file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|n| n.starts_with("rollout-") && n.ends_with(&format!("-{id}.jsonl")))
    };
    // Don't even resolve network paths from a database row.
    if !matches!(path.components().next(), Some(std::path::Component::Prefix(prefix))
        if matches!(prefix.kind(), std::path::Prefix::Disk(_) | std::path::Prefix::VerbatimDisk(_)))
        || !path.is_absolute()
        || !allowed(path)
    {
        return None;
    }
    let real = path.canonicalize().ok()?;
    (real.starts_with(sessions) && allowed(&real)).then_some(real)
}

impl Tail {
    pub fn new(row: &Thread, sessions: &Path, root: bool) -> Self {
        let mut t = Self {
            location: trusted(&row.rollout, sessions, &row.id).unwrap_or_default(),
            member: Member::from_row(row, root),
            ..Self::default()
        };
        t.refresh();
        t
    }

    pub fn refresh(&mut self) -> bool {
        if self.location.as_os_str().is_empty() {
            self.member.state = State::Offline;
            return false;
        }
        if let Ok(changed) = self.read() {
            return changed;
        }
        self.modified = None;
        self.offset = 0;
        let old = self.member.state;
        self.member.state = State::Offline;
        old != State::Offline
    }

    fn read(&mut self) -> std::io::Result<bool> {
        let meta = self.location.metadata()?;
        let modified = meta.modified().ok();
        let len = meta.len();
        if self.modified.is_some() && self.modified == modified && len == self.offset {
            return Ok(false);
        }
        let mut file = File::open(&self.location)?;
        let reset = self.offset == 0 || len <= self.offset || len - self.offset > WINDOW * 2;
        // If a large attachment arrives while watching the same turn,
        // verify the turn ID and reuse its known start instead of repeatedly
        // walking back through many MiB of tool output.
        let prior = (reset
            && len > self.offset
            && self.member.state == State::Working
            && self.member.start > 0
            && !self.turn.is_empty())
        .then(|| (self.turn.clone(), self.member.start));
        if reset {
            self.member.reset();
            self.events.clear();
            self.turn.clear();
            self.partial.clear();
            self.offset = len.saturating_sub(WINDOW);
            self.skipping = self.offset > 0;
        }
        let start = self.offset;
        file.seek(SeekFrom::Start(start))?;
        let mut buf = Vec::with_capacity((len - start) as usize);
        (&mut file).take(len - start).read_to_end(&mut buf)?;
        self.consume(&buf);
        self.offset = start + buf.len() as u64;
        #[cfg(test)]
        {
            self.bytes += buf.len() as u64;
        }
        self.modified = modified;
        // Large tool outputs can push the latest start record beyond the tail.
        // Recover its timestamp once, not on every new token.
        if reset
            && start > 0
            && self.member.start == 0
            && matches!(self.member.state, State::Working | State::Unknown)
        {
            if let Some((_, known)) = prior.filter(|(id, _)| id == &self.turn) {
                self.member.start = known;
            } else {
                self.recover_start(&mut file, start)?;
            }
        }
        Ok(true)
    }

    fn recover_start(&mut self, file: &mut File, mut cursor: u64) -> std::io::Result<()> {
        let mut buf = Vec::new();
        let mut suffix = Vec::new();
        // Long primary turns can contain many images. Bound the one-off
        // backward search more tightly for the (possibly many) children.
        let mib = if self.member.queen { 32 } else { 8 };
        let stop = cursor.saturating_sub(mib * 1024 * 1024);
        // Include the partial first record of the forward slice.
        let mut rest = [0u8; 1024];
        file.seek(SeekFrom::Start(cursor))?;
        let n = file.read(&mut rest)?;
        suffix.extend_from_slice(&rest[..n]);
        while cursor > stop {
            let n = (cursor - stop).min(256 * 1024) as usize;
            cursor -= n as u64;
            file.seek(SeekFrom::Start(cursor))?;
            buf.resize(n, 0);
            file.read_exact(&mut buf)?;
            #[cfg(test)]
            {
                self.bytes += n as u64;
            }
            buf.extend_from_slice(&suffix);
            for line in buf.rsplit(|&b| b == b'\n') {
                if line.len() > 8192 || !line.starts_with(b"{") {
                    continue;
                }
                let Ok(text) = std::str::from_utf8(line) else {
                    continue;
                };
                if !text.contains("\"type\":\"task_started\"")
                    && !text.contains("\"type\":\"task_complete\"")
                    && !text.contains("\"type\":\"turn_aborted\"")
                {
                    continue;
                }
                let Ok(v) = serde_json::from_str::<Value>(text) else {
                    continue;
                };
                if v["type"] != "event_msg" {
                    continue;
                }
                let p = &v["payload"];
                match p["type"].as_str() {
                    Some("task_started") if self.turn.is_empty() || p["turn_id"] == self.turn => {
                        if !self.member.queen && p["turn_attribution"]["parent_turn_id"].is_null() {
                            return Ok(());
                        }
                        self.turn = p["turn_id"].as_str().unwrap_or_default().to_owned();
                        self.member.start = p["started_at"].as_i64().unwrap_or_default();
                        if self.member.state == State::Unknown {
                            self.member.state = State::Working
                        }
                        return Ok(());
                    }
                    Some("task_complete" | "turn_aborted") => return Ok(()),
                    _ => {}
                }
            }
            suffix.clear();
            suffix.extend_from_slice(&buf[..n.min(1024)]);
        }
        Ok(())
    }

    fn consume(&mut self, bytes: &[u8]) {
        for part in bytes.split_inclusive(|&b| b == b'\n') {
            let end = part.ends_with(b"\n");
            if self.skipping || self.partial.len() + part.len() > MAX_LINE {
                self.skipping = !end;
                self.partial.clear();
                continue;
            }
            if !end {
                self.partial.extend_from_slice(part);
                continue;
            }
            if self.partial.is_empty() {
                self.line(part)
            } else {
                let mut complete = std::mem::take(&mut self.partial);
                complete.extend_from_slice(part);
                self.line(&complete);
            }
        }
    }
    fn line(&mut self, line: &[u8]) {
        let Ok(text) = std::str::from_utf8(line) else {
            return;
        };
        // Filter before deserializing. Ignore tool outputs and model internals.
        let header = &text[..text.floor_char_boundary(180.min(text.len()))];
        if !(header.contains("\"event_msg\"") || header.contains("\"agent_message\""))
            || header.contains("\"token_count\"")
            || header.contains("\"thread_settings_applied\"")
        {
            return;
        }
        let Ok(v) = serde_json::from_str::<Value>(text) else {
            return;
        };
        let Some(ts) = v["timestamp"]
            .as_str()
            .and_then(|s| chrono::DateTime::parse_from_rfc3339(s).ok())
            .map(|d| d.timestamp_millis())
        else {
            return;
        };
        let p = &v["payload"];
        let Some(kind) = p["type"].as_str() else {
            return;
        };
        if v["type"] == "response_item" && kind == "agent_message" {
            self.mail(ts, p);
            return;
        }
        if v["type"] != "event_msg" {
            return;
        }
        let member = &mut self.member;
        let turn = p["turn_id"].as_str().unwrap_or_default();
        if kind == "task_started" {
            if !member.queen && p["turn_attribution"]["parent_turn_id"].is_null() {
                return;
            }
            self.turn = turn.to_owned();
            member.start = p["started_at"].as_i64().unwrap_or(ts / 1000);
            member.activity = "开始处理";
            member.state = State::Working;
            member.end = 0;
            member.updated = ts;
            return;
        }
        if !self.turn.is_empty() && !turn.is_empty() && self.turn != turn {
            return;
        }
        match kind {
            "task_complete" | "turn_aborted" => {
                let done = kind == "task_complete";
                member.start = p["started_at"]
                    .as_i64()
                    .or_else(|| p["duration_ms"].as_i64().map(|d| (ts - d.max(0)) / 1000))
                    .unwrap_or(member.start);
                member.state = if done { State::Done } else { State::Stopped };
                member.end = ts / 1000;
                member.activity = if done {
                    "本轮完成"
                } else {
                    "本轮已中断"
                };
                member.updated = ts;
            }
            "item_completed" if p["thread_id"] == member.id => {
                if member.state == State::Stopped || member.state == State::Done {
                    return;
                }
                if self.turn.is_empty() {
                    self.turn = turn.to_owned()
                }
                let item = &p["item"];
                let label = match item["type"].as_str() {
                    Some("CommandExecution") => "运行本地命令",
                    Some("FileChange") => "更新项目文件",
                    Some("AgentMessage") if item["phase"] == "commentary" => "同步进展",
                    Some("McpToolCall") => "使用工具",
                    Some("ImageView") => "查看图片",
                    Some("Extension") if item["kind"] == "web.search" => "查阅公开资料",
                    Some("SubAgentActivity") => {
                        if let Some(path) = item["agent_path"].as_str().filter(|s| {
                            s.starts_with("/root/") && s.len() < 192 && *s != member.path
                        }) {
                            let action = match item["kind"].as_str() {
                                Some("started") => Action::Assign,
                                Some("completed") => Action::Return,
                                Some("cancelled" | "interrupted" | "failed" | "closed") => {
                                    Action::Stop
                                }
                                _ => return,
                            };
                            let (from, to) = if action == Action::Assign {
                                (member.path.as_str(), path)
                            } else {
                                (path, member.path.as_str())
                            };
                            self.events.push(Activity::new(ts, action, from, to));
                        }
                        "协调蜂群"
                    }
                    _ => return,
                };
                member.state = State::Working;
                member.activity = label;
                member.updated = ts;
            }
            _ => return,
        }
        self.trim()
    }
    fn mail(&mut self, ts: i64, p: &Value) {
        let Some(from) = p["author"]
            .as_str()
            .filter(|s| s.len() < 192 && s.starts_with("/root"))
        else {
            return;
        };
        if p["recipient"] != self.member.path || from == self.member.path {
            return;
        }
        let Some(plain) = p["content"]
            .as_array()
            .and_then(|a| a.iter().find(|s| s["type"] == "input_text"))
            .and_then(|a| a["text"].as_str())
        else {
            return;
        };
        let action = match plain.lines().next() {
            Some("Message Type: FINAL_ANSWER") => Action::Deliver,
            Some("Message Type: MESSAGE") => Action::Message,
            Some("Message Type: NEW_TASK" | "Message Type: FOLLOWUP_TASK") => Action::Assign,
            _ => return,
        };
        self.events
            .push(Activity::new(ts, action, from, &self.member.path));
        self.trim()
    }
    fn trim(&mut self) {
        if self.events.len() > 24 {
            self.events.drain(..8);
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    fn toy() -> Tail {
        Tail {
            member: Member {
                queen: true,
                id: "a".to_owned(),
                path: "/root".into(),
                ..Member::default()
            },
            ..Tail::default()
        }
    }
    #[test]
    fn fragmented_utf8_foreign_members_and_untrusted_payloads() {
        let mut t = toy();
        let src = r#"{"timestamp":"2026-12-24T00:00:00Z","type":"event_msg","payload":{"type":"task_started","turn_id":"t","started_at":1798070400}}
{"timestamp":"2026-12-24T00:00:02Z","type":"event_msg","payload":{"type":"item_completed","thread_id":"b","turn_id":"t","item":{"type":"CommandExecution"}}}
{"timestamp":"2026-12-24T00:00:03Z","type":"event_msg","payload":{"type":"turn_aborted","turn_id":"other"}}
{"timestamp":"2026-12-24T00:00:05Z","type":"response_item","payload":{"type":"agent_message","author":"/root/b","recipient":"/root","content":[{"type":"input_text","text":"Message Type: MESSAGE\nPayload:\n私人内容"}]}}
"#;
        let cut = src.find("私人").unwrap_or_default() + 1;
        t.consume(&src.as_bytes()[..cut]);
        assert_eq!(t.member.activity, "开始处理");
        assert_eq!(t.member.state, State::Working);
        assert!(t.events.is_empty());
        t.consume(&src.as_bytes()[cut..]);
        assert_eq!(t.events.len(), 1);
        assert_eq!(t.events[0].action, Action::Message);
        assert!(!format!("{:?}", t.events).contains("私人"));
        t.consume(b"{\"timestamp\":\"2026-12-24T00:02:00Z\",\"type\":\"event_msg\",\"payload\":{\"type\":\"turn_aborted\",\"turn_id\":\"t\"}}\n");
        assert_eq!(t.member.state, State::Stopped);
        assert_eq!(t.member.elapsed(1798070600), "02:00");
    }
    #[test]
    fn reads_only_appends_and_never_files_outside_sessions() -> std::io::Result<()> {
        let id = "01234567-89ab-cdef-0123-456789abcdef";
        let dir = std::env::temp_dir().join(format!("MuelleHive-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("sessions"))?;
        let sessions = dir.join("sessions").canonicalize()?;
        let name = format!("rollout-2026-12-24-{id}.jsonl");
        let out = dir.join(&name);
        std::fs::write(&out, b"outside")?;
        assert_eq!(trusted(&out, &sessions, id), None);
        let path = sessions.join(&name);
        let mut file = File::create(&path)?;
        writeln!(
            file,
            "{}",
            r#"{"timestamp":"2026-12-24T00:00:00Z","type":"event_msg","payload":{"type":"task_started","turn_id":"t","started_at":1798070400}}"#
        )?;
        file.write_all(&vec![b'a'; WINDOW as usize + 100])?;
        writeln!(file)?;
        writeln!(
            file,
            "{}",
            r#"{"timestamp":"2026-12-24T00:00:05Z","type":"event_msg","payload":{"type":"item_completed","thread_id":"a","turn_id":"t","item":{"type":"FileChange"}}}"#
        )?;
        assert!(trusted(&path, &sessions, id).is_some());
        assert!(trusted(&path, &sessions, "00000000-0000-0000-0000-000000000000").is_none());
        let mut t = toy();
        t.location = path.clone();
        t.read()?;
        assert_eq!(t.member.state, State::Working);
        assert_eq!(t.member.start, 1798070400);
        let cold = t.bytes;
        for _ in 0..16 {
            assert!(!t.read()?)
        }
        assert_eq!(cold, t.bytes);
        let mut gap = vec![b'x'; (WINDOW * 3) as usize];
        gap.extend_from_slice(b"\n{\"timestamp\":\"2026-12-24T00:00:07Z\",\"type\":\"event_msg\",\"payload\":{\"type\":\"item_completed\",\"thread_id\":\"a\",\"turn_id\":\"t\",\"item\":{\"type\":\"ImageView\"}}}\n");
        file.write_all(&gap)?;
        assert!(t.read()?);
        assert_eq!(t.member.start, 1798070400);
        assert_eq!(t.bytes - cold, WINDOW);
        let cold = t.bytes;
        let end=b"{\"timestamp\":\"2026-12-24T00:00:12Z\",\"type\":\"event_msg\",\"payload\":{\"type\":\"task_complete\",\"turn_id\":\"t\"}}\n";
        file.write_all(end)?;
        assert!(t.read()?);
        assert_eq!(t.bytes - cold, end.len() as u64);
        assert_eq!(t.member.elapsed(1798100000), "00:12");
        drop(file);
        std::fs::remove_file(path)?;
        std::fs::remove_file(out)?;
        std::fs::remove_dir(sessions)?;
        std::fs::remove_dir(dir)
    }
}
