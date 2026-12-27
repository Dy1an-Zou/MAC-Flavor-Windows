//! Core Audio endpoint and per-session operations run on the menu worker.
//! The existing AudioWatch remains the single master output/scroll owner.
use anyhow::{Result, ensure};
use muelle_shell::audio_devices::{self, Device, Flow};
use muelle_shell::icons::IconImage;
use std::{collections::HashMap, sync::Arc};
use windows::{
    Win32::{
        Foundation::CloseHandle,
        Media::Audio::{
            AudioSessionStateActive, AudioSessionStateExpired, Endpoints::IAudioEndpointVolume,
            IAudioSessionControl2, IAudioSessionManager2, IMMDevice, IMMDeviceEnumerator,
            ISimpleAudioVolume, ISpatialAudioClient, MMDeviceEnumerator, eConsole, eRender,
        },
        System::{
            Com::{CLSCTX_ALL, CoCreateInstance, CoTaskMemFree},
            Threading::{
                OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
                QueryFullProcessImageNameW,
            },
        },
    },
    core::{HSTRING, Interface, PWSTR},
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Change {
    Default(Flow, String),
    Input(String, u8),
    InputMute(String, bool),
    Session(Vec<String>, u8),
    SessionMute(Vec<String>, bool),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Level {
    pub percent: u8,
    pub muted: bool,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Session {
    pub ids: Vec<String>,
    pub active: bool,
    pub icon: Option<Arc<IconImage>>,
    pub name: String,
    pub level: Level,
}
#[derive(Default, Debug, Clone, PartialEq, Eq)]
pub(super) struct Audio {
    pub outputs: Vec<Device>,
    pub inputs: Vec<Device>,
    pub input: Option<Level>,
    pub sessions: Option<Vec<Session>>,
    pub spatial: bool,
    pub poll_input: bool,
}
fn percent(v: f32) -> u8 {
    (v.clamp(0., 1.) * 100.).round() as u8
}
fn scalar(p: u8) -> f32 {
    f32::from(p.min(100)) / 100.
}

fn process_path(pid: u32) -> Option<String> {
    if pid == 0 {
        return None;
    }
    // SAFETY: limited query access to the session owner. Close the handle
    // before processing the result. Never retain the program's full path.
    unsafe {
        if let Ok(h) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) {
            let mut buf = [0u16; 1024];
            let mut len = buf.len() as u32;
            let ok = QueryFullProcessImageNameW(
                h,
                PROCESS_NAME_WIN32,
                PWSTR(buf.as_mut_ptr()),
                &mut len,
            );
            let _ = CloseHandle(h);
            if ok.is_ok() {
                return Some(String::from_utf16_lossy(&buf[..len as usize]));
            }
        }
    }
    None
}

/// Group browser processes by executable, never by the friendly label.
/// A control keeps the exact session instance IDs from press through release.
/// The path is used only on this worker and never sent to the menu.
#[derive(PartialEq, Eq, Hash)]
enum Owner {
    File(String),
    Process(u32),
    System,
    Unknown(String),
}
impl Owner {
    fn identify(pid: u32, system: bool, id: &str) -> Self {
        if system {
            Self::System
        } else if pid == 0 {
            Self::Unknown(id.to_owned())
        } else {
            process_path(pid).map_or(Self::Process(pid), Self::File)
        }
    }

    fn presentation(&self) -> (String, Option<Arc<IconImage>>) {
        match self {
            Self::File(path) => (
                muelle_shell::names::display_name(path),
                muelle_shell::icons::load_icon(path, 48).ok().map(Arc::new),
            ),
            Self::System => (String::new(), None),
            Self::Process(pid) => (format!("PID {pid}"), None),
            Self::Unknown(_) => ("Audio".into(), None),
        }
    }
}

type Presentations = HashMap<String, (String, Option<Arc<IconImage>>)>;

fn add_session(
    rows: &mut HashMap<Owner, Session>,
    owner: Owner,
    id: String,
    level: Level,
    active: bool,
    cache: &mut Presentations,
) {
    let row = rows.entry(owner).or_insert_with_key(|owner| {
        let (name, icon) = match owner {
            Owner::File(path) => cache
                .entry(path.clone())
                .or_insert_with(|| owner.presentation())
                .clone(),
            _ => owner.presentation(),
        };
        Session {
            ids: vec![],
            name,
            icon,
            active,
            level: level.clone(),
        }
    });
    // Prefer the level of a playing stream to that of a paused one.
    if active && !row.active {
        row.active = true;
        row.level = level;
    }
    row.ids.push(id);
}

fn mixer_rows(groups: HashMap<Owner, Session>) -> Vec<Session> {
    let mut rows: Vec<_> = groups.into_values().collect();
    for row in &mut rows {
        row.ids.sort_unstable();
    }
    rows.sort_by(|a, b| {
        b.active
            .cmp(&a.active)
            .then(a.name.is_empty().cmp(&b.name.is_empty()))
            .then(a.name.cmp(&b.name))
            .then(a.ids.cmp(&b.ids))
    });
    rows
}

fn enumerator() -> Result<IMMDeviceEnumerator> {
    // SAFETY: worker initialized COM. All COM objects drop on this thread.
    Ok(unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)? })
}
fn input_device(e: &IMMDeviceEnumerator, id: &str) -> Result<IAudioEndpointVolume> {
    // SAFETY: HSTRING is live for GetDevice; no activation parameters.
    unsafe {
        Ok(e.GetDevice(&HSTRING::from(id))?
            .Activate(CLSCTX_ALL, None)?)
    }
}
fn selects_instance(ids: &[String], current: &str) -> bool {
    ids.iter().any(|id| id == current)
}

