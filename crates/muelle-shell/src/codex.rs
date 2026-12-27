//! The local Codex thread directory. Remains on the worker that owns its
//! read-only Windows SQLite connection. No prompt or response columns.
use crate::app_badges::Database;
use std::{
    fs,
    path::{Path, PathBuf},
};

pub fn index_file(home: &Path) -> Option<PathBuf> {
    fs::read_dir(home)
        .ok()?
        .flatten()
        .filter_map(|e| {
            let file = e.file_name();
            let n = file
                .to_str()?
                .strip_prefix("state_")?
                .strip_suffix(".sqlite")?
                .parse::<u32>()
                .ok()?;
            e.file_type().ok()?.is_file().then(|| (n, e.path()))
        })
        .max_by_key(|p| p.0)
        .map(|p| p.1)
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

pub fn trusted_rollout(path: &Path, sessions: &Path, id: &str) -> Option<PathBuf> {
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

#[derive(Clone, Debug, PartialEq)]
pub struct Thread {
    pub id: String,
    pub parent: String,
    /// The index does not record a spawn edge for an app-created task.
    /// The watcher must verify its originating delivery before attaching it.
    pub independent: bool,
    pub path: String,
    pub name: String,
    pub rollout: PathBuf,
    pub updated: i64,
}

pub struct Index(Database);

impl Index {
    pub fn open(path: &Path) -> Option<Self> {
        let db = Database::read_only(path.to_str()?)?;
        Some(Self(db))
    }

    /// Consult the existing index instead of walking the full session tree.
    /// Quota is shared across live and archived threads. Never read their text.
    pub fn recent_rollouts(&self) -> Option<Vec<(String, PathBuf)>> {
        let mut rows = Vec::new();
        self.0.columns(
            "SELECT id, rollout_path FROM threads WHERE rollout_path IS NOT NULL
             ORDER BY updated_at DESC LIMIT 16",
            |[id, path]| rows.push((id, PathBuf::from(path))),
        )?;
        Some(rows)
    }

    pub fn revision(&self) -> Option<i64> {
        self.0.data_version()
    }

    /// Return visible user roots, independent task candidates and their
    /// descendants. Reviews and unrelated system tasks are never candidates.
    pub fn directory(&self) -> Option<Vec<Thread>> {
        let mut rows = Vec::new();
        self.0.columns(
            "WITH RECURSIVE roots(id) AS (
                 SELECT id FROM threads
                 WHERE archived=0 AND thread_source='user'
                   AND (agent_path IS NULL OR agent_path='/root')
                 ORDER BY updated_at DESC LIMIT 96
             ), delegated(id) AS (
                 SELECT id FROM threads
                 WHERE archived=0 AND thread_source='agent_created_thread'
                 ORDER BY updated_at DESC LIMIT 96
             ), visible(id) AS (
                 SELECT id FROM roots UNION SELECT id FROM delegated UNION
                 SELECT e.child_thread_id FROM thread_spawn_edges e
                 JOIN visible v ON v.id=e.parent_thread_id LIMIT 768
             )
             SELECT t.id, e.parent_thread_id, t.agent_path,
                    substr(CASE WHEN t.thread_source IN ('user','agent_created_thread') THEN t.name
                                ELSE t.agent_nickname END,1,100),
                    t.rollout_path, t.updated_at, t.thread_source
             FROM visible v JOIN threads t ON t.id=v.id
             LEFT JOIN thread_spawn_edges e ON e.child_thread_id=t.id
             WHERE t.archived=0 AND t.thread_source IN ('user','subagent','agent_created_thread')
             ORDER BY t.updated_at DESC,t.created_at DESC,t.id",
            |[id, parent, path, name, rollout, updated, source]| {
                rows.push(Thread {
                    id,
                    parent,
                    independent: source == "agent_created_thread",
                    path,
                    name,
                    rollout: rollout.into(),
                    updated: updated.parse().unwrap_or_default(),
                });
            },
        )?;
        Some(rows)
    }
}
