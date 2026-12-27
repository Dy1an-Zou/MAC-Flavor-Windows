//! Only user-selected decor and view preferences live here. No Codex data,
//! scene clock, pending trip or edit draft ever goes to disk.
use super::Decor;
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::{self, Read, Write},
    path::Path,
    sync::Mutex,
};
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(in crate::menubar::hive) struct Preferences {
    pub decor: Decor,
    pub day: bool,
    pub bees: bool,
}
#[derive(Default)]
struct State {
    prefs: Preferences,
    changed: bool,
    error: bool,
}
#[derive(Default)]
pub(in crate::menubar::hive) struct Rooms(Mutex<State>);
impl Rooms {
    pub fn current(&self) -> (Preferences, bool) {
        let r = self.0.lock().unwrap_or_else(|e| e.into_inner());
        (r.prefs, r.error)
    }
    pub fn change(&self, prefs: Preferences) {
        let mut r = self.0.lock().unwrap_or_else(|e| e.into_inner());
        r.prefs = prefs;
        r.changed = true;
    }
    pub fn load(&self, path: &Path) {
        let loaded = read(path);
        let mut r = self.0.lock().unwrap_or_else(|e| e.into_inner());
        if !r.changed {
            match loaded {
                Ok(p) => r.prefs = p,
                Err(err) => r.error = err.kind() != io::ErrorKind::NotFound,
            }
        }
    }
    pub fn save(&self, path: &Path) {
        let prefs = self.current().0;
        let failed = write(path, prefs).is_err();
        let mut r = self.0.lock().unwrap_or_else(|e| e.into_inner());
        if r.prefs == prefs {
            r.error = failed;
        }
    }
}
fn read(path: &Path) -> io::Result<Preferences> {
    let mut bytes = Vec::new();
    fs::File::open(path)?.take(4097).read_to_end(&mut bytes)?;
    if bytes.len() > 4096 {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let prefs: Preferences = serde_json::from_slice(&bytes)?;
    if !prefs.decor.validate() {
        return Err(io::ErrorKind::InvalidData.into());
    }
    Ok(prefs)
}
fn write(path: &Path, prefs: Preferences) -> io::Result<()> {
    if !path.is_absolute() || !prefs.decor.validate() {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let tmp = path.with_extension(format!("{}.tmp", std::process::id()));
    let mut file = fs::File::create_new(&tmp)?;
    let result = (|| {
        file.write_all(&serde_json::to_vec(&prefs)?)?;
        file.sync_all()?;
        drop(file);
        fs::rename(&tmp, path)
    })();
    if result.is_err() {
        let _ = fs::remove_file(tmp);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn decor_file_round_trips_without_leaking_drafts_or_task_text() -> io::Result<()> {
        let dir = std::env::temp_dir().join(format!("mf-room-{}", std::process::id()));
        fs::create_dir(&dir)?;
        let path = dir.join("hive-life.json");
        let control = dir.join("config.json");
        fs::write(&control, b"leave-me-alone")?;
        let rooms = Rooms::default();
        rooms.load(&path);
        assert!(!rooms.current().1);
        let mut p = Preferences::default();
        p.decor.floor[2] = Some((250, 166));
        p.decor.look[5] = 2;
        p.day = true;
        rooms.change(p);
        rooms.save(&path);
        assert_eq!(read(&path)?, p);
        p.bees = true;
        rooms.change(p);
        rooms.save(&path);
        let again = Rooms::default();
        again.load(&path);
        assert_eq!(again.current(), (p, false));
        assert_eq!(fs::read(&control)?, b"leave-me-alone");
        let previous = fs::read(&path)?;
        p.decor.look[1] = 3;
        assert!(write(&path, p).is_err());
        assert_eq!(fs::read(&path)?, previous);
        for c in [None, Some((9, 171)), Some((167, 183))] {
            p.decor.look[1] = 0;
            p.decor.floor[0] = c;
            fs::write(&path, serde_json::to_vec(&p)?)?;
            assert!(read(&path).is_err());
        }
        fs::write(&path, b"{")?;
        let invalid = Rooms::default();
        invalid.load(&path);
        assert_eq!(invalid.current(), (Preferences::default(), true));
        fs::remove_file(path)?;
        fs::remove_file(control)?;
        fs::remove_dir(dir)
    }
}
