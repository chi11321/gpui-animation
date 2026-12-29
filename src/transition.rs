use std::collections::VecDeque;
use std::sync::atomic::{AtomicU32, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::{Duration, Instant};

use gpui::ElementId;

pub mod color;
pub mod general;
pub mod position;
pub mod spring;

use general::{EaseOutCubic, Linear};
use spring::Spring;

/// Process-wide animation playback speed multiplier (`1.0` = normal, `2.0` =
/// twice as fast, `0.5` = half speed). Stored as `f32::to_bits()` in an
/// `AtomicU32` for lock-free ~1 ns reads on every animation frame.
static TIME_SCALE_BITS: AtomicU32 = AtomicU32::new(1.0_f32.to_bits());

/// Set the global animation speed multiplier for **all** transitions (springs,
/// duration-based easing curves, `Delay`, `Presence`, and presets).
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
/// [`Self::is_finished`], [`Self::sample_at`], and [`Self::as_spring`].
pub trait Transition: Send + Sync + 'static {
    fn run(&self, start: Instant, duration: Duration) -> f32 {
        self.sample_at(scaled_elapsed_secs(start), duration).0
    }

    fn calculate(&self, t: f32) -> f32;

    /// Returns `true` once the transition has finished and no further frames
    /// need to be scheduled.
    fn is_finished(&self, start: Instant, duration: Duration) -> bool {
        self.sample_at(scaled_elapsed_secs(start), duration).1
    }

    /// Sample `(progress, finished)` at `elapsed_secs` (already multiplied by
    /// [`time_scale`]) in a single pass with zero redundant clock reads or
    /// math evaluations.
    #[inline]
    fn sample_at(&self, elapsed_secs: f32, duration: Duration) -> (f32, bool) {
        if duration.is_zero() {
            return (1.0, true);
        }
        let dur_secs = duration.as_secs_f32();
        if elapsed_secs >= dur_secs {
            (1.0, true)
        } else {
            let t = (elapsed_secs / dur_secs).clamp(0.0, 1.0);
            (self.calculate(t), false)
        }
    }

    /// If this transition is a damped spring, returns its parameters so the
    /// engine can store it inline and carry velocity across mid-flight
    /// interruptions with zero heap allocation.
    fn as_spring(&self) -> Option<Spring> {
        None
    }

    /// If this transition is a stateless zero-sized curve, returns a `'static`
    /// reference so the engine can store it with zero heap allocation and zero
    /// atomic reference counting.
    fn as_static(&self) -> Option<&'static dyn Transition> {
        None
    }
}

pub trait IntoArcTransition<T: Transition + 'static> {
    fn into_arc(self) -> Arc<T>;

    /// Borrow the underlying transition without forcing an `Arc` allocation.
    fn as_transition(&self) -> &T;
}

impl<T: Transition + 'static> IntoArcTransition<T> for T {
    #[inline]
    fn into_arc(self) -> Arc<T> {
        Arc::new(self)
    }

    #[inline]
    fn as_transition(&self) -> &T {
        self
    }
}

impl<T: Transition + 'static> IntoArcTransition<T> for Arc<T> {
    #[inline]
    fn into_arc(self) -> Arc<T> {
        self
    }

    #[inline]
    fn as_transition(&self) -> &T {
        self
    }
}

/// Zero-allocation internal transition handle.
///
/// - `Spring(Spring)`: inline `Copy` physics — zero heap allocation, zero
///   atomic refcount traffic, zero vtable dispatch.
/// - `Static(&'static dyn Transition)`: built-in ZST easing curves — zero heap
///   allocation, zero atomic refcount traffic.
/// - `Shared(Arc<dyn Transition>)`: custom or stateful transitions (e.g.
///   [`general::Delay`] or user-defined curves).
#[derive(Clone)]
pub(crate) enum TransitionKind {
    Spring(Spring),
    Static(&'static dyn Transition),
    Shared(Arc<dyn Transition>),
}

impl TransitionKind {
    #[inline]
    pub const fn ease_out_cubic() -> Self {
        Self::Static(&EaseOutCubic)
    }

    #[inline]
    pub const fn linear() -> Self {
        Self::Static(&Linear)
    }

    #[inline]
    pub fn from_input<T, I>(input: I) -> Self
    where
        T: Transition + 'static,
        I: IntoArcTransition<T>,
    {
        let t = input.as_transition();
        if let Some(spring) = t.as_spring() {
            return Self::Spring(spring);
        }
        if let Some(static_ref) = t.as_static() {
            return Self::Static(static_ref);
        }
        Self::Shared(input.into_arc())
    }

    #[inline]
    pub fn from_arc_ref(arc: &Arc<dyn Transition>) -> Self {
        if let Some(spring) = arc.as_spring() {
            return Self::Spring(spring);
        }
        if let Some(static_ref) = arc.as_static() {
            return Self::Static(static_ref);
        }
        Self::Shared(Arc::clone(arc))
    }

