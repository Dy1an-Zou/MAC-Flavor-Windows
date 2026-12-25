//! Codex quota from its API or, offline, from its local session logs.

use chrono::DateTime;
use reqwest::blocking::Client;
use serde_json::Value;
use std::{
    env, fs,
    io::{Read, Seek, SeekFrom},
    path::{Path, PathBuf},
    time::SystemTime,
};

use super::{ProviderUsage, State, Window, home, percent, ready, sign_in, unavailable};

pub(super) fn fetch_codex(client: &Client) -> ProviderUsage {
    let Some(root) = env::var_os("CODEX_HOME")
        .map(PathBuf::from)
        .or_else(|| home().map(|path| path.join(".codex")))
    else {
        return sign_in();
    };
    let Ok(contents) = fs::read(root.join("auth.json")) else {
        return local_codex(&root, None).unwrap_or_else(sign_in);
    };
    let Ok(credentials) = serde_json::from_slice::<Value>(&contents) else {
        return local_codex(&root, None).unwrap_or_else(unavailable);
    };
    let Some(token) = credentials
        .pointer("/tokens/access_token")
        .and_then(Value::as_str)
        .filter(|token| !token.is_empty())
    else {
        return local_codex(&root, None).unwrap_or_else(sign_in);
    };
    let account = credentials
        .pointer("/tokens/account_id")
        .and_then(Value::as_str)
        .filter(|id| !id.is_empty());
    let mut request = client
        .get("https://chatgpt.com/backend-api/wham/usage")
        .bearer_auth(token);
    if let Some(account) = account {
        request = request.header("ChatGPT-Account-ID", account);
    }
    let mut result = match request.send() {
        Ok(response) if matches!(response.status().as_u16(), 401 | 403) => sign_in(),
        response => {
            let windows = response
                .and_then(|res| res.error_for_status()?.text())
                .ok()
                .and_then(|body| serde_json::from_str::<Value>(&body).ok())
                .map(|body| parse_codex(&body))
                .unwrap_or_default();
            if windows.is_empty() {
                local_codex(&root, account).unwrap_or_else(unavailable)
            } else {
                ready(windows)
            }
        }
    };
    result.codex_scope = Some(scope(&root, account));
    result
}

fn scope(root: &Path, account: Option<&str>) -> u64 {
    use std::hash::{DefaultHasher, Hash, Hasher};
    let mut hasher = DefaultHasher::new();
    (root, account).hash(&mut hasher);
    hasher.finish()
}

const CANDIDATES: usize = 16;
const TAIL_BYTES: u64 = 256 * 1024;

fn indexed_rollouts(root: &Path) -> Option<Vec<PathBuf>> {
    use muelle_shell::codex::{Index, index_file, trusted_rollout};
    let rows = Index::open(&index_file(root)?)?.recent_rollouts()?;
    let roots = ["sessions", "archived_sessions"].map(|dir| root.join(dir).canonicalize().ok());
    Some(
        rows.into_iter()
            .filter_map(|(id, path)| {
                roots
                    .iter()
                    .flatten()
                    .find_map(|dir| trusted_rollout(&path, dir, &id))
            })
            .collect(),
    )
}

/// Compatibility path when there is no usable index. Keep only the newest
/// candidates, skip directory links and never materialize a list of all paths.
fn recent_rollouts(root: &Path) -> Vec<PathBuf> {
    use std::{cmp::Reverse, collections::BinaryHeap, os::windows::fs::MetadataExt};
    let mut recent = BinaryHeap::with_capacity(CANDIDATES + 1);
    let mut pending = vec![root.join("sessions"), root.join("archived_sessions")];
    while let Some(folder) = pending.pop() {
        let Ok(entries) = fs::read_dir(folder) else {
            continue;
        };
        for entry in entries.flatten() {
            let Ok(meta) = entry.metadata() else {
                continue;
            };
            if meta.file_attributes() & 0x400 != 0 {
                continue;
            } // Reparse point
            if meta.is_dir() {
                pending.push(entry.path());
            } else if meta.is_file()
                && entry.path().extension().is_some_and(|ext| ext == "jsonl")
                && let Ok(modified) = meta.modified()
            {
                recent.push(Reverse((modified, entry.path())));
                if recent.len() > CANDIDATES {
                    recent.pop();
                }
            }
        }
    }
    recent
        .into_sorted_vec()
        .into_iter()
        .map(|Reverse((_, path))| path)
        .collect()
}

fn local_codex(root: &Path, account: Option<&str>) -> Option<ProviderUsage> {
    let now = SystemTime::now();
    let mut scratch = Vec::new();
    let mut newest = |paths: Vec<PathBuf>| {
        paths
            .iter()
            .filter_map(|path| scan_rollout(path, account, now, &mut scratch))
            .max_by_key(|value| value.fetched_at)
    };
    let mut result = indexed_rollouts(root)
        .and_then(&mut newest)
        .or_else(|| newest(recent_rollouts(root)))?;
    result.codex_scope = Some(scope(root, account));
    Some(result)
}

