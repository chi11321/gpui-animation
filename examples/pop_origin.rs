//! Origin-Anchored Pop / Edit Sheet Showcase.
//!
//! Run with: `cargo run --example pop_origin`
//!
//! Click any button or card Edit trigger in any corner of the window: the
//! floating edit sheet emerges directly out of the clicked button, clamps
//! cleanly inside the viewport, and folds right back into that button on close.

use gpui::{
    App, Bounds, Context, FontWeight, Window, WindowBounds, WindowOptions, div, prelude::*, px,
    rgb, rgba, size,
};
use gpui_animation::prelude::*;

const MODAL_ID: &str = "pop-origin-sheet";

struct PopOriginDemo {
    open: bool,
    active_item: &'static str,
}

impl Render for PopOriginDemo {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let open = self.open;
        let items: [&'static str; 4] = [
            "Production Cluster",
            "Staging Gateway",
            "Analytics Replica",
            "Edge Worker",
        ];

        div()
            .id("pop-origin-root")
            .relative()
            .size_full()
            .bg(rgb(0x0b0d12))
            .text_color(rgb(0xf8fafc))
            .flex()
            .flex_col()
            .p_6()
            .gap_6()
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
                                    .child("Origin-Anchored Pop Showcase"),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(rgb(0x64748b))
                                    .child("Click '+ New' or any card's 'Edit' button — the sheet emerges from your click"),
                            ),
                    )
                    .child(
                        div()
                            .id("new-btn")
                            .px_3p5()
                            .h(px(32.0))
                            .rounded(px(8.0))
                            .bg(rgb(0x2563eb))
                            .flex()
                            .items_center()
                            .text_xs()
                            .font_weight(FontWeight::SEMIBOLD)
                            .cursor_pointer()
                            .child("+ New Item")
                            .pop_origin_to(MODAL_ID, PopTarget::Center)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.active_item = "New Item";
                                this.open = true;
                                cx.notify();
                            })),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .flex_wrap()
                    .gap_4()
                    .children(items.into_iter().enumerate().map(|(idx, name)| {
                        div()
                            .w(px(260.0))
                            .p_4()
                            .rounded(px(12.0))
                            .bg(rgb(0x111520))
                            .border_1()
                            .border_color(rgb(0x1e2536))
                            .flex()
                            .flex_row()
                            .items_center()
                            .justify_between()
                            .child(div().text_sm().font_weight(FontWeight::MEDIUM).child(name))
                            .child(
                                div()
                                    .id(("card-edit", idx))
                                    .px_2p5()
                                    .py_1()
                                    .rounded(px(6.0))
                                    .bg(rgb(0x1b2232))
                                    .text_xs()
                                    .text_color(rgb(0x94a3b8))
                                    .cursor_pointer()
                                    .child("Edit")
                                    .pop_origin(MODAL_ID)
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.active_item = name;
                                        this.open = true;
                                        cx.notify();
                                    })),
                            )
                    })),
            )
            .child(
                div()
                    .id("pop-backdrop")
                    .absolute()
                    .inset_0()
                    .bg(rgba(0x00000000))
                    .when(open, |el| {
                        el.occlude().on_click(cx.listener(|this, _, _, cx| {
                            this.open = false;
                            cx.notify();
                        }))
                    })
                    .with_transition("pop-backdrop")
                    .transition_when_else(
                        open,
                        std::time::Duration::from_millis(160),
                        EaseOutCubic,
                        |el| el.bg(rgba(0x00000033)),
                        |el| el.bg(rgba(0x00000000)),
                    ),
            )
            .child(
                div()
                    .id(MODAL_ID)
                    .w(px(300.0))
                    .p_5()
                    .rounded(px(12.0))
                    .bg(rgb(0x141824))
                    .border_1()
                    .border_color(rgb(0x2a3348))
                    .shadow_lg()
                    .flex()
                    .flex_col()
                    .gap_3()
                    .when(open, |el| {
                        el.occlude().on_click(|_, _, cx| cx.stop_propagation())
                    })
                    .with_pop_origin(
                        MODAL_ID,
                        open,
                        window,
                        PopConfig::near_origin(size(px(300.0), px(180.0))),
                    )
                    .child(
                        div()
                            .text_base()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(format!("Edit: {}", self.active_item)),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(rgb(0x94a3b8))
                            .child("Emerged directly from your clicked button with PopOriginExt + with_pop_origin()."),
                    )
                    .child(
                        div()
                            .flex()
                            .justify_end()
                            .child(
                                div()
                                    .id("pop-close-btn")
                                    .px_3()
                                    .py_1p5()
                                    .rounded(px(7.0))
                                    .bg(rgb(0x2563eb))
                                    .text_xs()
                                    .font_weight(FontWeight::MEDIUM)
                                    .cursor_pointer()
                                    .child("Done")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.open = false;
                                        cx.notify();
                                    })),
                            ),
                    ),
            )
    }
}

fn main() {
    gpui_platform::application().run(|cx: &mut App| {
        let bounds = Bounds::centered(None, size(px(640.0), px(460.0)), cx);
        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                ..Default::default()
            },
            |_, cx| {
                cx.new(|_| PopOriginDemo {
                    open: false,
                    active_item: "Production Cluster",
                })
            },
        )
        .detach();
    });
}
