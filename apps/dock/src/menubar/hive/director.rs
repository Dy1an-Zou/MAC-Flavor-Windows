//! Only real transitions start a trip. Opening a task, reconnecting, or
//! reattaching the visual on a clock refresh must not replay old deliveries.
use super::model::{Action, Snapshot, State};

pub(super) const TRIP: i64 = 3800;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Scene {
    Cruise,
    Report { delivery: bool },
    Nap,
    Signal(State),
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Frame {
    pub queen: bool,
    pub right: bool,
    pub generation: u64,
    pub scene: Scene,
    pub mail: bool,
    pub animate: bool,
    pub serial: i64,
}
#[derive(Default)]
pub(super) struct Director {
    id: String,
    generation: u64,
    last_event: i64,
    previous: State,
    trip: Option<(i64, bool)>,
    mail_until: i64,
    right: bool,
}

impl Director {
    pub fn replay(&mut self, now: i64, delivery: bool) {
        self.trip = Some((now, delivery));
    }
    pub fn deadline(&self) -> i64 {
        self.trip
            .map_or(self.mail_until, |(started, _)| started + TRIP)
    }

    pub fn frame(&mut self, view: &Snapshot, now: i64, animate: bool) -> Frame {
        let actor = view.current();
        let state = if !view.online {
            State::Offline
        } else {
            actor.map_or(State::Done, |a| a.state)
        };
        let queen = actor.is_none_or(|a| a.queen);
        let id = actor.map_or("", |m| m.id.as_str());
        let next_stamp = view.events.first().map_or(0, |e| e.at);
        let switch = self.id != id || self.previous == State::Offline;
        if switch {
            self.generation = self.generation.wrapping_add(1);
            self.id = id.to_owned();
            self.trip = None;
            self.mail_until = 0;
            self.right = true;
        } else if let Some(m) = actor {
            if self.previous == State::Done && state == State::Working {
                // Leave through the same door that we used to fly in.
                self.trip = None;
                self.right = !self.right;
            }
            let mut visit = false;
            for e in view.events.iter().take_while(|e| e.at > self.last_event) {
                if !(0..=12000).contains(&(now - e.at)) || e.to != "/root" {
                    continue;
                }
                if e.from == m.path && !queen {
                    if matches!(e.action, Action::Message | Action::Report)
                        || (self.previous != State::Done
                            && matches!(e.action, Action::Deliver | Action::Return))
                    {
                        visit = true
                    }
                } else if matches!(e.action, Action::Deliver | Action::Message | Action::Report) {
                    self.mail_until = now + 2200
                }
            }
            let finished = !queen && self.previous == State::Working && state == State::Done;
            if animate && (finished || visit) {
                let delivery = state == State::Done;
                if self.trip.is_none() || (finished && !self.trip.is_some_and(|t| t.1)) {
                    self.trip = Some((now, delivery));
                }
            }
        }
        self.previous = state;
        self.last_event = next_stamp;
        if !animate || queen || !matches!(state, State::Working | State::Done) {
            self.trip = None
        }
        if self.trip.is_some_and(|(start, _)| now - start >= TRIP) {
            self.trip = None;
            self.right = !self.right;
        }
        if self.mail_until <= now {
            self.mail_until = 0
        }
        let scene = if let Some((_, delivery)) = self.trip {
            Scene::Report { delivery }
        } else {
            match state {
                State::Working => Scene::Cruise,
                State::Done => Scene::Nap,
                state => Scene::Signal(state),
            }
        };
        Frame {
            queen,
            generation: self.generation,
            right: self.right,
            scene,
            mail: self.mail_until > now,
            animate,
            serial: self.trip.map_or(0, |t| t.0),
        }
    }
}
