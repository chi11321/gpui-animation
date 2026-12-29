//! Unified backdrop paint layer for zero-lag under-element glows and shadows.
//!
//! In GPUI, sibling elements paint strictly in tree order: an earlier card's
//! outer drop shadow or under-glow is painted before its later siblings and
//! gets occluded by their opaque surfaces, while a later card's glow bleeds
//! asymmetrically over earlier cards.
//!
//! This module eliminates both artifacts in a single frame with zero extra
//! layout nodes by leveraging GPUI's two-phase `prepaint` → `paint` lifecycle:
//!
//! 1. Wrap a container (for example a card grid or scroll body) with
//!    [`BackdropLayerExt::with_backdrop_layer`].
//! 2. Attach [`BackdropDrawExt::with_backdrop_draw`] to any descendant
//!    element at any nesting depth.
//!
//! During `prepaint`, each descendant receives its exact post-scroll
//! `Bounds<Pixels>` and optionally queues a backdrop painter onto the nearest
//! enclosing [`BackdropLayer`]. During `paint`, the backdrop layer executes
//! all queued painters in one contiguous pass **before** any child paints, so
//! every glow sits cleanly underneath all cards in a single GPU shadow batch
//! with zero 1-frame lag (even during smooth scrolling).
//!
//! If a descendant using [`BackdropDrawExt::with_backdrop_draw`] is rendered
//! without an enclosing [`BackdropLayer`], it falls back seamlessly to
//! painting inline right before the child element.
//!
//! # Example
//!
//! ```ignore
//! use gpui::*;
//! use gpui_animation::prelude::*;
//!
//! div()
//!     .flex()
//!     .flex_wrap()
//!     .gap_3()
//!     .children(cards.into_iter().map(|card| {
//!         card.with_backdrop_draw(|bounds, _window, _cx| {
//!             Some(Box::new(move |bounds, window, _cx| {
//!                 window.paint_drop_shadows(bounds, Corners::all(px(8.0)), &[/* ... */]);
//!             }))
//!         })
//!     }))
//!     .with_backdrop_layer();
//! ```

use std::cell::RefCell;

use gpui::{
    AnyElement, App, Bounds, Element, ElementId, GlobalElementId, InspectorElementId, IntoElement,
    LayoutId, Pixels, Window,
};

/// Painter closure executed by an enclosing [`BackdropLayer`] before its
/// children paint (or inline right before the emitter's child when no
/// enclosing layer is mounted).
pub type BackdropPaintFn = Box<dyn FnOnce(Bounds<Pixels>, &mut Window, &mut App) + 'static>;

type BackdropPrepaintFn =
    Box<dyn FnOnce(Bounds<Pixels>, &mut Window, &mut App) -> Option<BackdropPaintFn> + 'static>;

type BackdropCommands = Vec<(Bounds<Pixels>, BackdropPaintFn)>;

const MAX_POOLED_BUFFERS: usize = 8;

#[derive(Default)]
struct BackdropStack {
    /// Stack of active [`BackdropLayer`] command buffers during GPUI's
    /// single-threaded depth-first `prepaint` traversal.
    active: Vec<BackdropCommands>,
    /// Recycled empty `Vec` buffers reused across frames so steady-state
    /// frames incur zero `Vec` / `Rc` / `RefCell` allocations.
    pool: Vec<BackdropCommands>,
}

impl BackdropStack {
    #[inline]
    fn push_layer(&mut self) {
        let buf = self.pool.pop().unwrap_or_default();
        self.active.push(buf);
    }

    #[inline]
    fn pop_layer(&mut self) -> BackdropCommands {
        self.active.pop().unwrap_or_default()
    }

    #[inline]
    fn recycle(&mut self, mut buf: BackdropCommands) {
        buf.clear();
        if self.pool.len() < MAX_POOLED_BUFFERS && buf.capacity() > 0 {
            self.pool.push(buf);
        }
    }
}

thread_local! {
    static BACKDROP_STACK: RefCell<BackdropStack> = RefCell::new(BackdropStack::default());
}

/// RAII guard that guarantees the pushed layer buffer is popped and recycled
/// even if a child's `prepaint` unwinds.
struct BackdropStackGuard {
    active: bool,
}

impl BackdropStackGuard {
    #[inline]
    fn push() -> Self {
        BACKDROP_STACK.with(|stack| stack.borrow_mut().push_layer());
        Self { active: true }
    }

