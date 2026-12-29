use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::{prelude::FluentBuilder, *};

use crate::interpolate::{State, StyleMask, set_rem_size};
use crate::transition::{
    IntoArcTransition, Transition, TransitionKind, global_reset_epoch, item_reset_epoch,
    item_reset_version, scaled_elapsed_secs,
};

#[derive(Debug, Clone, Hash, PartialEq, Eq)]
pub enum Event {
    NONE,
    HOVER,
    CLICK,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum AnimationPriority {
    Lowest = 0,
    Low = 25,
    Medium = 50,
    High = 75,
    Realtime = 100,
}

type StyleModifier = Box<dyn FnOnce(State<StyleRefinement>) -> State<StyleRefinement>>;

struct DeclarativeTransition {
    duration: Duration,
    transition: TransitionKind,
    priority: AnimationPriority,
    modifier: StyleModifier,
}

#[derive(Clone)]
struct ActiveLeg {
    from: StyleRefinement,
    to: StyleRefinement,
    /// Where the transition logically started before any mid-flight reversal
    /// (CSS Transitions reversing-adjusted start).
    reversing_adjusted_start: StyleRefinement,
    reversing_factor: f32,
    duration: Duration,
    transition: TransitionKind,
    start_at: Instant,
    /// Normalized velocity carried into a spring when interrupted mid-flight.
    initial_velocity: f32,
    /// Current normalized progress & velocity sampled on the last frame.
    progress: f32,
    velocity: f32,
    mask: StyleMask,
    /// Transient click pulses return automatically to `return_to` once done.
    return_after: Option<(Duration, TransitionKind)>,
}

/// Per-element animation state stored inside GPUI's `window.use_keyed_state`.
/// Reclaimed automatically when the element unmounts.
struct ElementAnimation {
    initialized: bool,
    global_epoch: u64,
    item_reset_version: u64,
    item_epoch: u64,
    /// Pre-transition base style of the element (before any `transition_when*`
    /// or hover/click modifiers). Returned by [`State::origin`].
    origin: Rc<StyleRefinement>,
    /// Latest resting target style (base + declarative transitions), shared via
    /// `Rc` so hover/click callbacks can return to it without cloning.
    resting: Rc<StyleRefinement>,
    /// Latest interpolated style, mutated **in place** during active animation
    /// frames to avoid per-frame `StyleRefinement` clones.
    cur: StyleRefinement,
    /// Active interactive state.
    is_hovered: bool,
    hover_override: Option<StyleRefinement>,
    hover_mask: StyleMask,
    /// Currently running transition leg, if any.
    active: Option<ActiveLeg>,
    priority: AnimationPriority,
}

impl ElementAnimation {
    fn new(global_epoch: u64, item_reset_version: u64, item_epoch: u64) -> Self {
        let empty = Rc::new(StyleRefinement::default());
        Self {
            initialized: false,
            global_epoch,
            item_reset_version,
            item_epoch,
            origin: Rc::clone(&empty),
            resting: empty,
            cur: StyleRefinement::default(),
            is_hovered: false,
            hover_override: None,
            hover_mask: StyleMask::NONE,
            active: None,
            priority: AnimationPriority::Lowest,
        }
    }

    fn reset(&mut self, global_epoch: u64, item_reset_version: u64, item_epoch: u64) {
        let empty = Rc::new(StyleRefinement::default());
        self.initialized = false;
        self.global_epoch = global_epoch;
        self.item_reset_version = item_reset_version;
        self.item_epoch = item_epoch;
        self.origin = Rc::clone(&empty);
        self.resting = empty;
        self.cur = StyleRefinement::default();
        self.is_hovered = false;
        self.hover_override = None;
        self.hover_mask = StyleMask::NONE;
        self.active = None;
        self.priority = AnimationPriority::Lowest;
    }

