//! WM_TIMER and Composition can run on different clocks. Do not reset the
//! animated path to its destination until its own visual batch has finished.
use super::*;
use std::sync::{Arc, atomic::AtomicU8};
use windows::{
    Foundation::TypedEventHandler,
    UI::Composition::{CompositionBatchTypes, CompositionScopedBatch},
};

const PLAYING: u8 = 0;
const WAITING: u8 = 1;
const DONE: u8 = 2;

#[derive(Default)]
struct Signal(AtomicU8);

impl Signal {
    // Either we observe completion or the callback observes our request for
    // a wakeup. A stale timer cannot move DONE back to WAITING.
    fn wait(&self) -> bool {
        self.0
            .compare_exchange(PLAYING, WAITING, Ordering::AcqRel, Ordering::Acquire)
            != Err(DONE)
    }

    fn finish(&self) -> bool {
        self.0.swap(DONE, Ordering::AcqRel) == WAITING
    }
}

pub(super) struct Completion {
    batch: CompositionScopedBatch,
    listener: i64,
    signal: Arc<Signal>,
}

impl Completion {
    pub(super) fn run<T>(
        compositor: &windows::UI::Composition::Compositor,
        start: impl FnOnce() -> Result<T>,
    ) -> Result<(T, Self)> {
        let batch = compositor.CreateScopedBatch(CompositionBatchTypes::Animation)?;
        let signal = Arc::new(Signal::default());
        let callback = signal.clone();
        let started = (|| -> Result<_> {
            let listener = batch.Completed(&TypedEventHandler::new(move |_, _| {
                if callback.finish() {
                    crate::app::companion_wake();
                }
                Ok(())
            }))?;
            let fence = Self {
                batch: batch.clone(),
                listener,
                signal,
            };
            Ok((start()?, fence))
        })();
        // Close the scope even if starting a visual failed. Unrelated menu
        // effects and the next act must never join the previous batch.
        batch.End()?;
        started
    }

    pub(super) fn finished(&self) -> bool {
        self.signal.0.load(Ordering::Acquire) == DONE
    }
}

impl Drop for Completion {
    fn drop(&mut self) {
        self.signal.finish();
        let _ = self.batch.RemoveCompleted(self.listener);
    }
}

impl Companion {
    pub fn waiting_for_animation(&self) -> bool {
        // Register on both batches, even if one is still playing. Whichever
        // finishes last must be able to wake the UI.
        let motion = self.completion.as_ref().is_some_and(|c| c.signal.wait());
        let bounds = self
            .playback
            .adjustment
            .as_ref()
            .is_some_and(|c| c.signal.wait());
        motion || bounds
    }

    pub fn animation_finished(&self) -> bool {
        (self.completion.is_some() || self.playback.adjustment.is_some())
            && self.completion.as_ref().is_none_or(Completion::finished)
            && !self.playback.adjusting()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn timer_first_arms_one_wakeup_and_completion_first_needs_none() {
        let late = Signal::default();
        assert!(late.wait());
        assert!(late.wait());
        assert!(late.finish());
        assert!(!late.finish());
        assert!(!late.wait());
        let early = Signal::default();
        assert!(!early.finish());
        assert!(!early.wait());
        assert!(!early.wait());
    }
}
