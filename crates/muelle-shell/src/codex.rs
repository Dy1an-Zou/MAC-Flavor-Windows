//! The local Codex thread directory. Remains on the worker that owns its
//! read-only Windows SQLite connection. No prompt or response columns.
use crate::app_badges::Database;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, PartialEq)]
pub struct Thread {
    pub id: String,
    pub parent: String,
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

    pub fn revision(&self) -> Option<i64> {
        self.0.data_version()
    }

    /// Explicitly exclude reviews, system tasks and other non-user roots.
    /// Only follow edges rooted in a visible conversation.
    pub fn directory(&self) -> Option<Vec<Thread>> {
        let mut rows = Vec::new();
        self.0.columns(
            "WITH RECURSIVE roots(id) AS (
                 SELECT id FROM threads
                 WHERE archived=0 AND thread_source='user'
                   AND (agent_path IS NULL OR agent_path='/root')
                 ORDER BY updated_at DESC LIMIT 96
             ), visible(id) AS (
                 SELECT id FROM roots UNION
                 SELECT e.child_thread_id FROM thread_spawn_edges e
                 JOIN visible v ON v.id=e.parent_thread_id LIMIT 768
             )
             SELECT t.id, e.parent_thread_id, t.agent_path,
                    substr(CASE WHEN t.thread_source='user' THEN t.name
                                ELSE t.agent_nickname END,1,100),
                    t.rollout_path, t.updated_at
             FROM visible v JOIN threads t ON t.id=v.id
             LEFT JOIN thread_spawn_edges e ON e.child_thread_id=t.id
             WHERE t.archived=0 AND t.thread_source IN ('user','subagent')
             ORDER BY t.updated_at DESC,t.created_at DESC,t.id",
            |[id, parent, path, name, rollout, updated]| {
                rows.push(Thread {
                    id,
                    parent,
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
