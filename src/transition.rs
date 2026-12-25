use std::collections::VecDeque;
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::{Duration, Instant};

use gpui::ElementId;

pub mod color;
pub mod general;
pub mod position;
pub mod spring;

use spring::Spring;

/// Process-wide animation playback speed multiplier (`1.0` = normal, `2.0` =
/// twice as fast, `0.5` = half speed). Stored as `f32::to_bits()` in an
/// `AtomicU32` for lock-free ~1 ns reads on every animation frame.
static TIME_SCALE_BITS: AtomicU32 = AtomicU32::new(1.0_f32.to_bits());

/// Set the global animation speed multiplier for **all** transitions (springs,
/// duration-based easing curves, `Delay`, `Presence`, and `preset::pop`).
///
/// - `1.0` = normal speed (default)
/// - `2.0` = 2× faster (half wall-clock duration)
/// - `0.5` = 0.5× slower (double wall-clock duration)
///
/// Non-finite or non-positive values are ignored so a bad config can never
/// stall or invert running animations.
pub fn set_time_scale(scale: f32) {
    if !scale.is_finite() || scale <= 0.0 {
        return;
    }
    TIME_SCALE_BITS.store(scale.to_bits(), Ordering::Relaxed);
}

/// Read the current global animation speed multiplier.
#[inline]
pub fn time_scale() -> f32 {
    f32::from_bits(TIME_SCALE_BITS.load(Ordering::Relaxed))
}

#[inline]
pub(crate) fn scaled_elapsed_secs(start: Instant) -> f32 {
    start.elapsed().as_secs_f32() * time_scale()
}

/// An easing curve or physical transition model.
///
/// Duration-based curves only need to implement [`Transition::calculate`].
/// Physics-based models (such as [`spring::Spring`]) override [`Self::run`],
/// [`Self::is_finished`], and [`Self::as_spring`].
pub trait Transition: Send + Sync + 'static {
    fn run(&self, start: Instant, duration: Duration) -> f32 {
        if duration.is_zero() {
            return 1.0;
        }
        let t = (scaled_elapsed_secs(start) / duration.as_secs_f32()).clamp(0.0, 1.0);
        self.calculate(t)
    }

    fn calculate(&self, t: f32) -> f32;

    /// Returns `true` once the transition has finished and no further frames
    /// need to be scheduled.
    fn is_finished(&self, start: Instant, duration: Duration) -> bool {
        duration.is_zero() || scaled_elapsed_secs(start) >= duration.as_secs_f32()
    }

    /// If this transition is a damped spring, returns its parameters so the
    /// engine can carry velocity across mid-flight interruptions.
    fn as_spring(&self) -> Option<Spring> {
        None
    }
}

pub trait IntoArcTransition<T: Transition + 'static> {
    fn into_arc(self) -> Arc<T>;
}

impl<T: Transition + 'static> IntoArcTransition<T> for T {
    fn into_arc(self) -> Arc<T> {
        Arc::new(self)
    }
}

impl<T: Transition + 'static> IntoArcTransition<T> for Arc<T> {
    fn into_arc(self) -> Arc<T> {
        self
    }
}

// ---------------------------------------------------------------------------
// Bounded, leak-free reset epochs
// ---------------------------------------------------------------------------
//
// In 0.3 all per-element animation state lives in GPUI's `window.use_keyed_state`
// and is automatically reclaimed when an element unmounts. These tiny epoch
// counters only exist so callers can explicitly snap a *still-mounted* element
// (or an entire view tree) back to a fresh state via `reset_transition` /
// `reset_all_transitions` without needing `&mut App`.

static GLOBAL_RESET_EPOCH: AtomicU64 = AtomicU64::new(0);
static NEXT_ITEM_EPOCH: AtomicU64 = AtomicU64::new(1);

const MAX_PENDING_RESETS: usize = 256;

static ITEM_RESET_EPOCHS: LazyLock<Mutex<VecDeque<(ElementId, u64)>>> =
    LazyLock::new(|| Mutex::new(VecDeque::with_capacity(32)));

pub(crate) fn global_reset_epoch() -> u64 {
    GLOBAL_RESET_EPOCH.load(Ordering::Relaxed)
}

pub(crate) fn item_reset_epoch(id: &ElementId) -> u64 {
    let guard = ITEM_RESET_EPOCHS
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    guard
        .iter()
        .rev()
        .find(|(k, _)| k == id)
        .map(|(_, epoch)| *epoch)
        .unwrap_or(0)
}

pub(crate) fn reset_state(id: &ElementId) {
    let epoch = NEXT_ITEM_EPOCH.fetch_add(1, Ordering::Relaxed);
    let mut guard = ITEM_RESET_EPOCHS
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    if let Some(pos) = guard.iter().position(|(k, _)| k == id) {
        guard.remove(pos);
    }
    if guard.len() >= MAX_PENDING_RESETS {
        guard.pop_front();
    }
    guard.push_back((id.clone(), epoch));
}

pub(crate) fn reset_all_states() {
    GLOBAL_RESET_EPOCH.fetch_add(1, Ordering::Relaxed);
    if let Ok(mut guard) = ITEM_RESET_EPOCHS.lock() {
        guard.clear();
    }
}
