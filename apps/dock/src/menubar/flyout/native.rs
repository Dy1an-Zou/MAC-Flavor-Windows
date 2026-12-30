//! Only a visible menu owns these subscriptions. One serial lane per data
//! source. Hot-plug bursts collapse to a trailing read, slider writes to the
//! most recent target. Results contain plain values, never cross-thread COM.
use super::{audio, bluetooth, calendar, devices, display, inbox, network, wifi};
use muelle_shell::{
    accessories::{Snapshot as Accessories, State},
    keyboard,
};
use std::{
    collections::{HashMap, VecDeque},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    time::{Duration, Instant},
};
use windows::{
    Devices::Radios::{Radio, RadioAccessStatus, RadioKind, RadioState},
    Win32::{
        Foundation::{E_ACCESSDENIED, HWND, LPARAM, WPARAM},
        System::WinRT::{RO_INIT_MULTITHREADED, RoInitialize, RoUninitialize},
        UI::WindowsAndMessaging::PostMessageW,
    },
    core::RuntimeType,
};
use windows_future::{AsyncOperationCompletedHandler, IAsyncOperation};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Fault {
    Unavailable,
    Temporary,
    Permission,
    Changed,
    Timeout,
    Failed,
}
impl From<windows::core::Error> for Fault {
    fn from(err: windows::core::Error) -> Self {
        if err.code() == E_ACCESSDENIED {
            Self::Permission
        } else {
            Self::Temporary
        }
    }
}
pub(super) fn wide(s: &[u16]) -> String {
    String::from_utf16_lossy(&s[..s.iter().position(|v| *v == 0).unwrap_or(s.len())])
}

/// WinRT calls can involve radios that disappear. Wait only on the owning
/// worker and cancel pending reads after close or a bounded deadline.
pub(super) fn wait<T: RuntimeType + 'static>(
    op: windows::core::Result<IAsyncOperation<T>>,
    alive: &AtomicBool,
    seconds: u64,
) -> Result<T, Fault> {
    let op = op?;
    let (tx, rx) = mpsc::channel();
    op.SetCompleted(&AsyncOperationCompletedHandler::new(move |_, _| {
        let _ = tx.send(());
        Ok(())
    }))?;
    let deadline = Instant::now() + Duration::from_secs(seconds);
    while Instant::now() < deadline && alive.load(Ordering::Acquire) {
        match rx.recv_timeout(Duration::from_millis(150)) {
            Ok(()) => return Ok(op.GetResults()?),
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
            Err(mpsc::RecvTimeoutError::Timeout) => {}
        }
    }
    let _ = op.Cancel();
    Err(Fault::Timeout)
}

