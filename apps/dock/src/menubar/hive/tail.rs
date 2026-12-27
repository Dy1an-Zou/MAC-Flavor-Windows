//! A bounded, incremental reader for one rollout. Everything used by the
//! animation is derived from public event types, never from response text.
mod start;
use super::{
    links::delegation,
    model::{Action, Activity, Member, State},
};
use muelle_shell::codex::{Thread, trusted_rollout as trusted};
use serde_json::Value;
use std::{
    fs::File,
    io::{Read, Seek, SeekFrom},
    path::{Path, PathBuf},
    time::SystemTime,
};

const WINDOW: u64 = 192 * 1024;
const MAX_LINE: usize = 128 * 1024;

// A replacement can be larger than the previous rollout. Size alone cannot
// distinguish that case from an append. Only query an already-open handle.
fn file_key(file: &File) -> Option<(u32, u32, u32)> {
    use std::os::windows::io::AsRawHandle;
    use windows::Win32::{
        Foundation::HANDLE,
        Storage::FileSystem::{BY_HANDLE_FILE_INFORMATION, GetFileInformationByHandle},
    };
    let mut info = BY_HANDLE_FILE_INFORMATION::default();
    // SAFETY: The borrowed file stays open and the output is a complete record.
    unsafe { GetFileInformationByHandle(HANDLE(file.as_raw_handle()), &mut info) }.ok()?;
    Some((
        info.dwVolumeSerialNumber,
        info.nFileIndexHigh,
        info.nFileIndexLow,
    ))
}

#[derive(Default)]
pub(super) struct Tail {
    pub member: Member,
    location: PathBuf,
    offset: u64,
    modified: Option<SystemTime>,
    key: Option<(u32, u32, u32)>,
    partial: Vec<u8>,
    skipping: bool,
    turn: String,
    // Binding comes from the child's verified create_thread envelope.
    controller: Option<(String, String)>,
    pub events: Vec<Activity>,
    event_sequence: u64,
    #[cfg(test)]
    pub bytes: u64,
}