    #[inline]
    fn finish(mut self) -> BackdropCommands {
        self.active = false;
        BACKDROP_STACK.with(|stack| stack.borrow_mut().pop_layer())
    }
}

impl Drop for BackdropStackGuard {
    fn drop(&mut self) {
        if self.active {
            BACKDROP_STACK.with(|stack| {
                let mut stack = stack.borrow_mut();
                let buf = stack.pop_layer();
                stack.recycle(buf);
            });
        }
    }
}

/// Queue a backdrop paint closure onto the nearest enclosing [`BackdropLayer`]
/// during `prepaint`.
///
/// Returns `Ok(())` when absorbed by an enclosing layer, or `Err(paint)` when
/// no [`BackdropLayer`] is currently active on the prepaint stack so the
/// caller can fall back to painting inline.
#[inline]
pub fn emit_backdrop_draw(
    bounds: Bounds<Pixels>,
    paint: BackdropPaintFn,
) -> Result<(), BackdropPaintFn> {
    BACKDROP_STACK.with(|stack| {
        let mut stack = stack.borrow_mut();
        if let Some(queue) = stack.active.last_mut() {
            queue.push((bounds, paint));
            Ok(())
        } else {
            Err(paint)
        }
    })
}

/// Transparent layout-preserving wrapper that collects backdrop paint commands
/// from any descendant [`BackdropEmitter`] during `prepaint` and paints them
/// in one unified pass underneath `child` during `paint`.
pub struct BackdropLayer {
    child: AnyElement,
}

impl BackdropLayer {
    #[inline]
    pub fn new(child: impl IntoElement) -> Self {
        Self {
            child: child.into_any_element(),
        }
    }
}

impl Element for BackdropLayer {
    type RequestLayoutState = ();
    type PrepaintState = BackdropCommands;

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, Self::RequestLayoutState) {
        let layout_id = self.child.request_layout(window, cx);
        (layout_id, ())
    }

    fn prepaint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        _bounds: Bounds<Pixels>,
        _request_layout: &mut Self::RequestLayoutState,
        window: &mut Window,
        cx: &mut App,
    ) -> Self::PrepaintState {
        let guard = BackdropStackGuard::push();
        self.child.prepaint(window, cx);
        guard.finish()
    }

    fn paint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        _bounds: Bounds<Pixels>,
        _request_layout: &mut Self::RequestLayoutState,
        prepaint: &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        let mut commands = std::mem::take(prepaint);
        for (bounds, paint_fn) in commands.drain(..) {
            paint_fn(bounds, window, cx);
        }
        BACKDROP_STACK.with(|stack| stack.borrow_mut().recycle(commands));
        self.child.paint(window, cx);
    }
}

/// Transparent layout-preserving wrapper that observes `child`'s exact
/// post-scroll `Bounds<Pixels>` during `prepaint` and emits an optional
/// backdrop paint closure into the nearest enclosing [`BackdropLayer`] (or
/// paints it inline right before `child` when no enclosing layer exists).
///
/// Generic over `F` so callers pay **zero** heap allocation for the `on_prepaint`
/// closure (especially important for large grids where most cards are idle).
pub struct BackdropEmitter<F = BackdropPrepaintFn> {
    child: AnyElement,
    on_prepaint: Option<F>,
}

impl<F> BackdropEmitter<F>
where
    F: FnOnce(Bounds<Pixels>, &mut Window, &mut App) -> Option<BackdropPaintFn> + 'static,
{
    #[inline]
    pub fn new(child: impl IntoElement, on_prepaint: F) -> Self {
        Self {
            child: child.into_any_element(),
            on_prepaint: Some(on_prepaint),
        }
    }
}