fn scan_rollout(
    path: &Path,
    account: Option<&str>,
    now: SystemTime,
    tail: &mut Vec<u8>,
) -> Option<ProviderUsage> {
    let mut file = fs::File::open(path).ok()?;
    let length = file.metadata().ok()?.len();
    let start = length.saturating_sub(TAIL_BYTES);
    file.seek(SeekFrom::Start(start)).ok()?;
    tail.clear();
    file.take(length - start).read_to_end(tail).ok()?;
    let mut best = None;
    let mut remaining = tail.as_slice();
    let finder = memchr::memmem::FinderRev::new(b"\"rate_limits\"");
    while let Some(pos) = finder.rfind(remaining) {
        let start = memchr::memrchr(b'\n', &remaining[..pos]).map_or(0, |p| p + 1);
        let end = memchr::memchr(b'\n', &remaining[pos..]).map_or(remaining.len(), |p| pos + p);
        let line = &remaining[start..end];
        remaining = &remaining[..start];
        let Ok(record) = serde_json::from_slice::<Value>(line) else {
            continue;
        };
        if record.pointer("/payload/type").and_then(Value::as_str) != Some("token_count") {
            continue;
        }
        let Some(limits) = record.pointer("/payload/rate_limits") else {
            continue;
        };
        let owner = limits
            .get("account_id")
            .or_else(|| record.pointer("/payload/account_id"))
            .or_else(|| record.get("account_id"))
            .and_then(Value::as_str);
        if owner.is_some() && owner != account {
            continue;
        }
        let Some(timestamp) = record
            .get("timestamp")
            .and_then(Value::as_str)
            .and_then(|text| DateTime::parse_from_rfc3339(text).ok())
            .filter(|stamp| stamp.timestamp() >= 0)
            .map(SystemTime::from)
        else {
            continue;
        };
        if timestamp > now
            || best
                .as_ref()
                .is_some_and(|value: &ProviderUsage| value.fetched_at >= Some(timestamp))
        {
            continue;
        }
        let mut value = ProviderUsage {
            state: State::Ready,
            windows: parse_local_codex(limits),
            fetched_at: Some(timestamp),
            ..ProviderUsage::default()
        };
        super::monitor::expire_resets(&mut value, now);
        if !value.windows.is_empty() {
            best = Some(value);
        }
    }
    best
}

#[test]
fn offline_quota_compares_event_times_not_last_file_writes() -> std::io::Result<()> {
    let root = env::temp_dir().join(format!("mac-flavor-offline-{}", std::process::id()));
    let sessions = root.join("sessions");
    let archive = root.join("archived_sessions");
    fs::create_dir_all(&sessions)?;
    fs::create_dir_all(&archive)?;
    let now = chrono::Utc::now();
    let record = |ago, used: u32, resets: i64, id| {
        serde_json::json!({
            "timestamp": (now - chrono::Duration::seconds(ago)).to_rfc3339(),
            "type": "event_msg", "payload": { "type": "token_count", "account_id": id,
             "rate_limits": { "primary": {"used_percent": used, "window_minutes": 300,
             "resets_at": now.timestamp() + resets} } }
        })
        .to_string()
    };
    let a = sessions.join("recent.jsonl");
    let b = archive.join("last-write.jsonl");
    fs::write(
        &a,
        [
            record(60, 41, 60, "a"),
            record(30, 98, -1, "a"),
            record(10, 87, 60, "b"),
            record(70, 9, 60, "a"),
        ]
        .join("\n"),
    )?;
    fs::write(
        &b,
        format!("{}\n{{\"type\":\"event_msg\"}}\n", record(120, 12, 60, "a")),
    )?;
    let old = fs::File::options().write(true).open(&a)?;
    old.set_modified(SystemTime::now() - std::time::Duration::from_secs(600))?;
    drop(old);
    let current = local_codex(&root, Some("a"))
        .ok_or_else(|| std::io::Error::other("missing offline quota for a"))?;
    assert_eq!(current.windows[0].used_percent, 41);
    let switched = local_codex(&root, Some("b"))
        .ok_or_else(|| std::io::Error::other("missing offline quota for b"))?;
    assert_eq!(switched.windows[0].used_percent, 87);
    assert_ne!(current.codex_scope, switched.codex_scope);
    assert!(local_codex(&root, None).is_none());
    fs::remove_file(a)?;
    fs::remove_file(b)?;
    fs::remove_dir(archive)?;
    fs::remove_dir(sessions)?;
    fs::remove_dir(root)?;
    Ok(())
}

pub(super) fn parse_local_codex(limits: &Value) -> Vec<Window> {
    ["primary", "secondary"]
        .into_iter()
        .filter_map(|key| {
            let entry = limits.get(key)?;
            let used_percent = percent(entry.get("used_percent")?)?;
            let minutes = entry.get("window_minutes")?.as_i64()?;
            let resets_at = entry
                .get("resets_at")
                .and_then(Value::as_i64)
                .and_then(|seconds| DateTime::from_timestamp(seconds, 0));
            Some(Window {
                label: None,
                minutes,
                used_percent,
                resets_at,
            })
        })
        .collect()
}

pub(super) fn parse_codex(value: &Value) -> Vec<Window> {
    ["primary_window", "secondary_window"]
        .into_iter()
        .filter_map(|key| {
            let entry = value.get("rate_limit")?.get(key)?;
            let used_percent = percent(entry.get("used_percent")?)?;
            let minutes = entry.get("limit_window_seconds")?.as_i64()? / 60;
            let resets_at = entry
                .get("reset_at")
                .and_then(Value::as_i64)
                .and_then(|seconds| DateTime::from_timestamp(seconds, 0));
            Some(Window {
                label: None,
                minutes,
                used_percent,
                resets_at,
            })
        })
        .collect()
}
