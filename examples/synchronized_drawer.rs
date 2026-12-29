//! Synchronized Sidebar & Header Spring + Global Time Scale Showcase.
//!
//! Run with: `cargo run --example synchronized_drawer`
//!
//! Demonstrates:
//! - Two sibling layout containers (a collapsible left sidebar and a top tab
//!   strip compensating for window controls) sharing the exact same
//!   `Spring::smooth()` curve so their combined motion stays locked in phase,
//!   even when interrupted mid-flight.
//! - Live `gpui_animation::set_time_scale(...)` switching (`0.25×` slow-motion
//!   through `2.0×` fast) affecting springs and easing curves in lockstep.

use std::time::Duration;

use gpui::{
    App, Bounds, Context, FontWeight, Window, WindowBounds, WindowOptions, div, prelude::*, px,
    rgb, size,
};
use gpui_animation::prelude::*;

struct SynchronizedDrawerDemo {
    is_home: bool,
    speed_idx: usize,
}

impl Render for SynchronizedDrawerDemo {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let is_home = self.is_home;
        let drawer_spring = Spring::smooth();
        let drawer_dur = Duration::from_millis(280);
        let speeds: [(&str, f32); 4] = [
            ("0.25× Slow-Mo", 0.25),
            ("0.5×", 0.5),
            ("1.0×", 1.0),
            ("2.0×", 2.0),
        ];

        div()
            .id("sync-drawer-root")
            .size_full()
            .bg(rgb(0x0b0e14))
            .text_color(rgb(0xf8fafc))
            .flex()
            .flex_row()
            // Left collapsible sidebar: 180px <-> 0px on `Spring::smooth()`.
            .child(
                div()
                    .id("sync-sidebar")
                    .h_full()
                    .flex_shrink_0()
                    .overflow_x_hidden()
                    .w(px(180.0))
                    .with_transition("sync-sidebar")
                    .transition_when_else(
                        is_home,
                        drawer_dur,
                        drawer_spring,
                        |el| el.w(px(180.0)),
                        |el| el.w_0(),
                    )
                    .child(
                        div()
                            .w(px(180.0))
                            .h_full()
                            .bg(rgb(0x111520))
                            .border_r_1()
                            .border_color(rgb(0x1e2536))
                            .p_4()
                            .flex()
                            .flex_col()
                            .gap_2()
                            .child(
                                div()
                                    .text_xs()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(rgb(0x64748b))
                                    .child("WORKSPACE"),
                            )
                            .children(["Sessions", "Tunnels", "Snippets", "History"].into_iter().map(
                                |label| {
                                    div()
                                        .px_2p5()
                                        .py_1p5()
                                        .rounded(px(6.0))
                                        .bg(rgb(0x181e2d))
                                        .text_xs()
                                        .text_color(rgb(0xe2e8f0))
                                        .whitespace_nowrap()
                                        .child(label)
                                },
                            )),
                    ),
            )
            // Main column: top tab bar + content area.
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .flex()
                    .flex_col()
                    // Top bar with synchronized left inset: 8px <-> 80px on
                    // the exact same `Spring::smooth()` curve.
                    .child(
                        div()
                            .relative()
                            .w_full()
                            .h(px(44.0))
                            .bg(rgb(0x0f131c))
                            .border_b_1()
                            .border_color(rgb(0x1e2536))
                            .child(
                                div()
                                    .id("sync-tabbar-strip")
                                    .absolute()
                                    .top_0()
                                    .bottom_0()
                                    .left(px(8.0))
                                    .right(px(8.0))
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .gap_2()
                                    .with_transition("sync-tabbar-strip")
                                    .transition_when_else(
                                        is_home,
                                        drawer_dur,
                                        drawer_spring,
                                        |el| el.left(px(8.0)),
                                        |el| el.left(px(80.0)),
                                    )
                                    .child(
                                        div()
                                            .id("tab-home")
                                            .px_3()
                                            .h(px(30.0))
                                            .rounded(px(6.0))
                                            .bg(if is_home { rgb(0x2563eb) } else { rgb(0x181e2d) })
                                            .flex()
                                            .items_center()
                                            .text_xs()
                                            .font_weight(FontWeight::MEDIUM)
                                            .cursor_pointer()
                                            .child("Home")
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.is_home = true;
                                                cx.notify();
                                            })),
                                    )
                                    .child(
                                        div()
                                            .id("tab-terminal")
                                            .px_3()
                                            .h(px(30.0))
                                            .rounded(px(6.0))
                                            .bg(if !is_home {
                                                rgb(0x2563eb)
                                            } else {
                                                rgb(0x181e2d)
                                            })
                                            .flex()
                                            .items_center()
                                            .text_xs()
                                            .font_weight(FontWeight::MEDIUM)
                                            .cursor_pointer()
                                            .child("Terminal — prod-01")
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.is_home = false;
                                                cx.notify();
                                            })),
                                    ),
                            ),
                    )
                    // Main content area with speed controls.
                    .child(
                        div()
                            .flex_1()
                            .p_6()
                            .flex()
                            .flex_col()
                            .justify_center()
                            .items_center()
                            .gap_4()
                            .child(
                                div()
                                    .text_base()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(if is_home {
                                        "Home View (Sidebar Expanded)"
                                    } else {
                                        "Terminal View (Sidebar Collapsed)"
                                    }),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(rgb(0x94a3b8))
                                    .child("Switch tabs rapidly — sidebar width and tab-strip inset stay locked on the same spring."),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .gap_2()
                                    .children(speeds.into_iter().enumerate().map(
                                        |(idx, (label, scale))| {
                                            let active = self.speed_idx == idx;
                                            div()
                                                .id(("drawer-speed", idx))
                                                .px_3()
                                                .h(px(30.0))
                                                .rounded(px(7.0))
                                                .bg(if active {
                                                    rgb(0x2563eb)
                                                } else {
                                                    rgb(0x161b28)
                                                })
                                                .flex()
                                                .items_center()
                                                .text_xs()
                                                .cursor_pointer()
                                                .child(label)
                                                .on_click(cx.listener(move |this, _, _, cx| {
                                                    this.speed_idx = idx;
                                                    gpui_animation::set_time_scale(scale);
                                                    cx.notify();
                                                }))
                                        },
                                    )),
                            ),
                    ),
            )
    }
}

fn main() {
    gpui_platform::application().run(|cx: &mut App| {
        let bounds = Bounds::centered(None, size(px(680.0), px(400.0)), cx);
        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                ..Default::default()
            },
            |_, cx| {
                cx.new(|_| SynchronizedDrawerDemo {
                    is_home: true,
                    speed_idx: 2,
                })
            },
        )
        .detach();
    });
}
