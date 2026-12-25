//! Reading and saving `config.json` safely while Settings and the Dock share it.

use std::{
    env,
    fs::{self, File, TryLockError},
    io::{self, Write},
    path::{Path, PathBuf},
    thread,
    time::{Duration, Instant},
};

use thiserror::Error;

use crate::Config;

/// Error reading or saving the configuration.
#[derive(Debug, Error)]
pub enum ConfigError {
    #[error("could not access `{path}`: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: io::Error,
    },
    #[error("`{path}` is not a valid configuration: {source}")]
    Parse {
        path: PathBuf,
        #[source]
        source: serde_json::Error,
    },
    #[error("no recognized preferences to import")]
    EmptyImport,
    #[error("could not serialize the configuration")]
    Serialize(#[from] serde_json::Error),
}

/// Moves the settings folder from before the app was renamed to Muelle.
pub fn migrate_legacy_folder() {
    let roaming = PathBuf::from(env::var_os("APPDATA").unwrap_or_default());
    let (old, new) = (roaming.join("WinDock"), roaming.join("Muelle"));
    if old.is_dir() && !new.exists() {
        let _ = fs::rename(old, new);
    }
}

#[must_use]
pub fn default_path() -> PathBuf {
    PathBuf::from(env::var_os("APPDATA").unwrap_or_default())
        .join("Muelle")
        .join("config.json")
}

/// Reads the configuration. Returns `Ok(None)` if the file does not exist yet.
pub fn load(path: &Path) -> Result<Option<Config>, ConfigError> {
    let text = match fs::read(path) {
        Ok(text) => text,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(source) => {
            return Err(ConfigError::Io {
                path: path.to_owned(),
                source,
            });
        }
    };
    // Notepad on older Windows 10 and PowerShell 5.1's UTF8 encoding start the
    // file with a byte order mark, which is not JSON.
    let text = text.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&text);
    serde_json::from_slice(text)
        .map(|config: Config| Some(config.sanitized()))
        .map_err(|source| ConfigError::Parse {
            path: path.to_owned(),
            source,
        })
}

/// Replaces the configuration under the same lock used by incremental edits.
pub fn save(path: &Path, config: &Config) -> Result<(), ConfigError> {
    let _lock = lock_for_write(path)?;
    write_config(path, config)
}

/// Reads, changes and publishes one version while other writers wait. Readers
/// can still load the last complete version without acquiring the lock.
pub fn update(
    path: &Path,
    edit: impl FnOnce(Option<Config>) -> Result<Config, ConfigError>,
) -> Result<Config, ConfigError> {
    let _lock = lock_for_write(path)?;
    let saved = match load(path) {
        Ok(saved) => saved,
        // An unreadable file made every later save fail, so no setting could
        // change again (issue #98). Keep it for repair; start from defaults.
        Err(ConfigError::Parse { .. }) => {
            fs::rename(path, path.with_extension("json.corrupt")).map_err(|source| {
                ConfigError::Io {
                    path: path.to_owned(),
                    source,
                }
            })?;
            None
        }
        Err(error) => return Err(error),
    };
    let config = edit(saved)?.sanitized();
    write_config(path, &config)?;
    Ok(config)
}

/// Updates only preferences explicitly changed in Settings. The roster and
/// schema version belong to the dock and may have changed since Settings opened.
pub fn update_preferences(
    path: &Path,
    patch: serde_json::Map<String, serde_json::Value>,
) -> Result<Config, ConfigError> {
    update(path, |saved| merge_preferences(path, saved, patch, false))
}

fn merge_preferences(
    path: &Path,
    saved: Option<Config>,
    patch: serde_json::Map<String, serde_json::Value>,
    importing: bool,
) -> Result<Config, ConfigError> {
    let mut fields = serde_json::to_value(saved.unwrap_or_default())?;
    let mut recognized = false;
    if let Some(fields) = fields.as_object_mut() {
        for (key, value) in patch {
            if !matches!(
                key.as_str(),
                "version" | "pinned" | "groups" | "pinnedFolders" | "recent" | "taskbarPins"
            ) && let Some(old) = fields.get_mut(&key)
            {
                *old = value;
                recognized = true;
            }
        }
    }
    if importing && !recognized {
        return Err(ConfigError::EmptyImport);
    }
    serde_json::from_value(fields).map_err(|source| ConfigError::Parse {
        path: path.to_owned(),
        source,
    })
}