impl Tail {
    pub fn new(row: &Thread, sessions: &Path, root: bool, controller: Option<String>) -> Self {
        let mut t = Self {
            location: trusted(&row.rollout, sessions, &row.id).unwrap_or_default(),
            member: Member::from_row(row, root),
            controller: controller.map(|path| (row.parent.clone(), path)),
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
        let before = self.visible_state();
        let key = file_key(&file);
        let replaced = self.offset == 0 || len <= self.offset || self.key != key;
        let reset = replaced || len - self.offset > WINDOW * 2;
        // If a large attachment arrives while watching the same turn,
        // verify the turn ID and reuse its known start instead of repeatedly
        // walking back through many MiB of tool output.
        let prior = (reset
            && !replaced
            && len > self.offset
            && self.member.state == State::Working
            && self.member.start > 0
            && !self.turn.is_empty())
        .then(|| (self.turn.clone(), self.member.start));
        if reset {
            self.member.reset();
            // Large appends skip bytes, not history. The last WINDOW starts
            // strictly after the old offset, so replay cannot add duplicates.
            if replaced {
                self.events.clear();
            }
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
        self.key = key;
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
        // Most appends are tokens or tool payloads that the UI does not
        // display. Don't clone an entire snapshot for those.
        Ok(reset || before != self.visible_state())
    }

    fn visible_state(&self) -> (State, i64, i64, i64, &'static str, u64) {
        let m = &self.member;
        (
            m.state,
            m.start,
            m.end,
            m.updated,
            m.activity,
            self.event_sequence,
        )
    }

    fn recover_start(&mut self, file: &mut File, mut cursor: u64) -> std::io::Result<()> {
        if cursor > 2 * 1024 * 1024 && self.find_turn_start(file, cursor)? {
            return Ok(());
        }
        let mut buf = Vec::new();
        let mut suffix = Vec::new();
        // Long primary turns can contain many images. Bound the one-off
        // backward search more tightly for the (possibly many) children.
        let mib = if self.member.queen {
            96
        } else if self.member.independent() {
            32
        } else {
            8
        };
        let stop = cursor.saturating_sub(mib * 1024 * 1024);
        // Include the partial first record of the forward slice.
        let mut rest = [0u8; 8192];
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
            // Reverse SIMD newline search skips multi-MiB tool output without
            // inspecting every byte in a scalar predicate. A record split at
            // the left boundary is considered in the next block.
            let mut end = buf.len();
            while end > 0 {
                let start = match memchr::memrchr(b'\n', &buf[..end]) {
                    Some(pos) => pos + 1,
                    None if cursor == 0 => 0,
                    None => break,
                };
                let line = &buf[start..end];
                end = start.saturating_sub(1);
                if start > n || line.len() > 8192 || !line.starts_with(b"{") {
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
                        if !self.member.queen
                            && !self.member.independent()
                            && p["turn_attribution"]["parent_turn_id"].is_null()
                        {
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
            suffix.extend_from_slice(&buf[..n.min(8192)]);
        }
        Ok(())
    }

    fn consume(&mut self, bytes: &[u8]) {
        let mut start = 0;
        for next in memchr::memchr_iter(b'\n', bytes)
            .map(|i| i + 1)
            .chain((!bytes.is_empty() && !bytes.ends_with(b"\n")).then_some(bytes.len()))
        {
            let part = &bytes[start..next];
            start = next;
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
        // Inspect only the header before rejecting a large, unrelated tool
        // response. A split UTF-8 codepoint in this prefix is harmless.
        let header = &line[..180.min(line.len())];
        let has = |key: &[u8]| memchr::memmem::find(header, key).is_some();
        if !(has(b"\"event_msg\"") || has(b"\"agent_message\""))
            || has(b"\"token_count\"")
            || has(b"\"thread_settings_applied\"")
        {
            return;
        }
        let Ok(v) = serde_json::from_slice::<Value>(line) else {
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
        let turn = p["turn_id"].as_str().unwrap_or_default();
        if kind == "item_completed"
            && p["thread_id"] == self.member.id
            && let Some(event) = self.control(ts, &p["item"])
        {
            self.event_sequence = self.event_sequence.wrapping_add(1);
            self.events.push(event);
            self.trim();
        }
        let member = &mut self.member;
        if kind == "task_started" {
            if !member.queen
                && !member.independent()
                && p["turn_attribution"]["parent_turn_id"].is_null()
            {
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
                        if let Some(path) = item["agent_path"]
                            .as_str()
                            .filter(|s| s.starts_with("/root/"))
                            .and_then(|s| member.local_path(s))
                            .filter(|s| s != &member.path)
                        {
                            let action = match item["kind"].as_str() {
                                Some("started") => Action::Assign,
                                Some("completed") => Action::Return,
                                Some("cancelled" | "interrupted" | "failed" | "closed") => {
                                    Action::Stop
                                }
                                _ => return,
                            };
                            let (from, to) = if action == Action::Assign {
                                (member.path.as_str(), path.as_str())
                            } else {
                                (path.as_str(), member.path.as_str())
                            };
                            self.event_sequence = self.event_sequence.wrapping_add(1);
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
    // Read both directions on the independent child's side only. A successful
    // send is a report, never evidence of acceptance or task completion.
    fn control(&self, ts: i64, item: &Value) -> Option<Activity> {
        let (id, path) = self.controller.as_ref()?;
        let child = &self.member.path;
        if delegation(item, "send_message_to_thread") == Some(id.as_str()) {
            return Some(Activity::new(ts, Action::Guide, path, child));
        }
        if item["type"] != "McpToolCall"
            || item["server"] != "codex_app"
            || item["tool"] != "send_message_to_thread"
            || item["status"] != "completed"
            || item["arguments"]["threadId"] != id.as_str()
            || item["arguments"]
                .get("hostId")
                .is_some_and(|v| v != "local")
            || item["result"]["isError"] != false
        {
            return None;
        }
        let ack =
            serde_json::from_str::<Value>(item["result"]["content"][0]["text"].as_str()?).ok()?;
        (ack["threadId"] == id.as_str()).then(|| Activity::new(ts, Action::Report, child, path))
    }
    fn mail(&mut self, ts: i64, p: &Value) {
        let Some(from) = p["author"].as_str().and_then(|s| self.member.local_path(s)) else {
            return;
        };
        if p["recipient"]
            .as_str()
            .and_then(|s| self.member.local_path(s))
            .as_ref()
            != Some(&self.member.path)
            || from == self.member.path
        {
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
        self.event_sequence = self.event_sequence.wrapping_add(1);
        self.events
            .push(Activity::new(ts, action, &from, &self.member.path));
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
    fn real_controller_envelopes_give_direction_without_claiming_completion() {
        use serde_json::json;
        let mut t = toy();
        let parent = "01a21234-1111-2222-3333-444444444444";
        let stranger = "01a21234-1111-2222-3333-555555555555";
        t.member.queen = false;
        t.member.path = "/task/a".into();
        t.controller = Some((parent.into(), "/root".into()));
        let event = |item: Value| {
            json!({"timestamp":"2026-12-26T01:00:00Z","type":"event_msg",
            "payload":{"type":"item_completed","turn_id":"t","thread_id":"a","item":item}})
        };
        let inbound = |id: &str| {
            json!({"type":"FunctionCallOutput","name":"send_message_to_thread",
            "namespace":"codex_app","kind":"delegation",
            "output":format!("<codex_delegation>\n  <source_thread_id>{id}</source_thread_id>\n  <input>hello</input>\n</codex_delegation>")})
        };
        let outbound = json!({"type":"McpToolCall","server":"codex_app","tool":"send_message_to_thread",
            "status":"completed","arguments":{"hostId":"local","threadId":parent,"message":"private"},
            "result":{"isError":false,"content":[{"type":"text","text":json!({"threadId":parent}).to_string()}]}});
        let apply = |t: &mut Tail, v: Value| t.line(v.to_string().as_bytes());
        apply(
            &mut t,
            json!({"timestamp":"2026-12-26T00:59:59Z","type":"event_msg",
            "payload":{"type":"task_started","turn_id":"t"}}),
        );
        assert_eq!(t.member.state, State::Working);
        apply(&mut t, event(inbound(stranger)));
        let mut foreign = event(inbound(parent));
        foreign["payload"]["thread_id"] = json!(stranger);
        apply(&mut t, foreign);
        for (key, bad) in [
            ("/arguments/hostId", json!("remote")),
            ("/arguments/hostId", json!(42)),
            ("/arguments/threadId", json!(stranger)),
            ("/server", json!("other")),
            ("/status", json!("failed")),
            ("/result/isError", json!(true)),
            ("/tool", json!("read_thread")),
            (
                "/result/content/0/text",
                json!(json!({"threadId":stranger}).to_string()),
            ),
        ] {
            let mut item = outbound.clone();
            *item.pointer_mut(key).expect("fixture key") = bad;
            apply(&mut t, event(item));
            assert!(t.events.is_empty(), "{key}");
        }
        apply(&mut t, event(inbound(parent)));
        apply(&mut t, event(outbound));
        assert_eq!(t.events.len(), 2);
        let e = &t.events[0];
        assert_eq!(e, &Activity::new(e.at, Action::Guide, "/root", "/task/a"));
        let e = &t.events[1];
        assert_eq!(e, &Activity::new(e.at, Action::Report, "/task/a", "/root"));
        assert_eq!(t.member.state, State::Working);
        assert_eq!(t.member.end, 0);
        apply(
            &mut t,
            event(json!({"type":"SubAgentActivity","agent_path":"/root/review","kind":"started"})),
        );
        let e = t.events.last().expect("subagent");
        assert_eq!(
            e,
            &Activity::new(e.at, Action::Assign, "/task/a", "/task/a/review")
        );
        t.controller = None;
        apply(&mut t, event(inbound(parent)));
        assert_eq!(t.events.len(), 3);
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
        file.write_all(br#"{"timestamp":"2026-12-24T00:00:00Z","type":"event_msg","payload":{"type":"task_started","turn_id":"t","started_at":1798070400}}
"#)?;
        file.write_all(&vec![b'a'; WINDOW as usize + 100])?;
        writeln!(file)?;
        file.write_all(br#"{"timestamp":"2026-12-24T00:00:05Z","type":"event_msg","payload":{"type":"item_completed","thread_id":"a","turn_id":"t","item":{"type":"FileChange"}}}
"#)?;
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
        t.events.push(Activity::new(
            1798070405,
            Action::Message,
            "/root/a",
            "/root",
        ));
        let mut gap = vec![b'x'; (WINDOW * 3) as usize];
        gap.extend_from_slice(b"\n{\"timestamp\":\"2026-12-24T00:00:07Z\",\"type\":\"event_msg\",\"payload\":{\"type\":\"item_completed\",\"thread_id\":\"a\",\"turn_id\":\"t\",\"item\":{\"type\":\"ImageView\"}}}\n");
        file.write_all(&gap)?;
        assert!(t.read()?);
        assert_eq!(t.member.start, 1798070400);
        assert_eq!(t.bytes - cold, WINDOW);
        assert_eq!(
            t.events
                .iter()
                .filter(|a| a.action == Action::Message)
                .count(),
            1
        );
        let cold = t.bytes;
        let end=b"{\"timestamp\":\"2026-12-24T00:00:12Z\",\"type\":\"event_msg\",\"payload\":{\"type\":\"task_complete\",\"turn_id\":\"t\"}}\n";
        file.write_all(end)?;
        assert!(t.read()?);
        assert_eq!(t.bytes - cold, end.len() as u64);
        assert_eq!(t.member.elapsed(1798100000), "00:12");
        drop(file);
        let other = sessions.join("replacement.tmp");
        let mut file = File::create(&other)?;
        file.set_len(t.offset + WINDOW * 3)?;
        std::fs::rename(&other, &path)?;
        assert!(t.read()?);
        assert!(t.events.is_empty());
        assert_eq!(t.member.start, 0);
        t.events
            .push(Activity::new(23, Action::Message, "/root/a", "/root"));
        file.set_len(0)?;
        assert!(t.read()?);
        assert!(t.events.is_empty());

        // A start record can straddle the 256 KiB recovery boundary. Its
        // remaining fields may be longer than the first 1 KiB of the next block.
        file.seek(SeekFrom::Start(0))?;
        let mut start = serde_json::json!({
            "type": "event_msg",
            "payload": { "type": "task_started", "turn_id": "split", "started_at": 42 },
            "metadata": "a".repeat(3000),
        })
        .to_string();
        start.push('\n');
        file.write_all(start.as_bytes())?;
        let cursor = 256 * 1024 + 32;
        file.write_all(&vec![b'x'; cursor - start.len()])?;
        t.recover_start(&mut File::open(&path)?, cursor as u64)?;
        assert_eq!(t.member.start, 42);
        assert_eq!(t.turn, "split");
        drop(file);
        std::fs::remove_file(path)?;
        std::fs::remove_file(out)?;
        std::fs::remove_dir(sessions)?;
        std::fs::remove_dir(dir)
    }
}
