use std::time::Duration;

use crate::transition::Transition;

#[derive(Clone, Copy, Debug, Default)]
pub struct Linear;
#[derive(Clone, Copy, Debug, Default)]
pub struct EaseInQuad;
#[derive(Clone, Copy, Debug, Default)]
pub struct EaseOutQuad;
#[derive(Clone, Copy, Debug, Default)]
pub struct EaseInOutQuad;
#[derive(Clone, Copy, Debug, Default)]
pub struct EaseOutCubic;
#[derive(Clone, Copy, Debug, Default)]
pub struct EaseInOutCubic;
#[derive(Clone, Copy, Debug, Default)]
pub struct EaseOutQuart;
#[derive(Clone, Copy, Debug, Default)]
pub struct EaseOutSine;
#[derive(Clone, Copy, Debug, Default)]
pub struct EaseInOutSine;
#[derive(Clone, Copy, Debug, Default)]
pub struct EaseInExpo;
#[derive(Clone, Copy, Debug, Default)]
pub struct EaseOutExpo;

impl Transition for Linear {
    fn calculate(&self, t: f32) -> f32 {
        t
    }
}

impl Transition for EaseInQuad {
    fn calculate(&self, t: f32) -> f32 {
        t * t
    }
}

impl Transition for EaseOutQuad {
    fn calculate(&self, t: f32) -> f32 {
        let inv = 1.0 - t;
        1.0 - inv * inv
    }
}

impl Transition for EaseInOutQuad {
    fn calculate(&self, t: f32) -> f32 {
        if t < 0.5 {
            2.0 * t * t
        } else {
            1.0 - (-2.0 * t + 2.0).powi(2) / 2.0
        }
    }
}

impl Transition for EaseOutCubic {
    fn calculate(&self, t: f32) -> f32 {
        let inv = 1.0 - t;
        1.0 - inv * inv * inv
    }
}

impl Transition for EaseInOutCubic {
    fn calculate(&self, t: f32) -> f32 {
        if t < 0.5 {
            4.0 * t * t * t
        } else {
            1.0 - (-2.0 * t + 2.0).powi(3) / 2.0
        }
    }
}

impl Transition for EaseOutQuart {
    fn calculate(&self, t: f32) -> f32 {
        let inv = 1.0 - t;
        1.0 - inv * inv * inv * inv
    }
}

impl Transition for EaseOutSine {
    fn calculate(&self, t: f32) -> f32 {
        (t * std::f32::consts::PI / 2.0).sin()
    }
}

impl Transition for EaseInOutSine {
    fn calculate(&self, t: f32) -> f32 {
        -((std::f32::consts::PI * t).cos() - 1.0) / 2.0
    }
}

impl Transition for EaseInExpo {
    fn calculate(&self, t: f32) -> f32 {
        if t <= 0.0 {
            0.0
        } else {
            (2.0_f32).powf(10.0 * t - 10.0)
        }
    }
}

impl Transition for EaseOutExpo {
    fn calculate(&self, t: f32) -> f32 {
        if t >= 1.0 {
            1.0
        } else {
            1.0 - (2.0_f32).powf(-10.0 * t)
        }
    }
}

/// Wraps any [`Transition`] with a leading delay (expressed either as a
/// fraction of the total duration or as an explicit [`Duration`]).
#[derive(Clone, Copy, Debug)]
pub struct Delay<T> {
    delay: Duration,
    inner: T,
}

impl<T: Transition> Delay<T> {
    pub const fn new(delay: Duration, inner: T) -> Self {
        Self { delay, inner }
    }
}

impl<T: Transition> Transition for Delay<T> {
    fn run(&self, start: std::time::Instant, duration: Duration) -> f32 {
        let elapsed = start.elapsed();
        if elapsed < self.delay {
            return 0.0;
        }
        let active = elapsed.saturating_sub(self.delay);
        if duration.is_zero() {
            return 1.0;
        }
        let t = (active.as_secs_f32() / duration.as_secs_f32()).clamp(0.0, 1.0);
        self.inner.calculate(t)
    }

    fn calculate(&self, t: f32) -> f32 {
        self.inner.calculate(t)
    }

    fn is_finished(&self, start: std::time::Instant, duration: Duration) -> bool {
        start.elapsed() >= self.delay.saturating_add(duration)
    }
}