/// Validate under the same lock as normal saves. Never rotate a good
/// backup for a rejected patch or a no-op, even on a failed publication.
pub fn import_preferences(
    path: &Path,
    patch: serde_json::Map<String, serde_json::Value>,
) -> Result<Config, ConfigError> {
    let _lock = lock_for_write(path)?;
    let saved = load(path)?;
    let next = merge_preferences(path, saved.clone(), patch, true)?.sanitized();
    if saved.as_ref() == Some(&next) {
        return Ok(next);
    }
    let prepared = serde_json::to_vec_pretty(&next)?;
    if saved.is_none() {
        write_bytes(path, &prepared)?;
        return Ok(next);
    }
    let backup = path.with_extension("json.before-import");
    let previous = match fs::read(&backup) {
        Ok(bytes) => Some(bytes),
        Err(e) if e.kind() == io::ErrorKind::NotFound => None,
        Err(source) => {
            return Err(ConfigError::Io {
                path: backup,
                source,
            });
        }
    };
    let current = fs::read(path).map_err(|source| ConfigError::Io {
        path: path.into(),
        source,
    })?;
    write_bytes(&backup, &current)?;
    if let Err(error) = write_bytes(path, &prepared) {
        match previous {
            Some(bytes) => write_bytes(&backup, &bytes)?,
            None => fs::remove_file(&backup).map_err(|source| ConfigError::Io {
                path: backup,
                source,
            })?,
        }
        return Err(error);
    }
    Ok(next)
}

fn lock_for_write(path: &Path) -> Result<File, ConfigError> {
    let io_error = |source| ConfigError::Io {
        path: path.to_owned(),
        source,
    };
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder).map_err(io_error)?;
    }
    // Lock a separate file so the atomic rename cannot replace the lock.
    // Closing the handle releases it, including when a process exits.
    let lock = File::options()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(path.with_extension("json.lock"))
        .map_err(io_error)?;
    let start = Instant::now();
    loop {
        match lock.try_lock() {
            Ok(()) => return Ok(lock),
            Err(TryLockError::WouldBlock) if start.elapsed() < Duration::from_millis(80) => {
                thread::sleep(Duration::from_millis(4));
            }
            Err(TryLockError::WouldBlock) => {
                return Err(io_error(io::Error::new(
                    io::ErrorKind::WouldBlock,
                    "Settings and the Dock are both saving the configuration",
                )));
            }
            Err(TryLockError::Error(error)) => return Err(io_error(error)),
        }
    }
}

fn write_config(path: &Path, config: &Config) -> Result<(), ConfigError> {
    write_bytes(path, &serde_json::to_vec_pretty(config)?)
}

fn write_bytes(path: &Path, bytes: &[u8]) -> Result<(), ConfigError> {
    let io_error = |source| ConfigError::Io {
        path: path.to_owned(),
        source,
    };
    let temporary = path.with_extension("json.tmp");
    // Reach the disk before the rename publishes it: after a power cut, a
    // renamed file whose data was still cached can come back empty or zeroed.
    let mut file = File::create(&temporary).map_err(io_error)?;
    file.write_all(bytes)
        .and_then(|()| file.sync_all())
        .map_err(io_error)?;
    drop(file);
    let start = Instant::now();
    loop {
        match fs::rename(&temporary, path) {
            Ok(()) => return Ok(()),
            // Windows can report ACCESS_DENIED as well as SHARING/LOCK_VIOLATION
            // while a scanner/reader briefly omits FILE_SHARE_DELETE. Retry only
            // publication, under the writer lock; never remove the saved file.
            Err(error)
                if cfg!(windows)
                    && matches!(error.raw_os_error(), Some(5 | 32 | 33))
                    && start.elapsed() < Duration::from_millis(80) =>
            {
                thread::sleep(Duration::from_millis(4));
            }
            Err(error) => return Err(io_error(error)),
        }
    }
}

#[cfg(test)]
mod tests;
