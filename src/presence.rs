//! Mount/unmount lifecycle helper (`Presence`) so overlays, dialogs, tooltips,
//! and toast notifications can play their exit animation before unmounting
//! without manual `smol::Timer` bookkeeping.

use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui::{App, ElementId, Window};

use crate::transition::{IntoArcTransition, Transition};

/// Current lifecycle phase of a [`Presence`]-managed element.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PresencePhase {
    /// Element is mounting and animating from `0.0` → `1.0`.
    Entering,
    /// Element is fully visible (`1.0`).
    Present,
    /// Element is closing and animating from `1.0` → `0.0`.
    Exiting,
    /// Exit animation finished; caller may skip rendering the element.
    Absent,
}

/// Sampled state returned by [`Presence::sample`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PresenceSample {
    pub phase: PresencePhase,
    /// Animated progress in `[0.0, 1.0]` (`0.0` = absent, `1.0` = present).
    pub progress: f32,
}

impl PresenceSample {
    /// Returns `true` while the element should stay mounted in the tree.
    #[inline]
    pub const fn is_mounted(self) -> bool {
        !matches!(self.phase, PresencePhase::Absent)
    }
}

#[derive(Clone)]
struct PresenceState {
    present: bool,
    from: f32,
    to: f32,
    cur: f32,
    start_at: Instant,
    duration: Duration,
    transition: Arc<dyn Transition>,
    running: bool,
}

/// Tracks enter/exit transitions for conditionally shown elements in GPUI
/// keyed state, automatically requesting animation frames while moving.
///
/// ```ignore
/// let p = Presence::new("my-modal", self.open, Duration::from_millis(180), EaseOutCubic)
///     .sample(window, cx);
/// if p.is_mounted() {
///     div().opacity(p.progress)
/// }
/// ```
pub struct Presence {
    id: ElementId,
    present: bool,
    duration: Duration,
    transition: Arc<dyn Transition>,
}

impl Presence {
    pub fn new<T, I>(
        id: impl Into<ElementId>,
        present: bool,
        duration: Duration,
        transition: I,
    ) -> Self
    where
        T: Transition + 'static,
        I: IntoArcTransition<T>,
    {
        Self {
            id: id.into(),
            present,
            duration,
            transition: transition.into_arc(),
        }
    }

    pub(crate) fn with_arc_transition(
        id: impl Into<ElementId>,
        present: bool,
        duration: Duration,
        transition: Arc<dyn Transition>,
    ) -> Self {
        Self {
            id: id.into(),
            present,
            duration,
            transition,
        }
    }

    pub fn sample(self, window: &mut Window, cx: &mut App) -> PresenceSample {
        let key = ElementId::NamedChild(self.id.into(), "__gpui_anim_presence".into());
        let init_present = self.present;
        let init_duration = self.duration;
        let init_transition = self.transition.clone();
        let entity = window.use_keyed_state(key, cx, |_, _| {
            let v = if init_present { 1.0 } else { 0.0 };
            PresenceState {
                present: init_present,
                from: v,
                to: v,
                cur: v,
                start_at: Instant::now(),
                duration: init_duration,
                transition: init_transition,
                running: false,
            }
        });

        let sample = entity.update(cx, |state, _| {
            let target = if self.present { 1.0 } else { 0.0 };

            // Advance existing transition first so reversals capture exact `cur`.
            if state.running {
                let raw = state.transition.run(state.start_at, state.duration);
                if state.transition.is_finished(state.start_at, state.duration) {
                    state.cur = state.to;
                    state.running = false;
                } else {
                    state.cur = state.from + (state.to - state.from) * raw;
                }
            }

            // Detect target flip.
            if state.present != self.present {
                state.present = self.present;
                state.from = state.cur;
                state.to = target;
                state.start_at = Instant::now();
                state.transition = self.transition.clone();
                if self.duration.is_zero() && self.transition.as_spring().is_none() {
                    state.cur = target;
                    state.running = false;
                } else {
                    let frac = (state.to - state.from).abs().clamp(0.0, 1.0);
                    state.duration = if self.transition.as_spring().is_some() {
                        self.duration
                    } else {
                        self.duration.mul_f32(frac.max(0.05))
                    };
                    state.running = (state.to - state.from).abs() > f32::EPSILON;
                }
            }

            let phase = match (state.running, state.present) {
                (true, true) => PresencePhase::Entering,
                (false, true) => PresencePhase::Present,
                (true, false) => PresencePhase::Exiting,
                (false, false) => PresencePhase::Absent,
            };

            PresenceSample {
                phase,
                progress: state.cur.clamp(0.0, 1.0),
            }
        });

        if matches!(
            sample.phase,
            PresencePhase::Entering | PresencePhase::Exiting
        ) {
            window.request_animation_frame();
        }

        sample
    }
}
