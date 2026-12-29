//! Declarative Directional Slide + Opacity Reveal Preset Showcase (`preset::reveal`).
//!
//! Run with: `cargo run --example reveal`
//!
//! Demonstrates `Reveal` across three common desktop UI patterns:
//! 1. **Floating pane action pill** (`slide_y(-12px)` with asymmetric 320ms
//!    enter / 240ms exit) dropping in from the top-right on hover.
//! 2. **Inline toolbar items** (`.collapse_inline()` + `slide_x(-10px)`)
//!    gliding smoothly into a flex row and collapsing to zero width when hidden.
//! 3. **Bottom toast/status banner** (`slide_y(16px)`) rising from below with
//!    first-VSync entrance latching and automatic unmount once hidden.

use std::time::Duration;

use gpui::{
    App, Bounds, Context, FontWeight, Window, WindowBounds, WindowOptions, div, prelude::*, px,
    rgb, size,
};
use gpui_animation::prelude::*;

struct RevealDemo {
    pane_hovered: bool,
    show_toolbar_extras: bool,
    show_banner: bool,
    speed_idx: usize,
}

impl Render for RevealDemo {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let speeds: [(&str, f32); 3] = [("0.5×", 0.5), ("1.0×", 1.0), ("2.0×", 2.0)];

        div()
            .id("reveal-demo-root")
            .relative()
            .size_full()
            .bg(rgb(0x0b0e14))
            .text_color(rgb(0xf8fafc))
            .flex()
            .flex_col()
            .p_6()
            .gap_5()
            // Header + speed controls
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_0p5()
                            .child(
                                div()
                                    .text_lg()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child("preset::reveal Showcase"),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(rgb(0x64748b))
                                    .child("Zero-boilerplate directional slide + opacity presence with automatic unmount"),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .gap_1p5()
                            .children(speeds.into_iter().enumerate().map(|(idx, (label, scale))| {
                                let active = self.speed_idx == idx;
                                div()
                                    .id(("reveal-speed", idx))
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
                    ),
            )
            // 1. Hoverable pane with top-right floating action pill (`slide_y(-12px)`)
            .child(
                div()
                    .id("hover-pane-card")
                    .relative()
                    .w_full()
                    .h(px(150.0))
                    .p_5()
                    .rounded(px(12.0))
                    .bg(rgb(0x121723))
                    .border_1()
                    .border_color(if self.pane_hovered {
                        rgb(0x3b82f6)
                    } else {
                        rgb(0x1f273a)
                    })
                    .flex()
                    .flex_col()
                    .justify_center()
                    .gap_1()
                    .on_hover(cx.listener(|this, hovered, _, cx| {
                        this.pane_hovered = *hovered;
                        cx.notify();
                    }))
                    .child(
                        div()
                            .text_sm()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child("1. Floating Pane Pill (hover this card)"),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(rgb(0x8b97b0))
                            .child("Uses Reveal::new(...).slide_y(px(-12.0)) with 320ms enter / 240ms exit."),
                    )
                    .child(
                        Reveal::new("pane-floating-pill", self.pane_hovered)
                            .absolute()
                            .top(px(10.0))
                            .right(px(10.0))
                            .slide_y(px(-12.0))
                            .enter(Duration::from_millis(320), EaseOutCubic)
                            .exit(Duration::from_millis(240), EaseOutCubic)
                            .child(
                                div()
                                    .px_2p5()
                                    .h(px(28.0))
                                    .rounded(px(8.0))
                                    .bg(rgb(0x1d263b))
                                    .border_1()
                                    .border_color(rgb(0x334155))
                                    .shadow_md()
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .gap_2()
                                    .text_xs()
                                    .text_color(rgb(0xe2e8f0))
                                    .child("Split")
                                    .child(div().text_color(rgb(0x475569)).child("·"))
                                    .child("Drag")
                                    .child(div().text_color(rgb(0x475569)).child("·"))
                                    .child("Close"),
                            ),
                    ),
            )
            // 2. Inline toolbar with `.collapse_inline()` + `slide_x(-10px)`
            .child(
                div()
                    .w_full()
                    .p_4()
                    .rounded(px(12.0))
                    .bg(rgb(0x121723))
                    .border_1()
                    .border_color(rgb(0x1f273a))
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap_2()
                            .child(
                                div()
                                    .id("toggle-toolbar-btn")
                                    .px_3()
                                    .h(px(30.0))
                                    .rounded(px(7.0))
                                    .bg(rgb(0x2563eb))
                                    .flex()
                                    .items_center()
                                    .text_xs()
                                    .font_weight(FontWeight::MEDIUM)
                                    .cursor_pointer()
                                    .child(if self.show_toolbar_extras {
                                        "Hide Inline Chips"
                                    } else {
                                        "Show Inline Chips"
                                    })
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.show_toolbar_extras = !this.show_toolbar_extras;
                                        cx.notify();
                                    })),
                            )
                            .child(
                                Reveal::new("toolbar-chip-cpu", self.show_toolbar_extras)
                                    .collapse_inline()
                                    .slide_x(px(-10.0))
                                    .enter(Duration::from_millis(240), EaseOutCubic)
                                    .exit(Duration::from_millis(180), EaseOutCubic)
                                    .child(
                                        div()
                                            .px_2p5()
                                            .h(px(28.0))
                                            .rounded(px(7.0))
                                            .bg(rgb(0x1a2234))
                                            .border_1()
                                            .border_color(rgb(0x29354d))
                                            .flex()
                                            .items_center()
                                            .text_xs()
                                            .text_color(rgb(0x38bdf8))
                                            .child("CPU 12%"),
                                    ),
                            )
                            .child(
                                Reveal::new("toolbar-chip-mem", self.show_toolbar_extras)
                                    .collapse_inline()
                                    .slide_x(px(-14.0))
                                    .enter(Duration::from_millis(280), EaseOutCubic)
                                    .exit(Duration::from_millis(180), EaseOutCubic)
                                    .child(
                                        div()
                                            .px_2p5()
                                            .h(px(28.0))
                                            .rounded(px(7.0))
                                            .bg(rgb(0x1a2234))
                                            .border_1()
                                            .border_color(rgb(0x29354d))
                                            .flex()
                                            .items_center()
                                            .text_xs()
                                            .text_color(rgb(0x34d399))
                                            .child("RAM 4.2 GB"),
                                    ),
                            ),
                    )
                    .child(
                        div()
                            .id("toggle-banner-btn")
                            .px_3()
                            .h(px(30.0))
                            .rounded(px(7.0))
                            .bg(rgb(0x1d2538))
                            .border_1()
                            .border_color(rgb(0x2f3b56))
                            .flex()
                            .items_center()
                            .text_xs()
                            .font_weight(FontWeight::MEDIUM)
                            .cursor_pointer()
                            .child(if self.show_banner {
                                "Dismiss Banner"
                            } else {
                                "Show Bottom Banner"
                            })
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.show_banner = !this.show_banner;
                                cx.notify();
                            })),
                    ),
            )
            // 3. Bottom status banner rising from below (`slide_y(16px)`)
            .child(
                Reveal::new("bottom-status-banner", self.show_banner)
                    .absolute()
                    .bottom(px(20.0))
                    .left(px(24.0))
                    .right(px(24.0))
                    .slide_y(px(16.0))
                    .enter(Duration::from_millis(260), EaseOutCubic)
                    .exit(Duration::from_millis(200), EaseOutCubic)
                    .child(
                        div()
                            .w_full()
                            .px_4()
                            .py_3()
                            .rounded(px(10.0))
                            .bg(rgb(0x162235))
                            .border_1()
                            .border_color(rgb(0x2b456d))
                            .shadow_lg()
                            .flex()
                            .flex_row()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(rgb(0xdbeafe))
                                    .child("3. Bottom Status Banner — rises from below with slide_y(px(16.0)) and unmounts cleanly on dismiss."),
                            )
                            .child(
                                div()
                                    .id("banner-ok-btn")
                                    .px_2p5()
                                    .py_1()
                                    .rounded(px(6.0))
                                    .bg(rgb(0x2563eb))
                                    .text_xs()
                                    .cursor_pointer()
                                    .child("OK")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.show_banner = false;
                                        cx.notify();
                                    })),
                            ),
                    ),
            )
    }
}

fn main() {
    gpui_platform::application().run(|cx: &mut App| {
        let bounds = Bounds::centered(None, size(px(660.0), px(420.0)), cx);
        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                ..Default::default()
            },
            |_, cx| {
                cx.new(|_| RevealDemo {
                    pane_hovered: false,
                    show_toolbar_extras: true,
                    show_banner: false,
                    speed_idx: 1,
                })
            },
        )
        .detach();
    });
}