#[derive(Default, Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum RadioStatus {
    #[default]
    Unknown,
    Missing,
    On,
    Off,
    Blocked,
}
impl RadioStatus {
    pub fn enabled(self) -> Option<bool> {
        match self {
            Self::On => Some(true),
            Self::Off => Some(false),
            _ => None,
        }
    }
}
pub(super) fn read_radio(kind: RadioKind) -> RadioStatus {
    let Ok(radios) = wait(Radio::GetRadiosAsync(), &AtomicBool::new(true), 4) else {
        return RadioStatus::Unknown;
    };
    let mut status = RadioStatus::Missing;
    for r in radios {
        if r.Kind().ok() != Some(kind) {
            continue;
        }
        match r.State() {
            Ok(RadioState::On) => return RadioStatus::On,
            Ok(RadioState::Off) => status = RadioStatus::Off,
            Ok(RadioState::Disabled) if status != RadioStatus::Off => status = RadioStatus::Blocked,
            _ if status == RadioStatus::Missing => status = RadioStatus::Unknown,
            _ => {}
        }
    }
    status
}
type Access = windows::core::Result<IAsyncOperation<RadioAccessStatus>>;
fn radio(
    kind: RadioKind,
    on: bool,
    access: Option<Access>,
    alive: &AtomicBool,
) -> Result<(), Fault> {
    if wait(access.ok_or(Fault::Permission)?, alive, 60)? != RadioAccessStatus::Allowed {
        return Err(Fault::Permission);
    }
    let state = if on { RadioState::On } else { RadioState::Off };
    let mut any = false;
    for r in wait(Radio::GetRadiosAsync(), alive, 5)? {
        if r.Kind()? != kind || r.State()? == RadioState::Disabled {
            continue;
        }
        any = true;
        if r.State()? != state
            && wait(r.SetStateAsync(state), alive, 8)? != RadioAccessStatus::Allowed
        {
            return Err(Fault::Permission);
        }
    }
    if !any {
        return Err(Fault::Unavailable);
    }
    Ok(())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) enum Source {
    Search,
    Wifi,
    Network,
    Bluetooth,
    Nearby,
    Audio,
    Display,
    Privacy,
    Power,
    Input,
    Calendar,
    Inbox,
    Focus,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Change {
    Inbox(inbox::Action),
    Focus(super::focus::DurationChoice),
    Power(devices::Energy),
    Input(isize, Option<keyboard::ImeMode>),
    Wifi(wifi::Change),
    Vpn(network::Vpn),
    Bluetooth(bluetooth::Change),
    Radio(RadioKind, bool),
    Audio(audio::Change),
    Display(display::Change),
}
impl Change {
    pub fn source(&self) -> Source {
        match self {
            Self::Wifi(_) | Self::Radio(RadioKind::WiFi, _) => Source::Wifi,
            Self::Vpn(_) => Source::Network,
            Self::Bluetooth(_) | Self::Radio(_, _) => Source::Bluetooth,
            Self::Audio(_) => Source::Audio,
            Self::Display(_) => Source::Display,
            Self::Inbox(_) => Source::Inbox,
            Self::Focus(_) => Source::Focus,
            Self::Power(_) => Source::Power,
            Self::Input(..) => Source::Input,
        }
    }
    fn apply(
        &self,
        access: Option<Access>,
        alive: &AtomicBool,
        input: Option<keyboard::Context>,
        consent: Option<inbox::Request>,
    ) -> Result<(), Fault> {
        match self {
            Self::Wifi(op) => wifi::change(op, alive),
            Self::Power(op) => op.apply(),
            Self::Focus(choice) => choice.apply(),
            Self::Inbox(op) => inbox::apply(op, consent, alive),
            Self::Input(layout, mode) => input
                .ok_or(Fault::Changed)?
                .choose(*layout, *mode)
                .map_err(|_| Fault::Failed),
            Self::Display(op) => display::change(op),
            Self::Bluetooth(op) => bluetooth::change(op, alive),
            Self::Vpn(vpn) => network::toggle_vpn(vpn),
            Self::Radio(kind, on) => radio(*kind, *on, access, alive),
            Self::Audio(op) => audio::Audio::apply(op).map_err(|_| Fault::Failed),
        }
    }
    fn continuous(&self) -> bool {
        matches!(
            self,
            Self::Audio(audio::Change::Input(..) | audio::Change::Session(..))
                | Self::Display(display::Change::Brightness(..))
        )
    }
    fn replaces(&self, old: &Change) -> bool {
        use audio::Change::*;
        match (self, old) {
            // Commands are ordered. A -> B -> A must not collapse to B -> A.
            (Self::Input(..), Self::Input(..)) => false,
            (Self::Audio(Input(a, _)), Self::Audio(Input(b, _))) => a == b,
            (Self::Audio(Session(a, _)), Self::Audio(Session(b, _))) => a == b,
            (Self::Radio(a, _), Self::Radio(b, _)) => a == b,
            (
                Self::Display(display::Change::Brightness(a, _)),
                Self::Display(display::Change::Brightness(b, _)),
            ) => a == b,
            _ => self == old,
        }
    }
}

#[derive(Default)]
pub(super) struct Data {
    pub search: Option<muelle_search::QuickIndex>,
    pub wifi: Option<wifi::Wifi>,
    pub network: Option<network::Network>,
    pub bluetooth: Option<bluetooth::Bluetooth>,
    pub nearby: Option<bluetooth::Bluetooth>,
    pub audio: Option<audio::Audio>,
    pub displays: Option<Vec<display::Display>>,
    pub inbox: Option<inbox::Inbox>,
    pub focus: Option<Option<bool>>,
    pub calendar: Option<calendar::Facts>,
    pub power: Option<devices::Power>,
    pub privacy: Option<devices::Privacy>,
    pub inputs: Option<Vec<devices::Choice>>,
    pub errors: HashMap<Source, Fault>,
}
#[derive(Debug, PartialEq)]
enum Snapshot {
    Search(muelle_search::QuickIndex),
    Inbox(inbox::Inbox),
    Focus(Option<bool>),
    Calendar(calendar::Facts),
    Power(devices::Power),
    Privacy(devices::Privacy),
    Input(Vec<devices::Choice>),
    Wifi(wifi::Wifi),
    Network(network::Network),
    Bluetooth(bluetooth::Bluetooth),
    Audio(audio::Audio),
    Display(Vec<display::Display>),
}
impl Snapshot {
    fn read(
        source: Source,
        detail: bool,
        alive: &AtomicBool,
        input: Option<keyboard::Context>,
        dates: calendar::Options,
        accessories: Option<&Accessories>,
        mic: &mut audio::InputWatch,
    ) -> Result<Self, Fault> {
        Ok(match source {
            Source::Search => Self::Search(muelle_search::QuickIndex::read()),
            Source::Calendar => Self::Calendar(dates.read()),
            Source::Inbox => Self::Inbox(inbox::read(alive)?),
            Source::Focus => Self::Focus(inbox::focus()),
            Source::Power => Self::Power(devices::Power::read()?),
            Source::Privacy => Self::Privacy(devices::Privacy::read()),
            Source::Input => Self::Input(devices::layouts(input)),
            Source::Wifi => Self::Wifi(wifi::read(detail)),
            Source::Display => Self::Display(display::read()?),
            Source::Network => Self::Network(network::read()),
            Source::Bluetooth if !detail => Self::Bluetooth(bluetooth::Bluetooth {
                radio: read_radio(RadioKind::Bluetooth),
                ..Default::default()
            }),
            Source::Bluetooth | Source::Nearby => {
                let cache = accessories
                    .filter(|a| a.state == State::Ready)
                    .and_then(|a| a.paired.as_deref());
                Self::Bluetooth(bluetooth::read(source == Source::Nearby, alive, cache))
            }
            Source::Audio => {
                Self::Audio(audio::Audio::read(detail, mic).map_err(|_| Fault::Temporary)?)
            }
        })
    }
}

fn verified_input(rows: &[devices::Choice], layout: isize, mode: Option<keyboard::ImeMode>) -> bool {
    rows.iter().any(|choice| {
        choice.active && choice.handle == layout && choice.mode == mode
    })
}

struct Job {
    input_change: Option<keyboard::InputChange>,
    accessories: Option<Arc<Accessories>>,
    consent: Option<inbox::Request>,
    dates: calendar::Options,
    input: Option<keyboard::Context>,
    detail: bool,
    change: Option<Change>,
    access: Option<Access>,
}
struct Reply {
    source: Source,
    result: Result<Snapshot, Fault>,
    change: Option<Change>,
    error: Option<Fault>,
}
struct Apartment;
impl Drop for Apartment {
    fn drop(&mut self) {
        unsafe {
            RoUninitialize();
        }
    }
}

struct Lane {
    sender: mpsc::Sender<Job>,
    inflight: bool,
    queued: VecDeque<Job>,
    busy: bool,
}
impl Lane {
    fn start(
        source: Source,
        hwnd: isize,
        alive: Arc<AtomicBool>,
        replies: mpsc::Sender<Reply>,
    ) -> Result<Self, Fault> {
        let (sender, rx) = mpsc::channel::<Job>();
        std::thread::Builder::new()
            .name(format!("status-{source:?}"))
            .spawn(move || {
                // SAFETY: balance initialization on the same new MTA thread.
                let apartment = unsafe { RoInitialize(RO_INIT_MULTITHREADED) }
                    .ok()
                    .map(|()| Apartment);
                let mut mic = audio::InputWatch {
                    presentations: Default::default(),
                    hwnd,
                    binding: None,
                };
                while let Ok(job) = rx.recv() {
                    if !alive.load(Ordering::Acquire)
                        && !job.change.as_ref().is_some_and(Change::continuous)
                    {
                        continue;
                    }
                    let mut error = if apartment.is_some() {
                        job.change.as_ref().and_then(|op| {
                            op.apply(job.access, &alive, job.input, job.consent).err()
                        })
                    } else {
                        Some(Fault::Temporary)
                    };
                    if !alive.load(Ordering::Acquire) {
                        continue;
                    }
                    // The pre-click context still has the previous HKL.
                    let input = if source == Source::Input {
                        job.input.and_then(keyboard::Context::recapture)
                    } else {
                        job.input
                    };
                    let result = if apartment.is_some() {
                        Snapshot::read(
                            source,
                            job.detail,
                            &alive,
                            input,
                            job.dates,
                            job.accessories.as_deref(),
                            &mut mic,
                        )
                    } else {
                        Err(Fault::Temporary)
                    };
                    if let (Some(Change::Input(layout, mode)), Ok(Snapshot::Input(rows))) =
                        (&job.change, &result)
                        && error.is_none()
                        && !verified_input(rows, *layout, *mode)
                    {
                        error = Some(Fault::Changed);
                    }
                    // Release the read barrier before the UI is woken. An abandoned
                    // job releases it by Drop, including on popup teardown.
                    drop(job.input_change);
                    if replies
                        .send(Reply {
                            source,
                            result,
                            change: job.change,
                            error,
                        })
                        .is_err()
                    {
                        continue;
                    }
                    if alive.load(Ordering::Acquire) {
                        // SAFETY: scalar wake-up only. No pointers or sensitive
                        // payload in the window message. A new popup owns a new rx.
                        unsafe {
                            let _ = PostMessageW(
                                Some(HWND(hwnd as *mut _)),
                                super::CHANGED,
                                WPARAM(0),
                                LPARAM(0),
                            );
                        }
                    }
                }
            })
            .map_err(|_| Fault::Temporary)?;
        Ok(Self {
            sender,
            inflight: false,
            queued: VecDeque::new(),
            busy: false,
        })
    }
    fn push(&mut self, job: Job) -> Result<(), Fault> {
        // A subsequent command implies a full readback, so a queued read
        // never needs to delay a user action.
        if let Some(change) = job.change.as_ref() {
            self.queued
                .retain(|j| j.change.as_ref().is_some_and(|prev| !change.replaces(prev)));
        } else {
            self.queued.retain(|j| j.change.is_some());
        }
        if self.queued.len() >= 12 {
            return Err(Fault::Temporary);
        }
        self.queued.push_back(job);
        self.kick()
    }
    fn kick(&mut self) -> Result<(), Fault> {
        if !self.inflight
            && let Some(next) = self.queued.pop_front()
        {
            self.busy = next.change.is_some();
            self.sender.send(next).map_err(|_| Fault::Temporary)?;
            self.inflight = true;
        }
        Ok(())
    }
}

pub(super) struct Bus {
    hwnd: isize,
    alive: Arc<AtomicBool>,
    tx: mpsc::Sender<Reply>,
    rx: mpsc::Receiver<Reply>,
    lanes: HashMap<Source, Lane>,
    pub data: Data,
    pub dates: calendar::Options,
    pub input: Option<keyboard::Context>,
    pub accessories: Option<Arc<Accessories>>,
}
impl Drop for Bus {
    fn drop(&mut self) {
        self.alive.store(false, Ordering::Release);
        // A release followed immediately by an outside click must not
        // discard the last value. Never run a delayed, discrete action.
        for lane in self.lanes.values_mut() {
            for job in lane
                .queued
                .drain(..)
                .filter(|j| j.change.as_ref().is_some_and(Change::continuous))
            {
                let _ = lane.sender.send(job);
            }
        }
    }
}
impl Bus {
    pub fn new(hwnd: isize) -> Self {
        let (tx, rx) = mpsc::channel();
        Self {
            hwnd,
            input: None,
            accessories: None,
            dates: calendar::Options::default(),
            alive: Arc::new(AtomicBool::new(true)),
            tx,
            rx,
            lanes: HashMap::new(),
            data: Data::default(),
        }
    }
    pub fn busy(&self, source: Source) -> bool {
        self.lanes
            .get(&source)
            .is_some_and(|l| l.busy || l.queued.iter().any(|j| j.change.is_some()))
    }
    pub fn loading(&self, source: Source) -> bool {
        self.lanes.get(&source).is_some_and(|l| l.inflight)
    }
    pub fn read(&mut self, source: Source, detail: bool) {
        let _ = self.enqueue(source, detail, None);
    }
    pub fn apply(&mut self, change: Change, detail: bool) -> Result<(), Fault> {
        self.enqueue(change.source(), detail, Some(change))
    }
    fn enqueue(
        &mut self,
        source: Source,
        detail: bool,
        change: Option<Change>,
    ) -> Result<(), Fault> {
        if self.hwnd == 0 {
            return Err(Fault::Unavailable);
        }
        let lane = match self.lanes.entry(source) {
            std::collections::hash_map::Entry::Occupied(e) => e.into_mut(),
            std::collections::hash_map::Entry::Vacant(e) => {
                match Lane::start(source, self.hwnd, self.alive.clone(), self.tx.clone()) {
                    Ok(lane) => e.insert(lane),
                    Err(error) => {
                        self.data.errors.insert(source, error);
                        return Err(error);
                    }
                }
            }
        };
        // Consent APIs must be initiated on an interactive thread. Only a
        // deliberate press on a radio control reaches this branch.
        let access = matches!(change, Some(Change::Radio(..))).then(Radio::RequestAccessAsync);
        let consent =
            matches!(change, Some(Change::Inbox(inbox::Action::Authorize))).then(inbox::request);
        lane.push(Job {
            input_change: matches!(change, Some(Change::Input(..)))
                .then(keyboard::InputChange::begin),
            detail,
            change,
            access,
            input: self.input,
            accessories: if source == Source::Bluetooth && detail {
                self.accessories.clone()
            } else {
                None
            },
            dates: self.dates,
            consent,
        })
        .inspect_err(|err| {
            self.data.errors.insert(source, *err);
        })
    }
    pub fn drain(&mut self) -> Vec<(Source, Option<Change>, Option<Fault>)> {
        let mut updates = Vec::new();
        while let Ok(reply) = self.rx.try_recv() {
            let source = reply.source;
            let Some(lane) = self.lanes.get_mut(&source) else {
                continue;
            };
            lane.inflight = false;
            lane.busy = false;
            let queue_error = lane.kick().err();
            let error = reply
                .error
                .or_else(|| reply.result.as_ref().err().copied())
                .or(queue_error);
            let mut changed = match error {
                Some(e) => self.data.errors.insert(source, e) != Some(e),
                None => self.data.errors.remove(&source).is_some(),
            };
            changed |= match reply.result {
                Ok(Snapshot::Search(v)) => replace(&mut self.data.search, v),
                Ok(Snapshot::Calendar(v)) => replace(&mut self.data.calendar, v),
                Ok(Snapshot::Focus(v)) => replace(&mut self.data.focus, v),
                Ok(Snapshot::Inbox(v)) => replace(&mut self.data.inbox, v),
                Err(_) if source == Source::Inbox => self.data.inbox.take().is_some(),
                Ok(Snapshot::Power(v)) => replace(&mut self.data.power, v),
                Ok(Snapshot::Privacy(v)) => replace(&mut self.data.privacy, v),
                Ok(Snapshot::Input(v)) => replace(&mut self.data.inputs, v),
                Ok(Snapshot::Network(v)) => replace(&mut self.data.network, v),
                Ok(Snapshot::Wifi(v)) => replace(&mut self.data.wifi, v),
                Ok(Snapshot::Bluetooth(v)) if source == Source::Nearby => {
                    replace(&mut self.data.nearby, v)
                }
                Ok(Snapshot::Bluetooth(v)) => replace(&mut self.data.bluetooth, v),
                Ok(Snapshot::Audio(v)) => replace(&mut self.data.audio, v),
                Ok(Snapshot::Display(v)) => replace(&mut self.data.displays, v),
                Err(_) => false,
            };
            if changed || reply.change.is_some() || source == Source::Nearby {
                updates.push((source, reply.change, error));
            }
        }
        updates
    }
}
fn replace<T: PartialEq>(slot: &mut Option<T>, value: T) -> bool {
    if slot.as_ref() == Some(&value) {
        return false;
    }
    *slot = Some(value);
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    fn job(change: Option<Change>) -> Job {
        Job {
            input_change: None,
            input: None,
            accessories: None,
            access: None,
            consent: None,
            dates: Default::default(),
            change,
            detail: true,
        }
    }
    #[test]
    fn mfw4_success_requires_actual_selected_layout_and_mode() {
        use keyboard::ImeMode::{Direct, Native};
        let mut rows = [devices::Choice {
            handle: 1, name: String::new(), mode: Some(Native), active: true,
        }];
        assert!(verified_input(&rows, 1, Some(Native)));
        assert!(!verified_input(&rows, 2, Some(Native)));
        assert!(!verified_input(&rows, 1, Some(Direct)));
        rows[0].active = false;
        assert!(!verified_input(&rows, 1, Some(Native)));
    }

    #[test]
    fn mfw4_repeated_input_commands_stay_fifo_across_coalesced_reads() -> Result<(), Fault> {
        let (sender, rx) = mpsc::channel();
        let mut lane = Lane { sender, inflight: true, queued: VecDeque::new(), busy: false };
        for layout in [1, 2, 1] {
            lane.push(job(None))?;
            lane.push(job(Some(Change::Input(layout, None))))?;
        }
        for layout in [1, 2, 1] {
            lane.inflight = false;
            lane.kick()?;
            assert_eq!(rx.try_recv().map(|j| j.change), Ok(Some(Change::Input(layout, None))));
            assert!(lane.busy);
        }
        assert!(lane.queued.is_empty());
        Ok(())
    }

    #[test]
    fn rapid_drag_keeps_final_release_but_close_cancels_reads_and_delayed_toggles() {
        let (sender, rx) = mpsc::channel();
        let mut lane = Lane {
            sender,
            inflight: true,
            queued: VecDeque::new(),
            busy: true,
        };
        let slide = |percent| Change::Audio(audio::Change::Input("mic".into(), percent));
        for n in 0..=100 {
            assert!(lane.push(job(Some(slide(n)))).is_ok());
        }
        assert!(
            lane.push(job(Some(Change::Power(devices::Energy::Saver(true)))))
                .is_ok()
        );
        assert!(lane.push(job(None)).is_ok());
        assert_eq!(lane.queued.len(), 3);
        let mut bus = Bus::new(0);
        bus.lanes.insert(Source::Audio, lane);
        drop(bus);
        assert_eq!(rx.try_recv().map(|job| job.change), Ok(Some(slide(100))));
        assert!(rx.try_recv().is_err());
    }
}
