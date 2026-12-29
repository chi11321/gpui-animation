//! Non-Scaling Directional-Slide Popover Preset Showcase (`preset::popover`).
//!
//! Run with: `cargo run --example popover`
//!
//! Demonstrates `Popover`, `PopoverConfig`, `PopoverSide`, `PopoverAlign`, and
//! `PopoverExt::with_popover`:
//! - Triggers placed near the **top**, **bottom**, **left**, and **right**
//!   edges show automatic side/alignment clamping and directional slide
//!   inversion (slides top-to-bottom when opening below the trigger, and
//!   bottom-to-top when opening above — with zero size scaling).
//! - Live speed switcher (`0.5×` / `1.0×` / `2.0×`) verifies global
//!   `set_time_scale()` integration.
//! - Clicking outside dismisses smoothly via `Presence` exit-before-unmount
//!   with zero manual timers.

use std::time::Duration;

use gpui::{
    App, Bounds, Context, FontWeight, MouseButton, Pixels, Point, Window, WindowBounds,
    WindowOptions, div, prelude::*, px, rgb, rgba, size,
};
use gpui_animation::prelude::*;

#[derive(Clone, Copy, PartialEq, Eq)]
enum ActivePopover {
    TopBelowStart,
    TopBelowEnd,
    BottomAboveCenter,
    BottomAboveEnd,
}

struct PopoverDemo {
    open: bool,
    active: ActivePopover,
    anchor: Option<Point<Pixels>>,
    speed_idx: usize,
}

impl PopoverDemo {
    fn config_for(kind: ActivePopover) -> (&'static str, &'static str, PopoverConfig) {
        match kind {
            ActivePopover::TopBelowStart => (
                "Top-Left · Below / Start",
                "Opens below the trigger and slides top-to-bottom without scaling.",
                PopoverConfig::below(size(px(260.0), px(156.0)))
                    .align(PopoverAlign::Start)
                    .gap_below(px(14.0))
                    .slide_distance(px(12.0))
                    .duration(Duration::from_millis(220)),
            ),
            ActivePopover::TopBelowEnd => (
                "Top-Right · Below / End",
                "Aligns to the right edge and slides top-to-bottom cleanly inside the viewport.",
                PopoverConfig::below(size(px(260.0), px(156.0)))
                    .align(PopoverAlign::End)
                    .align_offset(px(18.0))
                    .gap_below(px(14.0))
                    .slide_distance(px(12.0))
                    .duration(Duration::from_millis(220)),
            ),
            ActivePopover::BottomAboveCenter => (
                "Bottom Bar · Above / Center",
                "Opens above the bottom toolbar and slides bottom-to-top without scaling.",
                PopoverConfig::above(size(px(284.0), px(164.0)))
                    .align(PopoverAlign::Center)
                    .gap_above(px(14.0))
                    .slide_distance(px(12.0))
                    .duration(Duration::from_millis(220)),
            ),
            ActivePopover::BottomAboveEnd => (
                "Bottom-Right · Above / End",
                "Clamps inside right & bottom margins and slides bottom-to-top.",
                PopoverConfig::above(size(px(268.0), px(164.0)))
                    .align(PopoverAlign::End)
                    .align_offset(px(16.0))
                    .gap_above(px(14.0))
                    .slide_distance(px(12.0))
                    .duration(Duration::from_millis(220)),
            ),
        }
    }

    fn trigger_button(
        &self,
        id: &'static str,
        label: &'static str,
        kind: ActivePopover,
        accent: u32,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let is_active = self.open && self.active == kind;
        div()
            .id(id)
            .px_3()
            .h(px(32.0))
            .rounded(px(8.0))
            .bg(if is_active {
                rgb(accent)
            } else {
                rgb(0x161c2a)
            })
            .border_1()
            .border_color(if is_active {
                rgb(accent)
            } else {
                rgb(0x283247)
            })
            .flex()
            .items_center()
            .text_xs()
            .font_weight(FontWeight::MEDIUM)
            .text_color(if is_active {
                rgb(0xffffff)
            } else {
                rgb(0xdbe4f3)
            })
            .cursor_pointer()
            .child(label)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, event: &gpui::MouseDownEvent, _, cx| {
                    cx.stop_propagation();
                    if this.open && this.active == kind {
                        this.open = false;
                    } else {
                        this.active = kind;
                        this.anchor = Some(event.position);
                        this.open = true;
                    }
                    cx.notify();
                }),
            )
    }
}

impl Render for PopoverDemo {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (title, desc, cfg) = Self::config_for(self.active);
        let sample = Popover::new("demo-popover", self.open, self.anchor, cfg).sample(window, cx);
        if !sample.is_mounted() {
            self.anchor = None;
        }

        let speeds: [(&str, f32); 3] = [("0.5×", 0.5), ("1.0×", 1.0), ("2.0×", 2.0)];