fn with_sessions(
    output: &IMMDevice,
    mut visit: impl FnMut(String, &IAudioSessionControl2, &ISimpleAudioVolume) -> Result<bool>,
) -> Result<()> {
    // SAFETY: Session identifiers are COM task memory, released on every
    // path. An application can exit between GetCount and GetSession.
    unsafe {
        let manager: IAudioSessionManager2 = output.Activate(CLSCTX_ALL, None)?;
        let sessions = manager.GetSessionEnumerator()?;
        for i in 0..sessions.GetCount()?.min(512) {
            let Ok(session) = sessions.GetSession(i) else {
                continue;
            };
            if session.GetState().ok() == Some(AudioSessionStateExpired) {
                continue;
            }
            let (Ok(details), Ok(vol)) = (
                session.cast::<IAudioSessionControl2>(),
                session.cast::<ISimpleAudioVolume>(),
            ) else {
                continue;
            };
            let Ok(key) = details.GetSessionInstanceIdentifier() else {
                continue;
            };
            let id = key.to_string();
            CoTaskMemFree(Some(key.0.cast()));
            if let Ok(id) = id
                && !id.is_empty()
                && visit(id, &details, &vol)?
            {
                break;
            }
        }
    }
    Ok(())
}
pub(super) struct InputWatch {
    pub presentations: Presentations,
    pub hwnd: isize,
    pub binding: Option<(String, muelle_shell::status::EndpointWatch)>,
}

impl InputWatch {
    fn bind(&mut self, id: &str, endpoint: &IAudioEndpointVolume) -> bool {
        if self
            .binding
            .as_ref()
            .is_some_and(|(current, _)| current == id)
        {
            return true;
        }
        self.binding =
            muelle_shell::status::EndpointWatch::register(endpoint, self.hwnd, super::MIC_CHANGED)
                .ok()
                .map(|watch| (id.to_owned(), watch));
        self.binding.is_some()
    }
}

impl Audio {
    pub fn read(mixer: bool, watch: &mut InputWatch) -> Result<Self> {
        let e = enumerator()?;
        let mut data = Self {
            outputs: audio_devices::try_devices(Flow::Output)?,
            inputs: audio_devices::try_devices(Flow::Input)?,
            ..Self::default()
        };
        // SAFETY: each interface is queried only while its owner is live.
        unsafe {
            if let Some(mic) = data.inputs.iter().find(|d| d.default)
                && let Ok(input) = input_device(&e, &mic.id)
            {
                // Listen first, then take the initial reading so there is no
                // gap between the snapshot and the first notification.
                data.poll_input = !watch.bind(&mic.id, &input);
                if let (Ok(value), Ok(muted)) =
                    (input.GetMasterVolumeLevelScalar(), input.GetMute())
                {
                    data.input = Some(Level {
                        percent: percent(value),
                        muted: muted.as_bool(),
                    });
                } else {
                    watch.binding = None;
                    data.poll_input = true;
                }
            } else {
                watch.binding = None;
                data.poll_input = data.inputs.iter().any(|device| device.default);
            }
            if let Ok(output) = e.GetDefaultAudioEndpoint(eRender, eConsole) {
                data.spatial = output
                    .Activate::<ISpatialAudioClient>(CLSCTX_ALL, None)
                    .and_then(|client| client.GetMaxDynamicObjectCount())
                    .is_ok_and(|n| n > 0);
                if mixer {
                    let mut groups = HashMap::new();
                    let result = with_sessions(&output, |id, details, volume| {
                        if let (Ok(value), Ok(muted), Ok(pid)) = (
                            volume.GetMasterVolume(),
                            volume.GetMute(),
                            details.GetProcessId(),
                        ) {
                            let owner = Owner::identify(
                                pid,
                                details.IsSystemSoundsSession() == windows::Win32::Foundation::S_OK,
                                &id,
                            );
                            let active = details.GetState().ok() == Some(AudioSessionStateActive);
                            add_session(
                                &mut groups,
                                owner,
                                id,
                                Level {
                                    percent: percent(value),
                                    muted: muted.as_bool(),
                                },
                                active,
                                &mut watch.presentations,
                            );
                        }
                        Ok(false)
                    });
                    // Reuse icons while dragging. The cache only lives on the audio worker.
                    watch
                        .presentations
                        .retain(|path, _| groups.contains_key(&Owner::File(path.clone())));
                    data.sessions = result.is_ok().then(|| mixer_rows(groups));
                } else {
                    watch.presentations.clear();
                }
            }
        }
        Ok(data)
    }