    #[inline]
    pub fn as_spring(&self) -> Option<Spring> {
        match self {
            Self::Spring(s) => Some(*s),
            Self::Static(t) => t.as_spring(),
            Self::Shared(t) => t.as_spring(),
        }
    }

    #[inline]
    pub fn is_spring(&self) -> bool {
        self.as_spring().is_some()
    }

    /// Sample `(progress, velocity, finished)` at `elapsed_secs` (already
    /// multiplied by [`time_scale`]) in a single pass.
    #[inline]
    pub fn sample_at_with_velocity(
        &self,
        elapsed_secs: f32,
        duration: Duration,
        initial_velocity: f32,
    ) -> (f32, f32, bool) {
        match self {
            Self::Spring(spring) => spring.sample_or_settle(elapsed_secs, initial_velocity),
            Self::Static(t) => {
                let (p, done) = t.sample_at(elapsed_secs, duration);
                (p, 0.0, done)
            }
            Self::Shared(t) => {
                if let Some(spring) = t.as_spring() {
                    spring.sample_or_settle(elapsed_secs, initial_velocity)
                } else {
                    let (p, done) = t.sample_at(elapsed_secs, duration);
                    (p, 0.0, done)
                }
            }
        }
    }

    /// Sample `(progress, finished)` at `elapsed_secs` (already multiplied by
    /// [`time_scale`]) in a single pass.
    #[inline]
    pub fn sample_at(&self, elapsed_secs: f32, duration: Duration) -> (f32, bool) {
        match self {
            Self::Spring(spring) => {
                let (p, _, done) = spring.sample_or_settle(elapsed_secs, 0.0);
                (p, done)
            }
            Self::Static(t) => t.sample_at(elapsed_secs, duration),
            Self::Shared(t) => t.sample_at(elapsed_secs, duration),
        }
    }
}

/// Shared singleton `Arc` for [`EaseOutCubic`] so public fields exposing
/// `Arc<dyn Transition>` (like `PopoverConfig::transition`) avoid allocating
/// on every frame when using the default curve.
pub(crate) fn shared_ease_out_cubic() -> Arc<dyn Transition> {
    static INSTANCE: LazyLock<Arc<dyn Transition>> = LazyLock::new(|| Arc::new(EaseOutCubic));
    Arc::clone(&INSTANCE)
}

// ---------------------------------------------------------------------------
// Lock-free-on-read, bounded reset epochs
// ---------------------------------------------------------------------------
//
// In 0.3 all per-element animation state lives in GPUI's `window.use_keyed_state`
// / `window.with_element_state` and is automatically reclaimed when an element
// unmounts. These tiny epoch counters only exist so callers can explicitly snap
// a *still-mounted* element (or an entire view tree) back to a fresh state via
// `reset_transition` / `reset_all_transitions` without needing `&mut App`.
//
// Hot-path optimization: `ITEM_RESET_VERSION` is an `AtomicU64` bumped only
// when `reset_state` / `reset_all_states` is called. Elements cache the last
// observed version and skip acquiring `ITEM_RESET_EPOCHS` entirely on normal
// frames (zero mutex locks at 120+ Hz).

static GLOBAL_RESET_EPOCH: AtomicU64 = AtomicU64::new(0);
static NEXT_ITEM_EPOCH: AtomicU64 = AtomicU64::new(1);
static ITEM_RESET_VERSION: AtomicU64 = AtomicU64::new(0);
static ITEM_RESET_COUNT: AtomicUsize = AtomicUsize::new(0);

const MAX_PENDING_RESETS: usize = 256;

static ITEM_RESET_EPOCHS: LazyLock<Mutex<VecDeque<(ElementId, u64)>>> =
    LazyLock::new(|| Mutex::new(VecDeque::with_capacity(32)));

#[inline]
pub(crate) fn global_reset_epoch() -> u64 {
    GLOBAL_RESET_EPOCH.load(Ordering::Relaxed)
}

#[inline]
pub(crate) fn item_reset_version() -> u64 {
    ITEM_RESET_VERSION.load(Ordering::Relaxed)
}

pub(crate) fn item_reset_epoch(id: &ElementId) -> u64 {
    if ITEM_RESET_COUNT.load(Ordering::Relaxed) == 0 {
        return 0;
    }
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
    {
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
        ITEM_RESET_COUNT.store(guard.len(), Ordering::Relaxed);
    }
    ITEM_RESET_VERSION.fetch_add(1, Ordering::Release);
}

pub(crate) fn reset_all_states() {
    GLOBAL_RESET_EPOCH.fetch_add(1, Ordering::Relaxed);
    if let Ok(mut guard) = ITEM_RESET_EPOCHS.lock() {
        guard.clear();
        ITEM_RESET_COUNT.store(0, Ordering::Relaxed);
    }
    ITEM_RESET_VERSION.fetch_add(1, Ordering::Release);
}