        div()
            .id("popover-demo-root")
            .relative()
            .size_full()
            .bg(rgb(0x0b0e14))
            .text_color(rgb(0xf8fafc))
            .flex()
            .flex_col()
            .justify_between()
            .p_5()
            // Top bar with left & right triggers (open below -> slide top-to-bottom)
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .child(self.trigger_button(
                        "top-left-trigger",
                        "Top-Left (Below · Start)",
                        ActivePopover::TopBelowStart,
                        0x2563eb,
                        cx,
                    ))
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap_1p5()
                            .children(speeds.into_iter().enumerate().map(|(idx, (label, scale))| {
                                let active = self.speed_idx == idx;
                                div()
                                    .id(("speed-btn", idx))
                                    .px_2p5()
                                    .h(px(28.0))
                                    .rounded(px(6.0))
                                    .bg(if active { rgb(0x334155) } else { rgb(0x141824) })
                                    .flex()
                                    .items_center()
                                    .text_xs()
                                    .text_color(if active {
                                        rgb(0xf8fafc)
                                    } else {
                                        rgb(0x94a3b8)
                                    })
                                    .cursor_pointer()
                                    .child(label)
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.speed_idx = idx;
                                        gpui_animation::set_time_scale(scale);
                                        cx.notify();
                                    }))
                            })),
                    )
                    .child(self.trigger_button(
                        "top-right-trigger",
                        "Top-Right (Below · End)",
                        ActivePopover::TopBelowEnd,
                        0x7c3aed,
                        cx,
                    )),
            )
            // Center description
            .child(
                div()
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap_2()
                    .child(
                        div()
                            .text_lg()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child("preset::popover Showcase"),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(rgb(0x64748b))
                            .child("Click any edge trigger — the popover keeps full size and slides away from its trigger."),
                    ),
            )
            // Bottom bar with center & right triggers (open above -> slide bottom-to-top)
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .child(div().w(px(140.0)))
                    .child(self.trigger_button(
                        "bottom-center-trigger",
                        "Bottom Toolbar (Above · Center)",
                        ActivePopover::BottomAboveCenter,
                        0x059669,
                        cx,
                    ))
                    .child(self.trigger_button(
                        "bottom-right-trigger",
                        "Bottom-Right (Above · End)",
                        ActivePopover::BottomAboveEnd,
                        0xd97706,
                        cx,
                    )),
            )
            // Click-outside dismiss scrim + floating non-scaling popover
            .when(sample.is_mounted(), |el| {
                let dir_badge = if sample.opens_above {
                    "↑ Slides Bottom → Top"
                } else {
                    "↓ Slides Top → Bottom"
                };
                el.child(
                    div()
                        .id("popover-dismiss-layer")
                        .absolute()
                        .inset_0()
                        .bg(rgba(0x00000000))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _, _, cx| {
                                this.open = false;
                                cx.notify();
                            }),
                        )
                        .child(
                            div()
                                .id("demo-popover-card")
                                .with_popover(sample)
                                .p_4()
                                .rounded(px(12.0))
                                .bg(rgb(0x141926))
                                .border_1()
                                .border_color(rgb(0x2a354d))
                                .shadow_lg()
                                .flex()
                                .flex_col()
                                .justify_between()
                                .on_mouse_down(MouseButton::Left, |_, _, cx| {
                                    cx.stop_propagation();
                                })
                                .child(
                                    div()
                                        .flex()
                                        .flex_col()
                                        .gap_1p5()
                                        .child(
                                            div()
                                                .text_sm()
                                                .font_weight(FontWeight::SEMIBOLD)
                                                .child(title),
                                        )
                                        .child(
                                            div()
                                                .text_xs()
                                                .text_color(rgb(0x94a3b8))
                                                .child(desc),
                                        ),
                                )
                                .child(
                                    div()
                                        .flex()
                                        .flex_row()
                                        .items_center()
                                        .justify_between()
                                        .child(
                                            div()
                                                .px_2()
                                                .py_0p5()
                                                .rounded(px(5.0))
                                                .bg(rgb(0x1d263a))
                                                .text_xs()
                                                .text_color(rgb(0x93c5fd))
                                                .child(dir_badge),
                                        )
                                        .child(
                                            div()
                                                .id("popover-close-btn")
                                                .px_2p5()
                                                .py_1()
                                                .rounded(px(6.0))
                                                .bg(rgb(0x2563eb))
                                                .text_xs()
                                                .font_weight(FontWeight::MEDIUM)
                                                .cursor_pointer()
                                                .child("Close")
                                                .on_click(cx.listener(|this, _, _, cx| {
                                                    this.open = false;
                                                    cx.notify();
                                                })),
                                        ),
                                ),
                        ),
                )
            })
    }
}

fn main() {
    gpui_platform::application().run(|cx: &mut App| {
        let bounds = Bounds::centered(None, size(px(680.0), px(460.0)), cx);
        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                ..Default::default()
            },
            |_, cx| {
                cx.new(|_| PopoverDemo {
                    open: false,
                    active: ActivePopover::TopBelowStart,
                    anchor: None,
                    speed_idx: 1,
                })
            },
        )
        .detach();
    });
}
