//! One reader per primary. The UI owns the latest target, cached value and
//! request serial. Workers never resample foreground focus or own an HWND.
use muelle_shell::{
    keyboard,
    system::{self, InputReading},
};
use std::{
    sync::{
        Arc,
        mpsc::{self, Receiver, SyncSender, TryRecvError},
    },
    time::{Duration, Instant},
};
use windows::System::{DispatcherQueue, DispatcherQueueHandler};

pub(super) const UNKNOWN: &str = "…";
const MAX_AGE: Duration = Duration::from_millis(500);
const GRACE: Duration = Duration::from_secs(1);

#[derive(Copy, Clone, Eq, PartialEq)]
struct Ticket<K> {
    key: K,
    serial: u64,
    started: Instant,
}

struct Reply<K> {
    ticket: Ticket<K>,
    value: InputReading,
    elapsed: Duration,
}

struct Reader<K> {
    submit: SyncSender<Ticket<K>>,
    done: Receiver<Reply<K>>,
}

impl<K: Copy + Send + 'static> Reader<K> {
    fn start(
        owner: &Arc<()>,
        read: impl Fn(K) -> InputReading + Send + 'static,
        wake: impl Fn() + Send + 'static,
    ) -> std::io::Result<Self> {
        let (submit, work) = mpsc::sync_channel::<Ticket<K>>(1);
        let (results, done) = mpsc::sync_channel(1);
        let alive = Arc::downgrade(owner);
        std::thread::Builder::new()
            .name("bar-input".into())
            .spawn(move || {
                while let Ok(ticket) = work.recv() {
                    if alive.upgrade().is_none() {
                        break;
                    }
                    let started = Instant::now();
                    let value = read(ticket.key);
                    let reply = Reply {
                        ticket,
                        value,
                        elapsed: started.elapsed(),
                    };
                    if alive.upgrade().is_none() || results.try_send(reply).is_err() {
                        break;
                    }
                    wake();
                }
            })?;
        Ok(Self { submit, done })
    }
}

struct Latest<K> {
    target: Option<K>,
    serial: u64,
    running: Option<Ticket<K>>,
    // When busy the only pending work is to read target once, however many
    // timer ticks, focus notifications and refreshes arrive.
    pending: bool,
    verified: Option<(Instant, Option<String>)>,
    ready: bool,
}

impl<K> Default for Latest<K> {
    fn default() -> Self {
        Self {
            target: None,
            serial: 0,
            running: None,
            pending: false,
            verified: None,
            ready: false,
        }
    }
}

impl<K: Copy + Eq> Latest<K> {
    fn observe(&mut self, target: Option<K>, poll: bool) {
        if target != self.target {
            self.serial = self.serial.wrapping_add(1);
            self.target = target;
            self.verified = None;
            self.ready = false;
            self.pending = target.is_some();
        } else if poll && target.is_some() {
            self.pending = true;
        }
    }

    fn take(&mut self, now: Instant) -> Option<Ticket<K>> {
        if !self.pending || self.running.is_some() {
            return None;
        }
        let key = self.target?;
        self.serial = self.serial.wrapping_add(1);
        let ticket = Ticket {
            key,
            serial: self.serial,
            started: now,
        };
        self.running = Some(ticket);
        self.pending = false;
        Some(ticket)
    }

    fn finish(&mut self, reply: Reply<K>, now: Instant) -> bool {
        let ticket = reply.ticket;
        if self.running != Some(ticket) {
            return false;
        }
        self.running = None;
        if self.target != Some(ticket.key) || self.serial != ticket.serial {
            return false;
        }
        if now.saturating_duration_since(ticket.started) > MAX_AGE {
            self.pending = true;
            self.ready = false;
            return false;
        }
        match reply.value {
            InputReading::Ready(label) => {
                self.verified = Some((now, label));
                self.ready = true;
            }
            InputReading::Unavailable => self.ready = false,
        }
        self.ready
    }

    fn label(&self, now: Instant) -> Option<String> {
        match &self.verified {
            Some((when, label)) if self.ready || now.saturating_duration_since(*when) < GRACE => {
                label.clone()
            }
            _ => Some(UNKNOWN.into()),
        }
    }
}

type Target = (keyboard::Context, u64);

pub(super) struct Feed {
    owner: Arc<()>,
    reader: Option<Reader<Target>>,
    latest: Latest<Target>,
    pub(super) sync: bool,
    pub(super) settled: bool,
    pub(super) read_time: Option<Duration>,
}

impl Default for Feed {
    fn default() -> Self {
        Self {
            owner: Arc::new(()),
            reader: None,
            latest: Latest::default(),
            sync: std::env::var_os("MFW_MENU_SYNC_INPUT").is_some_and(|v| v == "1"),
            settled: false,
            read_time: None,
        }
    }
}

impl Feed {
    pub(super) fn notify(&self) {
        if let Ok(queue) = DispatcherQueue::GetForCurrentThread() {
            wake(&queue, Arc::downgrade(&self.owner));
        }
    }

    fn reader(&self) -> Option<Reader<Target>> {
        let queue = DispatcherQueue::GetForCurrentThread().ok()?;
        let weak = Arc::downgrade(&self.owner);
        Reader::start(
            &self.owner,
            |(context, revision): Target| {
                if keyboard::input_revision() != Some(revision) {
                    return InputReading::Unavailable;
                }
                system::read_input_language(context)
            },
            move || wake(&queue, weak.clone()),
        )
        .ok()
    }

    /// poll=false drains a completion without turning the callback into a
    /// permanent self-triggering timer. Always re-identify before accepting.
    pub(super) fn sample(&mut self, poll: bool) -> Option<String> {
        if self.sync {
            let started = Instant::now();
            let (label, confirmed) = system::sync_input_language();
            self.read_time = Some(started.elapsed());
            self.settled = confirmed;
            return label;
        }
        let target = keyboard::Context::current().zip(keyboard::input_revision());
        let absent = target.is_some_and(|(c, _)| !system::has_input_indicator(c));
        self.latest.observe(target.filter(|_| !absent), poll);
        let now = Instant::now();
        if let Some(reader) = &self.reader {
            match reader.done.try_recv() {
                Ok(reply) => {
                    self.read_time = Some(reply.elapsed);
                    self.latest.finish(reply, now);
                }
                Err(TryRecvError::Disconnected) => {
                    self.reader = None;
                    self.latest.running = None;
                    self.latest.ready = false;
                }
                Err(TryRecvError::Empty) => {}
            }
        }
        if absent {
            self.settled = true;
            return None;
        }
        if let Some(ticket) = self.latest.take(now) {
            if self.reader.is_none() {
                self.reader = self.reader();
            }
            if !self
                .reader
                .as_ref()
                .is_some_and(|r| r.submit.try_send(ticket).is_ok())
            {
                self.latest.running = None;
                self.latest.ready = false;
            }
        }
        self.settled = self.latest.ready;
        self.latest.label(now)
    }

    pub(super) fn stop(&mut self) {
        self.owner = Arc::new(());
        self.reader = None;
        self.latest = Latest::default();
    }
}

fn wake(queue: &DispatcherQueue, owner: std::sync::Weak<()>) {
    let _ = queue.TryEnqueue(&DispatcherQueueHandler::new(move || {
        if owner.upgrade().is_some() {
            crate::app::menu_bar_input_tick(false);
        }
        Ok(())
    }));
}

#[cfg(test)]
pub(super) mod slow;
#[cfg(test)]
mod tests;
