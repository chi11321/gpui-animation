use std::cell::Cell;
use std::fmt::Debug;

use gpui::*;

thread_local! {
    static CURRENT_REM_SIZE: Cell<Pixels> = const { Cell::new(px(16.0)) };
}

#[inline]
pub(crate) fn set_rem_size(rem: Pixels) {
    CURRENT_REM_SIZE.with(|cell| cell.set(rem));
}

#[inline]
pub(crate) fn current_rem_size() -> Pixels {
    CURRENT_REM_SIZE.with(Cell::get)
}

macro_rules! optional_refine_interp {
    ($self:expr, $other:expr, $field:ident, $t:expr) => {
        if let Some(a) = $self.$field.as_ref()
            && let Some(b) = $other.$field.as_ref()
            && a.ne(b)
        {
            Some(a.interpolate(b, $t))
        } else {
            $other.$field.clone()
        }
    };
}

macro_rules! refine_interp {
    ($self:expr, $other:expr, $field:ident, $t:expr) => {
        if $self.$field.ne(&$other.$field) {
            $self.$field.interpolate(&$other.$field, $t)
        } else {
            $self.$field.clone()
        }
    };
}

macro_rules! fast_optional_refine_interp {
    ($self:expr, $other:expr, $field:ident, $t:expr, $out:expr) => {
        match ($self.$field.as_ref(), $other.$field.as_ref()) {
            (Some(a), Some(b)) if a.ne(b) => {
                $out.$field = Some(a.interpolate(b, $t));
            }
            (Some(_), Some(_)) => {}
            _ => {
                $out.$field = $other.$field.clone();
            }
        }
    };
}

macro_rules! fast_refine_interp {
    ($self:expr, $other:expr, $field:ident, $t:expr, $out:expr) => {
        if $self.$field.ne(&$other.$field) {
            $out.$field = $self.$field.interpolate(&$other.$field, $t);
        }
    };
}

/// Bitmask of `StyleRefinement` property groups so the engine only overwrites
/// fields that are actively animated or held by an interactive override,
/// letting all other static/theme/layout styles pass through fresh each frame.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct StyleMask(u32);

impl StyleMask {
    pub const NONE: Self = Self(0);
    const SCROLLBAR_WIDTH: u32 = 1 << 0;
    const ASPECT_RATIO: u32 = 1 << 1;
    const SIZE: u32 = 1 << 2;
    const MAX_SIZE: u32 = 1 << 3;
    const MIN_SIZE: u32 = 1 << 4;
    const MARGIN: u32 = 1 << 5;
    const PADDING: u32 = 1 << 6;
    const BORDER_WIDTHS: u32 = 1 << 7;
    const GAP: u32 = 1 << 8;
    const FLEX_BASIS: u32 = 1 << 9;
    const FLEX_GROW: u32 = 1 << 10;
    const FLEX_SHRINK: u32 = 1 << 11;
    const BACKGROUND: u32 = 1 << 12;
    const BORDER_COLOR: u32 = 1 << 13;
    const CORNER_RADII: u32 = 1 << 14;
    const BOX_SHADOW: u32 = 1 << 15;
    const OPACITY: u32 = 1 << 16;
    const INSET: u32 = 1 << 17;
    const TEXT: u32 = 1 << 18;

    #[inline]
    pub const fn is_empty(self) -> bool {
        self.0 == 0
    }