    /// Sample and advance any active leg **in place** at the current instant.
    /// Zero `StyleRefinement` clones, single clock read, single curve/spring
    /// evaluation, and bitmask-scoped field interpolation.
    /// Returns `true` if another animation frame must be requested.
    fn advance(&mut self) -> bool {
        let Some(leg) = self.active.as_mut() else {
            return false;
        };

        let elapsed_secs = scaled_elapsed_secs(leg.start_at);
        let (progress, velocity, finished) = leg.transition.sample_at_with_velocity(
            elapsed_secs,
            leg.duration,
            leg.initial_velocity,
        );

        leg.progress = progress;
        leg.velocity = velocity;

        if finished {
            let leg = self.active.take().unwrap();
            self.cur = leg.to;

            if let Some((ret_dur, ret_trans)) = leg.return_after {
                let target = if self.is_hovered {
                    self.hover_override
                        .clone()
                        .unwrap_or_else(|| (*self.resting).clone())
                } else {
                    (*self.resting).clone()
                };
                self.priority = if self.is_hovered {
                    AnimationPriority::Medium
                } else {
                    AnimationPriority::Lowest
                };
                self.start_leg(target, ret_dur, ret_trans, None);
                return self.active.is_some();
            }

            if !self.is_hovered {
                self.priority = AnimationPriority::Lowest;
            }
            return false;
        }

        // Disjoint borrow: interpolate ONLY the dirty bitmask fields directly
        // into `self.cur` with zero clones.
        let Self { cur, active, .. } = self;
        let leg = active.as_ref().unwrap();
        leg.mask.fast_interpolate(&leg.from, &leg.to, progress, cur);
        true
    }