    pub fn apply(change: &Change) -> Result<()> {
        let e = enumerator()?;
        // SAFETY: Resolve stable ids again; a list position must never select
        // the wrong mic or application after a hot-plug. Context GUID optional.
        unsafe {
            match change {
                Change::Default(flow, id) => {
                    ensure!(
                        audio_devices::try_devices(*flow)?
                            .iter()
                            .any(|d| d.id == *id),
                        "device gone"
                    );
                    audio_devices::set_default(id)?;
                    ensure!(
                        audio_devices::try_devices(*flow)?
                            .iter()
                            .any(|d| d.default && d.id == *id),
                        "default did not change"
                    );
                }
                Change::Input(id, _) | Change::InputMute(id, _) => {
                    ensure!(
                        audio_devices::try_devices(Flow::Input)?
                            .iter()
                            .any(|d| d.default && d.id == *id),
                        "input changed"
                    );
                    let mic = input_device(&e, id)?;
                    if let Change::Input(_, v) = change {
                        mic.SetMasterVolumeLevelScalar(scalar(*v), std::ptr::null())?;
                    }
                    // Preserve the explicit action shown when the user clicked.
                    // An external mute during the transfer must not turn the mic on.
                    if let Change::InputMute(_, desired) = change
                        && mic.GetMute()?.as_bool() != *desired
                    {
                        mic.SetMute(*desired, std::ptr::null())?;
                    }
                }
                Change::Session(ids, _) | Change::SessionMute(ids, _) => {
                    let mut found = false;
                    let output = e.GetDefaultAudioEndpoint(eRender, eConsole)?;
                    with_sessions(&output, |key, _, vol| {
                        if !selects_instance(ids, &key) {
                            return Ok(false);
                        }
                        if let Change::Session(_, v) = change {
                            vol.SetMasterVolume(scalar(*v), std::ptr::null())?;
                            if *v > 0 && vol.GetMute()?.as_bool() {
                                vol.SetMute(false, std::ptr::null())?;
                            }
                        }
                        if let Change::SessionMute(_, v) = change {
                            vol.SetMute(*v, std::ptr::null())?;
                        }
                        found = true;
                        Ok(false)
                    })?;
                    ensure!(found, "session ended");
                }
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mixer_separates_names_and_new_instances_and_prioritizes_playback() {
        let mut groups = HashMap::new();
        let mut cache = Presentations::new();
        for path in ["a/player.exe", "b/player.exe"] {
            cache.insert(path.into(), ("Player".into(), None));
        }
        for (path, id, active, percent) in [
            ("a/player.exe", "secondary", false, 30),
            ("b/player.exe", "unrelated", false, 90),
            ("a/player.exe", "playing", true, 72),
        ] {
            add_session(
                &mut groups,
                Owner::File(path.into()),
                id.into(),
                Level {
                    percent,
                    muted: false,
                },
                active,
                &mut cache,
            );
        }
        let rows = mixer_rows(groups);
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].level.percent, 72);
        assert_eq!(rows[0].ids, ["playing", "secondary"]);
        assert!(selects_instance(&rows[0].ids, "secondary"));
        assert!(!selects_instance(&rows[0].ids, "unrelated"));
        assert!(!selects_instance(&rows[0].ids, "playing-new"));
        assert!(!selects_instance(&[], "playing"));
    }
}