    #[inline]
    pub const fn union(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    /// Compute the mask of fields that differ between two `StyleRefinement`s.
    pub fn diff(a: &StyleRefinement, b: &StyleRefinement) -> Self {
        let mut m = 0u32;
        if a.scrollbar_width != b.scrollbar_width {
            m |= Self::SCROLLBAR_WIDTH;
        }
        if a.aspect_ratio != b.aspect_ratio {
            m |= Self::ASPECT_RATIO;
        }
        if a.size != b.size {
            m |= Self::SIZE;
        }
        if a.max_size != b.max_size {
            m |= Self::MAX_SIZE;
        }
        if a.min_size != b.min_size {
            m |= Self::MIN_SIZE;
        }
        if a.margin != b.margin {
            m |= Self::MARGIN;
        }
        if a.padding != b.padding {
            m |= Self::PADDING;
        }
        if a.border_widths != b.border_widths {
            m |= Self::BORDER_WIDTHS;
        }
        if a.gap != b.gap {
            m |= Self::GAP;
        }
        if a.flex_basis != b.flex_basis {
            m |= Self::FLEX_BASIS;
        }
        if a.flex_grow != b.flex_grow {
            m |= Self::FLEX_GROW;
        }
        if a.flex_shrink != b.flex_shrink {
            m |= Self::FLEX_SHRINK;
        }
        if a.background != b.background {
            m |= Self::BACKGROUND;
        }
        if a.border_color != b.border_color {
            m |= Self::BORDER_COLOR;
        }
        if a.corner_radii != b.corner_radii {
            m |= Self::CORNER_RADII;
        }
        if a.box_shadow != b.box_shadow {
            m |= Self::BOX_SHADOW;
        }
        if a.opacity != b.opacity {
            m |= Self::OPACITY;
        }
        if a.inset != b.inset {
            m |= Self::INSET;
        }
        if a.text != b.text {
            m |= Self::TEXT;
        }
        Self(m)
    }

    /// Copy only the masked fields from `src` into `dst`.
    pub fn apply(self, src: &StyleRefinement, dst: &mut StyleRefinement) {
        if self.0 == 0 {
            return;
        }
        if self.0 & Self::SCROLLBAR_WIDTH != 0 {
            dst.scrollbar_width = src.scrollbar_width;
        }
        if self.0 & Self::ASPECT_RATIO != 0 {
            dst.aspect_ratio = src.aspect_ratio;
        }
        if self.0 & Self::SIZE != 0 {
            dst.size = src.size.clone();
        }
        if self.0 & Self::MAX_SIZE != 0 {
            dst.max_size = src.max_size.clone();
        }
        if self.0 & Self::MIN_SIZE != 0 {
            dst.min_size = src.min_size.clone();
        }
        if self.0 & Self::MARGIN != 0 {
            dst.margin = src.margin.clone();
        }
        if self.0 & Self::PADDING != 0 {
            dst.padding = src.padding.clone();
        }
        if self.0 & Self::BORDER_WIDTHS != 0 {
            dst.border_widths = src.border_widths.clone();
        }
        if self.0 & Self::GAP != 0 {
            dst.gap = src.gap.clone();
        }
        if self.0 & Self::FLEX_BASIS != 0 {
            dst.flex_basis = src.flex_basis;
        }
        if self.0 & Self::FLEX_GROW != 0 {
            dst.flex_grow = src.flex_grow;
        }
        if self.0 & Self::FLEX_SHRINK != 0 {
            dst.flex_shrink = src.flex_shrink;
        }
        if self.0 & Self::BACKGROUND != 0 {
            dst.background = src.background.clone();
        }
        if self.0 & Self::BORDER_COLOR != 0 {
            dst.border_color = src.border_color;
        }
        if self.0 & Self::CORNER_RADII != 0 {
            dst.corner_radii = src.corner_radii.clone();
        }
        if self.0 & Self::BOX_SHADOW != 0 {
            dst.box_shadow = src.box_shadow.clone();
        }
        if self.0 & Self::OPACITY != 0 {
            dst.opacity = src.opacity;
        }
        if self.0 & Self::INSET != 0 {
            dst.inset = src.inset.clone();
        }
        if self.0 & Self::TEXT != 0 {
            dst.text = src.text.clone();
        }
    }
}

pub trait Interpolatable: Clone {
    fn interpolate(&self, other: &Self, t: f32) -> Self;
}

pub trait FastInterpolatable: Clone {
    fn fast_interpolate(&self, other: &Self, t: f32, out: &mut Self);
}

impl Interpolatable for Hsla {
    #[inline]
    fn interpolate(&self, other: &Self, t: f32) -> Self {
        // Clamp t for color channels so spring overshoot never wraps alpha/lightness.
        let tc = t.clamp(0.0, 1.0);

        // Fast path: same hue/saturation/lightness, only alpha differs.
        if self.h == other.h && self.s == other.s && self.l == other.l {
            return Hsla {
                h: self.h,
                s: self.s,
                l: self.l,
                a: (self.a + (other.a - self.a) * tc).clamp(0.0, 1.0),
            };
        }

        // Resolve hue for achromatic endpoints (s == 0 or l == 0/1) to avoid
        // sweeping through unrelated hues.
        let h_from = if self.s <= 0.0 || self.l <= 0.0 || self.l >= 1.0 {
            other.h
        } else {
            self.h
        };
        let h_to = if other.s <= 0.0 || other.l <= 0.0 || other.l >= 1.0 {
            self.h
        } else {
            other.h
        };

        // Shortest path around the hue wheel.
        let mut dt = h_to - h_from;
        if dt > 0.5 {
            dt -= 1.0;
        } else if dt < -0.5 {
            dt += 1.0;
        }
        let h = (h_from + dt * tc).rem_euclid(1.0);

        Hsla {
            h,
            s: (self.s + (other.s - self.s) * tc).clamp(0.0, 1.0),
            l: (self.l + (other.l - self.l) * tc).clamp(0.0, 1.0),
            a: (self.a + (other.a - self.a) * tc).clamp(0.0, 1.0),
        }
    }
}

impl Interpolatable for f32 {
    #[inline]
    fn interpolate(&self, other: &Self, t: f32) -> Self {
        *self + (*other - *self) * t
    }
}

impl Interpolatable for Pixels {
    #[inline]
    fn interpolate(&self, other: &Self, t: f32) -> Self {
        let from = f32::from(*self);
        let to = f32::from(*other);
        px(from.interpolate(&to, t))
    }
}

impl Interpolatable for Rems {
    #[inline]
    fn interpolate(&self, other: &Self, t: f32) -> Self {
        Rems((self.0.interpolate(&other.0, t) * 120.0).round() / 120.0)
    }
}

impl Interpolatable for AbsoluteLength {
    #[inline]
    fn interpolate(&self, other: &Self, t: f32) -> Self {
        match (self, other) {
            (AbsoluteLength::Pixels(f), AbsoluteLength::Pixels(t_val)) => {
                AbsoluteLength::Pixels(f.interpolate(t_val, t))
            }
            (AbsoluteLength::Rems(f), AbsoluteLength::Rems(t_val)) => {
                AbsoluteLength::Rems(f.interpolate(t_val, t))
            }
            (AbsoluteLength::Rems(f), AbsoluteLength::Pixels(t_val)) => AbsoluteLength::Pixels(
                f.to_pixels(current_rem_size()).interpolate(t_val, t),
            ),
            (AbsoluteLength::Pixels(f), AbsoluteLength::Rems(t_val)) => AbsoluteLength::Pixels(
                f.interpolate(&t_val.to_pixels(current_rem_size()), t),
            ),
        }
    }
}

impl Interpolatable for FontWeight {
    #[inline]
    fn interpolate(&self, other: &Self, t: f32) -> Self {
        self.0.interpolate(&other.0, t.clamp(0.0, 1.0)).into()
    }
}

#[derive(Clone)]
#[repr(C)]
pub struct ShadowBackground {
    pub tag: ShadowBackgroundTag,
    pad0: u32,
    pub solid: Hsla,
    pub gradient_angle_or_pattern_height: f32,
    pub colors: [LinearColorStop; 2],
    pad1: u32,
}

#[derive(Clone)]
#[repr(C)]
pub enum ShadowBackgroundTag {
    #[allow(dead_code)]
    Solid = 0,
    LinearGradient = 1,
    #[allow(dead_code)]
    PatternSlash = 2,
}

impl ShadowBackground {
    pub fn from(bg: &Background) -> &Self {
        unsafe { &*(bg as *const Background as *const Self) }
    }