    /// Start (or retarget) a transition toward `target`.
    /// Only invoked on the single frame a transition begins or retargets.
    fn start_leg(
        &mut self,
        target: StyleRefinement,
        duration: Duration,
        transition: TransitionKind,
        return_after: Option<(Duration, TransitionKind)>,
    ) {
        let diff_mask = StyleMask::diff(&self.cur, &target);
        if diff_mask.is_empty() {
            self.cur = target;
            self.active = None;
            return;
        }

        let is_spring = transition.is_spring();
        if duration.is_zero() && !is_spring {
            self.cur = target;
            self.active = None;
            return;
        }

        let prev = self.active.take();
        let (effective_duration, reversing_adjusted_start, reversing_factor, initial_velocity, mask) =
            if let Some(prev) = prev {
                let is_reversing = target == prev.reversing_adjusted_start;
                let mask = prev.mask.union(diff_mask);
                if is_spring {
                    let v = if is_reversing {
                        -prev.velocity
                    } else {
                        prev.velocity
                    };
                    (duration, prev.to, 1.0, v, mask)
                } else if is_reversing {
                    let factor = (prev.progress * prev.reversing_factor
                        + (1.0 - prev.reversing_factor))
                        .clamp(0.05, 1.0);
                    (duration.mul_f32(factor), prev.to, factor, 0.0, mask)
                } else {
                    (duration, self.cur.clone(), 1.0, 0.0, mask)
                }
            } else {
                (duration, self.cur.clone(), 1.0, 0.0, diff_mask)
            };

        self.active = Some(ActiveLeg {
            from: self.cur.clone(),
            to: target,
            reversing_adjusted_start,
            reversing_factor,
            duration: effective_duration,
            transition,
            start_at: Instant::now(),
            initial_velocity,
            progress: 0.0,
            velocity: initial_velocity,
            mask,
            return_after,
        });
    }
}

#[derive(IntoElement)]
pub struct AnimatedWrapper<E>
where
    E: IntoElement + StatefulInteractiveElement + ParentElement + FluentBuilder + Styled + 'static,
{
    children: Vec<AnyElement>,
    id: ElementId,
    child: E,
    has_declarative_call: bool,
    /// Inline slot for the first declarative transition so the 95% single-arm
    /// case never heap-allocates a `Vec`.
    first_declarative: Option<DeclarativeTransition>,
    extra_declarative: Vec<DeclarativeTransition>,
    hover_transition: Option<(Duration, TransitionKind)>,
    click_transition: Option<(Duration, TransitionKind)>,
    on_hover: Option<Box<dyn Fn(&bool, &mut Window, &mut App)>>,
    hover_modifier: Option<Box<dyn Fn(&bool, State<StyleRefinement>) -> State<StyleRefinement>>>,
    on_click: Option<Box<dyn Fn(&ClickEvent, &mut Window, &mut App)>>,
    click_modifier:
        Option<Box<dyn Fn(&ClickEvent, State<StyleRefinement>) -> State<StyleRefinement>>>,
}

impl<E: IntoElement + StatefulInteractiveElement + ParentElement + FluentBuilder + Styled + 'static>
    AnimatedWrapper<E>
{
    #[inline]
    fn push_declarative(&mut self, decl: DeclarativeTransition) {
        if self.first_declarative.is_none() {
            self.first_declarative = Some(decl);
        } else {
            self.extra_declarative.push(decl);
        }
    }

    pub fn transition_on_hover<T, I>(
        mut self,
        duration: Duration,
        transition: I,
        modifier: impl Fn(&bool, State<StyleRefinement>) -> State<StyleRefinement> + 'static,
    ) -> Self
    where
        T: Transition + 'static,
        I: IntoArcTransition<T>,
    {
        self.hover_transition = Some((duration, TransitionKind::from_input(transition)));
        self.hover_modifier = Some(Box::new(modifier));
        self
    }

    pub fn transition_on_click<T, I>(
        mut self,
        duration: Duration,
        transition: I,
        modifier: impl Fn(&ClickEvent, State<StyleRefinement>) -> State<StyleRefinement> + 'static,
    ) -> Self
    where
        T: Transition + 'static,
        I: IntoArcTransition<T>,
    {
        self.click_transition = Some((duration, TransitionKind::from_input(transition)));
        self.click_modifier = Some(Box::new(modifier));
        self
    }

    pub fn on_hover(mut self, listener: impl Fn(&bool, &mut Window, &mut App) + 'static) -> Self {
        self.on_hover = Some(Box::new(listener));
        self
    }

    pub fn on_click(
        mut self,
        listener: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_click = Some(Box::new(listener));
        self
    }

    pub fn transition_when<T, I>(
        self,
        condition: bool,
        duration: Duration,
        transition: I,
        then: impl FnOnce(State<StyleRefinement>) -> State<StyleRefinement> + 'static,
    ) -> Self
    where
        T: Transition + 'static,
        I: IntoArcTransition<T>,
    {
        self.transition_when_with_priority(
            condition,
            duration,
            transition,
            AnimationPriority::Lowest,
            then,
        )
    }

    pub fn transition_when_with_priority<T, I>(
        mut self,
        condition: bool,
        duration: Duration,
        transition: I,
        priority: AnimationPriority,
        then: impl FnOnce(State<StyleRefinement>) -> State<StyleRefinement> + 'static,
    ) -> Self
    where
        T: Transition + 'static,
        I: IntoArcTransition<T>,
    {
        self.has_declarative_call = true;
        if condition {
            self.push_declarative(DeclarativeTransition {
                duration,
                transition: TransitionKind::from_input(transition),
                priority,
                modifier: Box::new(then),
            });
        }
        self
    }

    pub fn transition_when_else<T, I>(
        self,
        condition: bool,
        duration: Duration,
        transition: I,
        then: impl FnOnce(State<StyleRefinement>) -> State<StyleRefinement> + 'static,
        else_fn: impl FnOnce(State<StyleRefinement>) -> State<StyleRefinement> + 'static,
    ) -> Self
    where
        T: Transition + 'static,
        I: IntoArcTransition<T>,
    {
        self.transition_when_else_with_priority(
            condition,
            duration,
            transition,
            AnimationPriority::Lowest,
            then,
            else_fn,
        )
    }

    pub fn transition_when_else_with_priority<T, I>(
        mut self,
        condition: bool,
        duration: Duration,
        transition: I,
        priority: AnimationPriority,
        then: impl FnOnce(State<StyleRefinement>) -> State<StyleRefinement> + 'static,
        else_fn: impl FnOnce(State<StyleRefinement>) -> State<StyleRefinement> + 'static,
    ) -> Self
    where
        T: Transition + 'static,
        I: IntoArcTransition<T>,
    {
        self.has_declarative_call = true;
        if condition {
            self.push_declarative(DeclarativeTransition {
                duration,
                transition: TransitionKind::from_input(transition),
                priority,
                modifier: Box::new(then),
            });
        } else {
            self.push_declarative(DeclarativeTransition {
                duration,
                transition: TransitionKind::from_input(transition),
                priority,
                modifier: Box::new(else_fn),
            });
        }
        self
    }

    pub fn transition_when_some<T, I, O>(
        self,
        option: Option<O>,
        duration: Duration,
        transition: I,
        then: impl FnOnce(State<StyleRefinement>) -> State<StyleRefinement> + 'static,
    ) -> Self
    where
        T: Transition + 'static,
        I: IntoArcTransition<T>,
    {
        self.transition_when_some_with_priority(
            option,
            duration,
            transition,
            AnimationPriority::Lowest,
            then,
        )
    }

    pub fn transition_when_some_with_priority<T, I, O>(
        mut self,
        option: Option<O>,
        duration: Duration,
        transition: I,
        priority: AnimationPriority,
        then: impl FnOnce(State<StyleRefinement>) -> State<StyleRefinement> + 'static,
    ) -> Self
    where
        T: Transition + 'static,
        I: IntoArcTransition<T>,
    {
        self.has_declarative_call = true;
        if option.is_some() {
            self.push_declarative(DeclarativeTransition {
                duration,
                transition: TransitionKind::from_input(transition),
                priority,
                modifier: Box::new(then),
            });
        }
        self
    }

    pub fn transition_when_none<T, I, O>(
        self,
        option: &Option<O>,
        duration: Duration,
        transition: I,
        then: impl FnOnce(State<StyleRefinement>) -> State<StyleRefinement> + 'static,
    ) -> Self
    where
        T: Transition + 'static,
        I: IntoArcTransition<T>,
    {
        self.transition_when_none_with_priority(
            option,
            duration,
            transition,
            AnimationPriority::Lowest,
            then,
        )
    }

    pub fn transition_when_none_with_priority<T, I, O>(
        mut self,
        option: &Option<O>,
        duration: Duration,
        transition: I,
        priority: AnimationPriority,
        then: impl FnOnce(State<StyleRefinement>) -> State<StyleRefinement> + 'static,
    ) -> Self
    where
        T: Transition + 'static,
        I: IntoArcTransition<T>,
    {
        self.has_declarative_call = true;
        if option.is_none() {
            self.push_declarative(DeclarativeTransition {
                duration,
                transition: TransitionKind::from_input(transition),
                priority,
                modifier: Box::new(then),
            });
        }
        self
    }

    fn with_transition(child: E, id: impl Into<ElementId>) -> Self {
        Self {
            children: Vec::new(),
            id: id.into(),
            child,
            has_declarative_call: false,
            first_declarative: None,
            extra_declarative: Vec::new(),
            hover_transition: None,
            click_transition: None,
            on_click: None,
            on_hover: None,
            hover_modifier: None,
            click_modifier: None,
        }
    }
}

impl<E: IntoElement + StatefulInteractiveElement + ParentElement + FluentBuilder + Styled + 'static>
    Styled for AnimatedWrapper<E>
{
    #[inline]
    fn style(&mut self) -> &mut gpui::StyleRefinement {
        // Delegate directly to `child.style()` — zero StyleRefinement cloning
        // when wrapping or chaining styles after `.with_transition(...)`.
        self.child.style()
    }
}

impl<E: IntoElement + StatefulInteractiveElement + ParentElement + FluentBuilder + Styled + 'static>
    ParentElement for AnimatedWrapper<E>
{
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}

impl<E: IntoElement + StatefulInteractiveElement + ParentElement + FluentBuilder + Styled + 'static>
    RenderOnce for AnimatedWrapper<E>
{
    fn render(mut self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        set_rem_size(window.rem_size());

        let global_epoch = global_reset_epoch();
        let item_version = item_reset_version();
        let id_ref = &self.id;
        // Keyed directly by `(GlobalElementId, TypeId::of::<Entity<ElementAnimation>>())`
        // inside GPUI's element state table — zero `ElementId::NamedChild` Box
        // allocation per frame and guaranteed distinct from `div().id(...)` and `Presence`.
        let anim_entity = window.use_keyed_state(self.id.clone(), cx, |_, _| {
            let item_epoch = item_reset_epoch(id_ref);
            ElementAnimation::new(global_epoch, item_version, item_epoch)
        });

        // Move `child`'s style out in O(1) — zero clones on the hot path.
        let mut desired = std::mem::take(self.child.style());
        let has_declarative_call = self.has_declarative_call;
        let first_declarative = self.first_declarative;
        let extra_declarative = self.extra_declarative;

        let (resolved_style, needs_next_frame) = anim_entity.update(cx, |anim, _| {
            if anim.global_epoch != global_epoch {
                let item_epoch = item_reset_epoch(id_ref);
                anim.reset(global_epoch, item_version, item_epoch);
            } else if anim.item_reset_version != item_version {
                // Only touches the reset mutex on the single frame after a
                // `reset_transition` call — zero locks on all normal frames.
                anim.item_reset_version = item_version;
                let item_epoch = item_reset_epoch(id_ref);
                if anim.item_epoch != item_epoch {
                    anim.reset(global_epoch, item_version, item_epoch);
                }
            }

            // 1. Advance any active animation in place (zero clones).
            let mut running = anim.advance();

            // Keep `origin` synced with the pre-transition base style (only
            // clones on frame 1 or if the element's base style actually changed).
            if !anim.initialized || desired != *anim.origin {
                anim.origin = Rc::new(desired.clone());
            }

            // 2. Evaluate declarative transitions in place on `desired`.
            let matched_declarative = first_declarative.is_some();
            let mut chosen_spec: Option<(Duration, TransitionKind, AnimationPriority)> = None;

            if let Some(first) = first_declarative {
                if extra_declarative.is_empty() {
                    // Common case (95% of call sites): single declarative
                    // modifier, zero intermediate clones, zero Vec allocation.
                    let next = (first.modifier)(State::from_parts(
                        Some(Rc::clone(&anim.origin)),
                        desired,
                    ));
                    desired = next.to;
                    chosen_spec = Some((first.duration, first.transition, first.priority));
                } else {
                    // Multiple chained declarative modifiers: apply each in
                    // place and prefer the timing of whichever arm mutated style.
                    for decl in std::iter::once(first).chain(extra_declarative) {
                        let prev_mask_probe = desired.clone();
                        let next = (decl.modifier)(State::from_parts(
                            Some(Rc::clone(&anim.origin)),
                            desired,
                        ));
                        desired = next.to;
                        if desired != prev_mask_probe || chosen_spec.is_none() {
                            chosen_spec = Some((decl.duration, decl.transition, decl.priority));
                        }
                    }
                }
            }

            // 3. Reconcile resting target & start/retarget declarative motion.
            if !anim.initialized {
                anim.initialized = true;
                if matched_declarative {
                    anim.resting = if desired == *anim.origin {
                        Rc::clone(&anim.origin)
                    } else {
                        Rc::new(desired.clone())
                    };
                    anim.cur = (*anim.origin).clone();
                    if let Some((dur, trans, prio)) = chosen_spec {
                        if anim.cur != *anim.resting {
                            anim.priority = prio;
                            anim.start_leg((*anim.resting).clone(), dur, trans, None);
                            running = anim.active.is_some();
                        }
                    }
                } else {
                    anim.resting = Rc::clone(&anim.origin);
                    anim.cur = (*anim.origin).clone();
                }
            } else if matched_declarative {
                if desired != *anim.resting {
                    anim.resting = if desired == *anim.origin {
                        Rc::clone(&anim.origin)
                    } else {
                        Rc::new(desired.clone())
                    };
                    if let Some((dur, trans, prio)) = chosen_spec {
                        if !anim.is_hovered && anim.priority <= prio {
                            anim.priority = prio;
                            anim.start_leg((*anim.resting).clone(), dur, trans, None);
                            running = anim.active.is_some();
                        }
                    }
                }
            } else if !has_declarative_call {
                // Hover-only / click-only element: keep `resting` aligned with
                // `origin` (zero clones when steady!).
                if !Rc::ptr_eq(&anim.resting, &anim.origin) && *anim.resting != *anim.origin {
                    anim.resting = Rc::clone(&anim.origin);
                    if anim.active.is_none() && !anim.is_hovered {
                        anim.cur = (*anim.origin).clone();
                    }
                } else if anim.active.is_none() && !anim.is_hovered {
                    anim.resting = Rc::clone(&anim.origin);
                }
            }

            // 4. Compose final style **in place** onto `desired`:
            //    - Idle steady state: `desired` is already exact → ZERO clones!
            //    - Animating / hovered: overlay ONLY the masked fields!
            if let Some(ref leg) = anim.active {
                leg.mask.apply(&anim.cur, &mut desired);
            } else if anim.is_hovered {
                if let Some(ref hover_style) = anim.hover_override {
                    anim.hover_mask.apply(hover_style, &mut desired);
                }
            } else if has_declarative_call && !matched_declarative {
                let held = StyleMask::diff(&desired, &anim.cur);
                held.apply(&anim.cur, &mut desired);
            }

            (desired, running)
        });

        if needs_next_frame {
            window.request_animation_frame();
        }

        // Move the resolved style straight back into `child` — zero `refine()` clone!
        *self.child.style() = resolved_style;
        let mut root = self.child;

        let view_id = window.current_view();

        if self.hover_modifier.is_some() || self.on_hover.is_some() {
            let on_hover_cb = self.on_hover;
            let hover_mod = self.hover_modifier;
            let (hover_dur, hover_trans) = self
                .hover_transition
                .unwrap_or_else(|| (Duration::ZERO, TransitionKind::linear()));
            let anim_for_hover = anim_entity.clone();

            root = root.on_hover(move |hovered, window, cx| {
                if let Some(cb) = &on_hover_cb {
                    cb(hovered, window, cx);
                }

                if let Some(modifier) = &hover_mod {
                    let should_notify = anim_for_hover.update(cx, |anim, _| {
                        anim.advance();
                        anim.is_hovered = *hovered;

                        let origin = Rc::clone(&anim.origin);
                        let next = modifier(
                            hovered,
                            State::from_parts(Some(origin), (*anim.resting).clone()),
                        );
                        let target = next.to;

                        if *hovered {
                            let mask = StyleMask::diff(&anim.resting, &target);
                            if !mask.is_empty() {
                                anim.hover_override = Some(target.clone());
                                anim.hover_mask = mask;
                                anim.priority = AnimationPriority::Medium;
                                anim.start_leg(target, hover_dur, hover_trans.clone(), None);
                                true
                            } else {
                                anim.hover_override = None;
                                anim.hover_mask = StyleMask::NONE;
                                false
                            }
                        } else {
                            anim.hover_override = None;
                            anim.hover_mask = StyleMask::NONE;
                            anim.priority = AnimationPriority::Lowest;
                            if target == *anim.origin {
                                anim.resting = Rc::clone(&anim.origin);
                            }
                            let had_diff = target != anim.cur;
                            anim.start_leg(target, hover_dur, hover_trans.clone(), None);
                            had_diff
                        }
                    });
                    if should_notify {
                        cx.notify(view_id);
                    }
                }
            });
        }

        if self.click_modifier.is_some() || self.on_click.is_some() {
            let on_click_cb = self.on_click;
            let click_mod = self.click_modifier;
            let (click_dur, click_trans) = self
                .click_transition
                .unwrap_or_else(|| (Duration::ZERO, TransitionKind::linear()));
            let anim_for_click = anim_entity;

            root = root.on_click(move |event, window, cx| {
                if let Some(cb) = &on_click_cb {
                    cb(event, window, cx);
                }

                if let Some(modifier) = &click_mod {
                    let should_notify = anim_for_click.update(cx, |anim, _| {
                        anim.advance();
                        let current_base = if anim.is_hovered {
                            anim.hover_override
                                .clone()
                                .unwrap_or_else(|| (*anim.resting).clone())
                        } else {
                            (*anim.resting).clone()
                        };
                        let next = modifier(
                            event,
                            State::from_parts(Some(Rc::clone(&anim.origin)), current_base),
                        );
                        let target = next.to;
                        if target != anim.cur {
                            anim.priority = AnimationPriority::High;
                            anim.start_leg(
                                target,
                                click_dur,
                                click_trans.clone(),
                                Some((click_dur, click_trans.clone())),
                            );
                            true
                        } else {
                            false
                        }
                    });
                    if should_notify {
                        cx.notify(view_id);
                    }
                }
            });
        }

        root.children(self.children)
    }
}

pub trait TransitionExt:
    IntoElement + StatefulInteractiveElement + ParentElement + FluentBuilder + Styled + 'static
{
    fn with_transition(self, id: impl Into<ElementId>) -> AnimatedWrapper<Self> {
        AnimatedWrapper::with_transition(self, id)
    }
}

impl<T: IntoElement + StatefulInteractiveElement + ParentElement + FluentBuilder + Styled + 'static>
    TransitionExt for T
{
}
