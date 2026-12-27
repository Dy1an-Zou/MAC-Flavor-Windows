//! Codex Desktop's independent tasks have no spawn edge. Only a genuine
//! create_thread delivery in a trusted child's prelude proves that edge.
//! Never infer parents from names, working folders, chat text or later mail.
use super::model::{Action, Activity};
use muelle_shell::codex::{Thread, trusted_rollout};
use serde_json::Value;
use std::{
    collections::{HashMap, HashSet},
    fs::File,
    io::Read,
    path::{Path, PathBuf},
};

#[derive(Default)]
pub(super) struct Links(HashMap<String, Entry>);
struct Entry {
    path: PathBuf,
    updated: i64,
    edge: Option<(String, i64)>,
}

pub(super) fn delegation<'a>(item: &'a Value, name: &str) -> Option<&'a str> {
    if item["type"] != "FunctionCallOutput"
        || item["name"] != name
        || item["namespace"] != "codex_app"
        || item["kind"] != "delegation"
    {
        return None;
    }
    let mut header = item["output"].as_str()?.lines();
    if header.next()? != "<codex_delegation>" {
        return None;
    }
    let id = header
        .next()?
        .trim()
        .strip_prefix("<source_thread_id>")?
        .strip_suffix("</source_thread_id>")?;
    if !header.next()?.trim_start().starts_with("<input>") {
        return None;
    }
    (id.len() == 36
        && id.bytes().enumerate().all(|(i, b)| {
            if matches!(i, 8 | 13 | 18 | 23) {
                b == b'-'
            } else {
                b.is_ascii_hexdigit()
            }
        }))
    .then_some(id)
}

fn creation(bytes: &[u8], id: &str) -> Option<(String, i64)> {
    for line in bytes.split(|b| *b == b'\n') {
        if line.len() > 128 * 1024
            || memchr::memmem::find(&line[..line.len().min(520)], b"FunctionCallOutput").is_none()
        {
            continue;
        }
        let Ok(v) = serde_json::from_slice::<Value>(line) else {
            continue;
        };
        let p = &v["payload"];
        if v["type"] != "event_msg" || p["type"] != "item_completed" || p["thread_id"] != id {
            continue;
        }
        if let Some(source) = delegation(&p["item"], "create_thread").filter(|&s| s != id) {
            let at = chrono::DateTime::parse_from_rfc3339(v["timestamp"].as_str()?)
                .ok()?
                .timestamp_millis();
            return Some((source.to_owned(), at));
        }
    }
    None
}

impl Links {
    pub fn resolve(&mut self, sessions: &Path, rows: &mut Vec<Thread>) {
        let mut buffer = Vec::new();
        let present: HashSet<_> = rows.iter().map(|r| r.id.clone()).collect();
        self.0.retain(|id, _| present.contains(id));
        for row in rows.iter_mut().filter(|r| r.independent) {
            let cached = self.0.get(&row.id).is_some_and(|e| {
                e.path == row.rollout && (e.edge.is_some() || e.updated == row.updated)
            });
            if !cached {
                buffer.clear();
                let edge = trusted_rollout(&row.rollout, sessions, &row.id)
                    .and_then(|path| File::open(path).ok())
                    .and_then(|file| file.take(512 * 1024).read_to_end(&mut buffer).ok())
                    .and_then(|_| creation(&buffer, &row.id));
                self.0.insert(
                    row.id.clone(),
                    Entry {
                        path: row.rollout.clone(),
                        updated: row.updated,
                        edge,
                    },
                );
            }
            row.parent.clear();
            if let Some((id, _)) = self.0.get(&row.id).and_then(|e| e.edge.as_ref()) {
                row.parent.clone_from(id);
                row.path = format!("/task/{}", row.id);
            }
        }
        rows.retain(|r| !r.independent || present.contains(&r.parent));
        // A child can spawn its own /root/review. Keep it separate from the
        // main controller's /root/review, including a nested agent's mail.
        let parents: HashMap<_, _> = rows
            .iter()
            .map(|r| (r.id.clone(), r.parent.clone()))
            .collect();
        for row in rows
            .iter_mut()
            .filter(|r| !r.independent && r.path.starts_with("/root/"))
        {
            let mut id = &row.parent;
            for _ in 0..96 {
                if self.0.contains_key(id) {
                    row.path = format!("/task/{id}{}", &row.path[5..]);
                    break;
                }
                let Some(p) = parents.get(id).filter(|p| !p.is_empty()) else {
                    break;
                };
                id = p;
            }
        }
    }
    pub fn dispatch(&self, id: &str, from: &str, to: &str) -> Option<Activity> {
        let (_, ts) = self.0.get(id)?.edge.as_ref()?;
        Some(Activity::new(*ts, Action::Assign, from, to))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_the_recipient_create_delivery_establishes_a_parent() {
        let parent = "00000000-1111-2222-3333-444444444444";
        let id = "00000000-1111-2222-3333-555555555555";
        let event = serde_json::json!({"timestamp":"2026-12-23T00:00:02Z","type":"event_msg","payload":{
            "type":"item_completed","thread_id":id,"item":{
                "type":"FunctionCallOutput","kind":"delegation","namespace":"codex_app","name":"create_thread",
                "output":format!("<codex_delegation>\n  <source_thread_id>{parent}</source_thread_id>\n  <input>private</input>\n</codex_delegation>")
            }
        }});
        let parse = |v: &Value| creation(v.to_string().as_bytes(), id);
        assert_eq!(parse(&event).as_ref().map(|p| p.0.as_str()), Some(parent));
        for (path, bad) in [
            ("/type", "response_item"),
            ("/payload/type", "agent_message"),
            ("/payload/thread_id", parent),
            ("/payload/item/type", "AgentMessage"),
            ("/payload/item/name", "send_message_to_thread"),
            ("/payload/item/kind", "user"),
            ("/payload/item/namespace", "elsewhere"),
        ] {
            let mut v = event.clone();
            *v.pointer_mut(path).expect("fixture") = Value::from(bad);
            assert_eq!(parse(&v), None, "{path}");
        }
        let mut v = event.clone();
        v["payload"]["item"]["output"] = Value::from(format!(
            "quoted text\n{}",
            event["payload"]["item"]["output"]
                .as_str()
                .unwrap_or_default()
        ));
        assert_eq!(parse(&v), None);
    }
}