impl<F> Element for BackdropEmitter<F>
where
    F: FnOnce(Bounds<Pixels>, &mut Window, &mut App) -> Option<BackdropPaintFn> + 'static,
{
    type RequestLayoutState = ();
    type PrepaintState = Option<(Bounds<Pixels>, BackdropPaintFn)>;

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, Self::RequestLayoutState) {
        let layout_id = self.child.request_layout(window, cx);
        (layout_id, ())
    }

    fn prepaint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _request_layout: &mut Self::RequestLayoutState,
        window: &mut Window,
        cx: &mut App,
    ) -> Self::PrepaintState {
        let fallback = if let Some(on_prepaint) = self.on_prepaint.take() {
            if let Some(paint_fn) = on_prepaint(bounds, window, cx) {
                match emit_backdrop_draw(bounds, paint_fn) {
                    Ok(()) => None,
                    Err(inline_fn) => Some((bounds, inline_fn)),
                }
            } else {
                None
            }
        } else {
            None
        };
        self.child.prepaint(window, cx);
        fallback
    }

    fn paint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        _bounds: Bounds<Pixels>,
        _request_layout: &mut Self::RequestLayoutState,
        prepaint: &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        if let Some((bounds, paint_fn)) = prepaint.take() {
            paint_fn(bounds, window, cx);
        }
        self.child.paint(window, cx);
    }
}

/// Extension trait for designating a container as a unified backdrop paint layer.
pub trait BackdropLayerExt: IntoElement + Sized {
    /// Wrap this element in a [`BackdropLayer`] so descendant elements using
    /// [`BackdropDrawExt::with_backdrop_draw`] have their backdrop draws
    /// batched underneath all children in a single pass.
    #[inline]
    fn with_backdrop_layer(self) -> BackdropLayer {
        BackdropLayer::new(self)
    }
}

impl<E: IntoElement + Sized> BackdropLayerExt for E {}

/// Extension trait for emitting a zero-lag backdrop draw from any element.
pub trait BackdropDrawExt: IntoElement + Sized {
    /// Observe this element's exact post-scroll bounds during `prepaint` and
    /// optionally emit a [`BackdropPaintFn`] to the nearest enclosing
    /// [`BackdropLayer`] (falling back to inline paint right before this
    /// element when no enclosing layer exists).
    ///
    /// Return `None` from `on_prepaint` when the effect is idle to avoid any
    /// closure allocation or paint work.
    #[inline]
    fn with_backdrop_draw<F>(self, on_prepaint: F) -> BackdropEmitter<F>
    where
        F: FnOnce(Bounds<Pixels>, &mut Window, &mut App) -> Option<BackdropPaintFn> + 'static,
    {
        BackdropEmitter::new(self, on_prepaint)
    }
}

impl<E: IntoElement + Sized> BackdropDrawExt for E {}

#[cfg(test)]
mod tests {
    use gpui::{point, px, size};

    use super::*;

    fn sample_bounds(x: f32) -> Bounds<Pixels> {
        Bounds::new(point(px(x), px(0.0)), size(px(100.0), px(60.0)))
    }

    #[test]
    fn emit_without_active_layer_returns_closure_for_inline_fallback() {
        let res = emit_backdrop_draw(sample_bounds(0.0), Box::new(|_, _, _| {}));
        assert!(res.is_err());
    }

    #[test]
    fn nested_backdrop_layers_route_to_nearest_enclosing_queue() {
        let outer_guard = BackdropStackGuard::push();
        assert!(emit_backdrop_draw(sample_bounds(10.0), Box::new(|_, _, _| {})).is_ok());

        let inner = {
            let inner_guard = BackdropStackGuard::push();
            assert!(emit_backdrop_draw(sample_bounds(20.0), Box::new(|_, _, _| {})).is_ok());
            assert!(emit_backdrop_draw(sample_bounds(30.0), Box::new(|_, _, _| {})).is_ok());
            inner_guard.finish()
        };

        // Back on the outer layer after inner guard finished.
        assert!(emit_backdrop_draw(sample_bounds(40.0), Box::new(|_, _, _| {})).is_ok());
        let outer = outer_guard.finish();

        assert_eq!(inner.len(), 2);
        assert_eq!(outer.len(), 2);
        assert_eq!(f32::from(outer[0].0.origin.x), 10.0);
        assert_eq!(f32::from(outer[1].0.origin.x), 40.0);
    }

    #[test]
    fn stack_guard_cleans_up_on_unwind() {
        let panicked = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let _guard = BackdropStackGuard::push();
            let _ = emit_backdrop_draw(sample_bounds(5.0), Box::new(|_, _, _| {}));
            panic!("simulated prepaint panic");
        }));
        assert!(panicked.is_err());
        // Stack must be empty again so subsequent calls don't see a stale layer.
        assert!(emit_backdrop_draw(sample_bounds(0.0), Box::new(|_, _, _| {})).is_err());
    }
}