    fn get_effective_colors(&self) -> [LinearColorStop; 2] {
        let fallback = |i: usize| LinearColorStop {
            color: self.solid,
            percentage: if i == 0 { 0. } else { 1. },
        };

        [
            if self.colors[0].eq_none() {
                fallback(0)
            } else {
                self.colors[0]
            },
            if self.colors[1].eq_none() {
                fallback(1)
            } else {
                self.colors[1]
            },
        ]
    }
}

impl Interpolatable for LinearColorStop {
    #[inline]
    fn interpolate(&self, other: &Self, t: f32) -> Self {
        Self {
            color: refine_interp!(self, other, color, t),
            percentage: refine_interp!(self, other, percentage, t),
        }
    }
}

pub trait LinearColorEqNone {
    fn eq_none(&self) -> bool;
}

impl LinearColorEqNone for LinearColorStop {
    fn eq_none(&self) -> bool {
        self.color.h == 0.0 && self.color.s == 0.0 && self.color.l == 0.0 && self.color.a == 0.0
    }
}

impl Interpolatable for ShadowBackground {
    #[inline]
    fn interpolate(&self, other: &Self, t: f32) -> Self {
        let self_colors = self.get_effective_colors();
        let other_colors = other.get_effective_colors();

        Self {
            tag: ShadowBackgroundTag::LinearGradient,
            pad0: other.pad0,
            solid: self.solid.interpolate(&other.solid, t),
            gradient_angle_or_pattern_height: refine_interp!(
                self,
                other,
                gradient_angle_or_pattern_height,
                t
            ),
            colors: [
                self_colors[0].interpolate(&other_colors[0], t),
                self_colors[1].interpolate(&other_colors[1], t),
            ],
            pad1: other.pad1,
        }
    }
}

impl From<ShadowBackground> for Background {
    fn from(shadow: ShadowBackground) -> Self {
        unsafe { std::mem::transmute(shadow) }
    }
}

impl From<ShadowBackground> for Fill {
    fn from(shadow: ShadowBackground) -> Self {
        Fill::from(Background::from(shadow))
    }
}

impl Interpolatable for Fill {
    #[inline]
    fn interpolate(&self, other: &Self, t: f32) -> Self {
        let Fill::Color(bg_start) = self;
        let Fill::Color(bg_end) = other;

        ShadowBackground::from(bg_start)
            .interpolate(ShadowBackground::from(bg_end), t)
            .into()
    }
}

impl Interpolatable for TextStyleRefinement {
    #[inline]
    fn interpolate(&self, other: &Self, t: f32) -> Self {
        Self {
            color: optional_refine_interp!(self, other, color, t),
            background_color: optional_refine_interp!(self, other, background_color, t),
            font_size: optional_refine_interp!(self, other, font_size, t),
            font_weight: optional_refine_interp!(self, other, font_weight, t),
            ..other.clone()
        }
    }
}

impl FastInterpolatable for TextStyleRefinement {
    #[inline]
    fn fast_interpolate(&self, other: &Self, t: f32, out: &mut Self) {
        fast_optional_refine_interp!(self, other, color, t, out);
        fast_optional_refine_interp!(self, other, background_color, t, out);
        fast_optional_refine_interp!(self, other, font_size, t, out);
        fast_optional_refine_interp!(self, other, font_weight, t, out);
    }
}

impl Interpolatable for DefiniteLength {
    #[inline]
    fn interpolate(&self, other: &Self, t: f32) -> Self {
        match (self, other) {
            (Self::Absolute(from), Self::Absolute(to)) => Self::Absolute(from.interpolate(to, t)),
            (Self::Fraction(from), Self::Fraction(to)) => Self::Fraction(from.interpolate(to, t)),
            _ => *other,
        }
    }
}

impl Interpolatable for Length {
    #[inline]
    fn interpolate(&self, other: &Self, t: f32) -> Self {
        match (self, other) {
            (Self::Definite(from), Self::Definite(to)) => Self::Definite(from.interpolate(to, t)),
            _ => *other,
        }
    }
}

impl<T: Clone + Debug + Default + PartialEq + Interpolatable> Interpolatable for Size<T> {
    #[inline]
    fn interpolate(&self, other: &Self, t: f32) -> Self {
        Self {
            width: refine_interp!(self, other, width, t),
            height: refine_interp!(self, other, height, t),
        }
    }
}

impl<T: Clone + Debug + Default + PartialEq + Interpolatable> Interpolatable for SizeRefinement<T> {
    #[inline]
    fn interpolate(&self, other: &Self, t: f32) -> Self {
        Self {
            width: optional_refine_interp!(self, other, width, t),
            height: optional_refine_interp!(self, other, height, t),
        }
    }
}

impl<T: Clone + Debug + Default + PartialEq + Interpolatable> Interpolatable for Edges<T> {
    #[inline]
    fn interpolate(&self, other: &Self, t: f32) -> Self {
        Self {
            top: refine_interp!(self, other, top, t),
            right: refine_interp!(self, other, right, t),
            bottom: refine_interp!(self, other, bottom, t),
            left: refine_interp!(self, other, left, t),
        }
    }
}

impl<T: Clone + Debug + Default + PartialEq + Interpolatable> Interpolatable
    for EdgesRefinement<T>
{
    #[inline]
    fn interpolate(&self, other: &Self, t: f32) -> Self {
        Self {
            top: optional_refine_interp!(self, other, top, t),
            right: optional_refine_interp!(self, other, right, t),
            bottom: optional_refine_interp!(self, other, bottom, t),
            left: optional_refine_interp!(self, other, left, t),
        }
    }
}

impl<T: Clone + Debug + Default + PartialEq + Interpolatable> Interpolatable for Corners<T> {
    #[inline]
    fn interpolate(&self, other: &Self, t: f32) -> Self {
        Self {
            top_left: refine_interp!(self, other, top_left, t),
            top_right: refine_interp!(self, other, top_right, t),
            bottom_right: refine_interp!(self, other, bottom_right, t),
            bottom_left: refine_interp!(self, other, bottom_left, t),
        }
    }
}

impl<T: Clone + Debug + Default + PartialEq + Interpolatable> Interpolatable
    for CornersRefinement<T>
{
    #[inline]
    fn interpolate(&self, other: &Self, t: f32) -> Self {
        Self {
            top_left: optional_refine_interp!(self, other, top_left, t),
            top_right: optional_refine_interp!(self, other, top_right, t),
            bottom_right: optional_refine_interp!(self, other, bottom_right, t),
            bottom_left: optional_refine_interp!(self, other, bottom_left, t),
        }
    }
}

impl<T: Clone + Debug + Default + PartialEq + Interpolatable> Interpolatable for Point<T> {
    #[inline]
    fn interpolate(&self, other: &Self, t: f32) -> Self {
        Self {
            x: refine_interp!(self, other, x, t),
            y: refine_interp!(self, other, y, t),
        }
    }
}

impl Interpolatable for BoxShadow {
    #[inline]
    fn interpolate(&self, other: &Self, t: f32) -> Self {
        Self {
            color: refine_interp!(self, other, color, t),
            offset: refine_interp!(self, other, offset, t),
            blur_radius: refine_interp!(self, other, blur_radius, t),
            spread_radius: refine_interp!(self, other, spread_radius, t),
            inset: if t < 0.5 { self.inset } else { other.inset },
        }
    }
}

impl<T: Interpolatable> Interpolatable for Vec<T> {
    #[inline]
    fn interpolate(&self, other: &Self, t: f32) -> Self {
        let max_len = self.len().max(other.len());
        let mut result = Vec::with_capacity(max_len);

        for i in 0..max_len {
            let from = self.get(i);
            let to = other.get(i);

            match (from, to) {
                (Some(f), Some(to_v)) => result.push(f.interpolate(to_v, t)),
                (_, Some(to_v)) => result.push(to_v.clone()),
                _ => {}
            }
        }

        result
    }
}

impl<T: Interpolatable> Interpolatable for Option<T> {
    #[inline]
    fn interpolate(&self, other: &Self, t: f32) -> Self {
        match (self, other) {
            (Some(a), Some(b)) => Some(a.interpolate(b, t)),
            _ => other.clone(),
        }
    }
}

impl FastInterpolatable for StyleRefinement {
    #[inline]
    fn fast_interpolate(&self, other: &Self, t: f32, out: &mut Self) {
        fast_optional_refine_interp!(self, other, scrollbar_width, t, out);
        fast_optional_refine_interp!(self, other, aspect_ratio, t, out);
        fast_refine_interp!(self, other, size, t, out);
        fast_refine_interp!(self, other, max_size, t, out);
        fast_refine_interp!(self, other, min_size, t, out);
        fast_refine_interp!(self, other, margin, t, out);
        fast_refine_interp!(self, other, padding, t, out);
        fast_refine_interp!(self, other, border_widths, t, out);
        fast_refine_interp!(self, other, gap, t, out);
        fast_optional_refine_interp!(self, other, flex_basis, t, out);
        fast_optional_refine_interp!(self, other, flex_grow, t, out);
        fast_optional_refine_interp!(self, other, flex_shrink, t, out);
        fast_optional_refine_interp!(self, other, background, t, out);
        fast_optional_refine_interp!(self, other, border_color, t, out);
        fast_refine_interp!(self, other, corner_radii, t, out);
        fast_optional_refine_interp!(self, other, box_shadow, t, out);
        // Clamp opacity to [0, 1] so spring overshoot never produces invalid opacity.
        match (self.opacity, other.opacity) {
            (Some(a), Some(b)) if a != b => {
                out.opacity = Some(a.interpolate(&b, t).clamp(0.0, 1.0));
            }
            (Some(_), Some(_)) => {}
            _ => {
                out.opacity = other.opacity;
            }
        }
        fast_refine_interp!(self, other, inset, t, out);

        if self.text != other.text {
            self.text.fast_interpolate(&other.text, t, &mut out.text);
        }
    }
}

/// Builder state handed to transition modifier closures (`.transition_when`,
/// `.transition_on_hover`, `.transition_on_click`).
///
/// Implements [`Styled`] so callers can chain normal GPUI style methods
/// (`.bg(...)`, `.w(...)`, `.opacity(...)`, `.translate_x(...)`, `.origin()`).
#[derive(Clone, Default)]
pub struct State<T: FastInterpolatable + Default + PartialEq> {
    pub(crate) origin: Option<std::rc::Rc<T>>,
    pub(crate) to: T,
}

impl<T: FastInterpolatable + Default + PartialEq> PartialEq for State<T> {
    fn eq(&self, other: &Self) -> bool {
        self.to.eq(&other.to)
    }
}

impl Styled for State<StyleRefinement> {
    fn style(&mut self) -> &mut gpui::StyleRefinement {
        &mut self.to
    }
}

impl<T: FastInterpolatable + Default + PartialEq> State<T> {
    /// Reset the target style back to the element's resting origin style.
    pub fn origin(mut self) -> Self {
        if let Some(ref origin) = self.origin {
            self.to = (**origin).clone();
        }
        self
    }

    #[inline]
    pub(crate) fn from_parts(origin: Option<std::rc::Rc<T>>, base: T) -> Self {
        Self { origin, to: base }
    }
}
