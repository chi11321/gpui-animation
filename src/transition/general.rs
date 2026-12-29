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

macro_rules! impl_static_curve {
    ($ty:ident, $calc:expr) => {
        impl Transition for $ty {
            #[inline]
            fn calculate(&self, t: f32) -> f32 {
                ($calc)(t)
            }

            #[inline]
            fn as_static(&self) -> Option<&'static dyn Transition> {
                static INSTANCE: $ty = $ty;
                Some(&INSTANCE)
            }
        }
    };
}

impl_static_curve!(Linear, |t: f32| t);
impl_static_curve!(EaseInQuad, |t: f32| t * t);
impl_static_curve!(EaseOutQuad, |t: f32| {
    let inv = 1.0 - t;
    1.0 - inv * inv
});
impl_static_curve!(EaseInOutQuad, |t: f32| {
    if t < 0.5 {
        2.0 * t * t
    } else {
        let u = -2.0 * t + 2.0;
        1.0 - (u * u) * 0.5
    }
});
impl_static_curve!(EaseOutCubic, |t: f32| {
    let inv = 1.0 - t;
    1.0 - inv * inv * inv
});
impl_static_curve!(EaseInOutCubic, |t: f32| {
    if t < 0.5 {
        4.0 * t * t * t
    } else {
        let u = -2.0 * t + 2.0;
        1.0 - (u * u * u) * 0.5
    }
});
impl_static_curve!(EaseOutQuart, |t: f32| {
    let inv = 1.0 - t;
    let inv2 = inv * inv;
    1.0 - inv2 * inv2
});
impl_static_curve!(EaseOutSine, |t: f32| (t * std::f32::consts::FRAC_PI_2).sin());
impl_static_curve!(EaseInOutSine, |t: f32| -((std::f32::consts::PI * t).cos() - 1.0) * 0.5);
impl_static_curve!(EaseInExpo, |t: f32| {
    if t <= 0.0 {
        0.0
    } else {
        (10.0 * t - 10.0).exp2()
    }
});
impl_static_curve!(EaseOutExpo, |t: f32| {
    if t >= 1.0 {
        1.0
    } else {
        1.0 - (-10.0 * t).exp2()
    }
});

/// Wraps any [`Transition`] with a leading delay (expressed as an explicit
/// [`Duration`]).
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
    #[inline]
    fn sample_at(&self, elapsed_secs: f32, duration: Duration) -> (f32, bool) {
        let delay_secs = self.delay.as_secs_f32();
        if elapsed_secs < delay_secs {
            return (0.0, false);
        }
        self.inner.sample_at(elapsed_secs - delay_secs, duration)
    }

    #[inline]
    fn calculate(&self, t: f32) -> f32 {
        self.inner.calculate(t)
    }
}
