//! Unified Backdrop Under-Card Glow Showcase.
//!
//! Run with: `cargo run --example backdrop_glow`
//!
//! Demonstrates `preset::backdrop` (`BackdropLayerExt::with_backdrop_layer` +
//! `BackdropDrawExt::with_backdrop_draw`):
//! - Toggle "Unified Backdrop" ON vs OFF in the header to compare unified
//!   under-card glow batching against standard tree-order inline painting
//!   (where an earlier card's glow is occluded by later siblings while a later
//!   card's glow bleeds asymmetrically onto earlier cards).
//! - Hover across any card to see the VSync cursor-following under-card aura
//!   stay strictly underneath every card surface with zero 1-frame lag, even
//!   while scrolling.

use std::time::{Duration, Instant};

use gpui::{
    App, Bounds, BoxShadow, Context, Corners, ElementId, FontWeight, Hsla, Point, Window,
    WindowBounds, WindowOptions, div, point, prelude::*, px, rgb, size,
};
use gpui_animation::prelude::*;

struct CardSpec {
    title: &'static str,
    subtitle: &'static str,
    tag: &'static str,
    accent: u32,
}

const CARDS: &[CardSpec] = &[
    CardSpec {
        title: "Production Cluster",
        subtitle: "us-east-1 • 10.24.0.12:22",
        tag: "SSH",
        accent: 0x3b82f6,
    },
    CardSpec {
        title: "Staging Gateway",
        subtitle: "eu-west-1 • 10.48.2.9:2222",
        tag: "SSH",
        accent: 0x10b981,
    },
    CardSpec {
        title: "Analytics Replica",
        subtitle: "ap-northeast-1 • 10.64.8.5:5432",
        tag: "TUNNEL",
        accent: 0xf59e0b,
    },
    CardSpec {
        title: "Edge Worker",
        subtitle: "global-anycast • 172.16.4.21:22",
        tag: "SSH",
        accent: 0x8b5cf6,
    },
    CardSpec {
        title: "Serial Console",
        subtitle: "/dev/cu.usbserial-0001 • 115200",
        tag: "SERIAL",
        accent: 0xec4899,
    },
    CardSpec {
        title: "Build Runner",
        subtitle: "mac-studio-m2 • 192.168.1.44:22",
        tag: "SSH",
        accent: 0x06b6d4,
    },
];

struct CardGlowState {
    intensity: f32,
    target_pos: Point<f32>,
    cur_pos: Point<f32>,
    bounds: Bounds<gpui::Pixels>,
    last_tick: Instant,
    has_pointer: bool,
    was_animating: bool,
}

impl Default for CardGlowState {
    fn default() -> Self {
        Self {
            intensity: 0.0,
            target_pos: point(0.5, 0.5),
            cur_pos: point(0.5, 0.5),
            bounds: Bounds::default(),
            last_tick: Instant::now(),
            has_pointer: false,
            was_animating: false,
        }
    }
}

impl CardGlowState {
    fn update_pointer(&mut self, window_pos: Point<gpui::Pixels>) -> bool {
        let w = f32::from(self.bounds.size.width);
        let h = f32::from(self.bounds.size.height);
        if w <= 1.0 || h <= 1.0 {
            return false;
        }
        let nx = ((f32::from(window_pos.x - self.bounds.origin.x)) / w).clamp(0.0, 1.0);
        let ny = ((f32::from(window_pos.y - self.bounds.origin.y)) / h).clamp(0.0, 1.0);
        let next = point(nx, ny);
        if !self.has_pointer {
            self.target_pos = next;
            self.cur_pos = next;
            self.has_pointer = true;
            return true;
        }
        let moved = (next.x - self.target_pos.x).abs() > 0.002
            || (next.y - self.target_pos.y).abs() > 0.002;
        if moved {
            self.target_pos = next;
        }
        moved
    }

    fn tick(&mut self, active: bool) -> (f32, Point<f32>, bool) {
        let now = Instant::now();
        let dt = if self.was_animating {
            now.duration_since(self.last_tick)
                .as_secs_f32()
                .clamp(0.0, 0.05)
                * gpui_animation::time_scale()
        } else {
            0.0
        };
        self.last_tick = now;

        const FADE_IN_SECS: f32 = 0.22;
        const FADE_OUT_SECS: f32 = 0.30;

        if active {
            self.intensity = (self.intensity + dt / FADE_IN_SECS).min(1.0);
        } else {
            self.intensity = (self.intensity - dt / FADE_OUT_SECS).max(0.0);
        }

        let target_i = if active { 1.0 } else { 0.0 };
        if self.intensity == 0.0 && !active {
            self.has_pointer = false;
            self.cur_pos = self.target_pos;
            self.was_animating = false;
            return (0.0, self.cur_pos, false);
        }

        if dt > 0.0 {
            let kp = 1.0 - (-dt * 18.0).exp();
            self.cur_pos.x += (self.target_pos.x - self.cur_pos.x) * kp;
            self.cur_pos.y += (self.target_pos.y - self.cur_pos.y) * kp;
            if (self.cur_pos.x - self.target_pos.x).abs() < 0.001 {
                self.cur_pos.x = self.target_pos.x;
            }
            if (self.cur_pos.y - self.target_pos.y).abs() < 0.001 {
                self.cur_pos.y = self.target_pos.y;
            }
        }

        let needs_next = (self.intensity - target_i).abs() > 0.0
            || (self.cur_pos.x - self.target_pos.x).abs() > 0.0
            || (self.cur_pos.y - self.target_pos.y).abs() > 0.0;
        self.was_animating = needs_next;

        let p = self.intensity;
        let eased = p * p * (3.0 - 2.0 * p);
        (eased, self.cur_pos, needs_next)
    }
}

struct BackdropGlowDemo {
    hovered_idx: Option<usize>,
    use_backdrop_layer: bool,
    speed_idx: usize,
}

impl BackdropGlowDemo {
    fn render_card(
        &self,
        idx: usize,
        spec: &'static CardSpec,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let is_hovered = self.hovered_idx == Some(idx);
        let card_id = ElementId::Name(format!("glow-card-{idx}").into());
        let state_key = ElementId::NamedChild(card_id.clone().into(), "__glow".into());
        let glow_state = window.use_keyed_state(state_key, cx, |_, _| CardGlowState::default());

        let mouse_pos = window.mouse_position();
        let (intensity, cur_pos, needs_next) = glow_state.update(cx, |state, _| {
            if is_hovered && !state.has_pointer && state.bounds.contains(&mouse_pos) {
                state.update_pointer(mouse_pos);
            }
            state.tick(is_hovered)
        });
        if needs_next {
            window.request_animation_frame();
        }

        let raw_accent: Hsla = rgb(spec.accent).into();
        let soft_accent = Hsla {
            s: (raw_accent.s * 0.65).min(0.65),
            l: raw_accent.l.clamp(0.50, 0.65),
            ..raw_accent
        };
        let alpha_curve = intensity * intensity;
        let blur_scale = 0.35 + 0.65 * intensity;

        let view_id = window.current_view();
        let glow_state_move = glow_state.clone();
        let glow_state_prepaint = glow_state;
        let entity = cx.entity().downgrade();

        div()
            .id(card_id.clone())
            .relative()
            .w(px(268.0))
            .p_4()
            .rounded(px(10.0))
            .bg(rgb(0x131722))
            .border_1()
            .border_color(rgb(0x22293b))
            .flex()
            .flex_col()
            .gap_2()
            .cursor_pointer()
            .on_mouse_move(move |event, _window, cx| {
                let moved = glow_state_move.update(cx, |s, _| s.update_pointer(event.position));
                if moved {
                    cx.notify(view_id);
                }
            })
            .with_transition(card_id)
            .on_hover(move |hovered, _window, cx| {
                let _ = entity.update(cx, |this, cx| {
                    if *hovered {
                        this.hovered_idx = Some(idx);
                    } else if this.hovered_idx == Some(idx) {
                        this.hovered_idx = None;
                    }
                    cx.notify();
                });
            })
            .transition_when_else(
                is_hovered,
                Duration::from_millis(90),
                EaseInOutCubic,
                |el| el.bg(rgb(0x1a2030)).border_color(rgb(0x36415c)),
                |el| el.bg(rgb(0x131722)).border_color(rgb(0x22293b)),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_sm()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(rgb(0xf8fafc))
                            .child(spec.title),
                    )
                    .child(
                        div()
                            .px_2()
                            .py_0p5()
                            .rounded(px(4.0))
                            .bg(rgb(0x1c2334))
                            .text_xs()
                            .text_color(rgb(spec.accent))
                            .child(spec.tag),
                    ),
            )
            .child(
                div()
                    .text_xs()
                    .text_color(rgb(0x8b97b0))
                    .child(spec.subtitle),
            )
            .with_backdrop_draw(move |bounds, _window, cx| {
                glow_state_prepaint.update(cx, |state, _| {
                    state.bounds = bounds;
                });
                if alpha_curve <= 0.001 {
                    return None;
                }
                Some(Box::new(move |bounds, window, _cx| {
                    let dx = (cur_pos.x - 0.5) * 14.0;
                    let dy = (cur_pos.y - 0.5) * 8.0 + 3.0;
                    window.paint_drop_shadows(
                        bounds,
                        Corners::all(px(10.0)),
                        &[
                            BoxShadow {
                                color: Hsla {
                                    h: 0.0,
                                    s: 0.0,
                                    l: 0.0,
                                    a: 0.30 * intensity,
                                },
                                offset: point(px(0.0), px(4.0 * intensity)),
                                blur_radius: px(16.0 * blur_scale),
                                spread_radius: px(-2.0),
                                inset: false,
                            },
                            BoxShadow {
                                color: Hsla {
                                    a: 0.24 * alpha_curve,
                                    ..soft_accent
                                },
                                offset: point(px(dx), px(dy)),
                                blur_radius: px(24.0 * blur_scale),
                                spread_radius: px(-2.0),
                                inset: false,
                            },
                        ],
                    );

                    let orb_w = px(96.0);
                    let orb_h = px(64.0);
                    let cx_px = bounds.origin.x + bounds.size.width * cur_pos.x;
                    let cy_px = bounds.origin.y + bounds.size.height * cur_pos.y;
                    let orb_bounds = Bounds::new(
                        point(cx_px - orb_w * 0.5, cy_px - orb_h * 0.5),
                        size(orb_w, orb_h),
                    );
                    window.paint_drop_shadows(
                        orb_bounds,
                        Corners::all(px(32.0)),
                        &[BoxShadow {
                            color: Hsla {
                                a: 0.34 * alpha_curve,
                                ..soft_accent
                            },
                            offset: point(px(0.0), px(2.0)),
                            blur_radius: px(28.0 * blur_scale),
                            spread_radius: px(0.0),
                            inset: false,
                        }],
                    );
                }))
            })
    }
}

impl Render for BackdropGlowDemo {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let speeds: [(&str, f32); 3] = [("0.5×", 0.5), ("1.0×", 1.0), ("2.0×", 2.0)];

        let grid = div().flex().flex_row().flex_wrap().gap_3().children(
            CARDS
                .iter()
                .enumerate()
                .map(|(i, spec)| self.render_card(i, spec, window, cx)),
        );

        let body = if self.use_backdrop_layer {
            grid.with_backdrop_layer().into_any_element()
        } else {
            grid.into_any_element()
        };

        div()
            .id("backdrop-glow-root")
            .size_full()
            .bg(rgb(0x0b0e14))
            .text_color(rgb(0xf8fafc))
            .flex()
            .flex_col()
            .p_6()
            .gap_5()
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .gap_4()
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_0p5()
                            .child(
                                div()
                                    .text_lg()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child("Unified Backdrop Glow Showcase"),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(rgb(0x64748b))
                                    .child("Hover across adjacent cards — glows batch underneath all cards symmetrically"),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap_2()
                            .child(
                                div()
                                    .id("toggle-backdrop")
                                    .px_3()
                                    .h(px(30.0))
                                    .rounded(px(7.0))
                                    .bg(if self.use_backdrop_layer {
                                        rgb(0x2563eb)
                                    } else {
                                        rgb(0x1e2536)
                                    })
                                    .flex()
                                    .items_center()
                                    .text_xs()
                                    .font_weight(FontWeight::MEDIUM)
                                    .cursor_pointer()
                                    .child(if self.use_backdrop_layer {
                                        "Backdrop Layer: ON"
                                    } else {
                                        "Backdrop Layer: OFF (Inline)"
                                    })
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.use_backdrop_layer = !this.use_backdrop_layer;
                                        cx.notify();
                                    })),
                            )
                            .children(speeds.into_iter().enumerate().map(|(idx, (label, scale))| {
                                let active = self.speed_idx == idx;
                                div()
                                    .id(("speed-pill", idx))
                                    .px_2p5()
                                    .h(px(30.0))
                                    .rounded(px(7.0))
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
            .child(body)
    }
}

fn main() {
    gpui_platform::application().run(|cx: &mut App| {
        let bounds = Bounds::centered(None, size(px(620.0), px(420.0)), cx);
        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                ..Default::default()
            },
            |_, cx| {
                cx.new(|_| BackdropGlowDemo {
                    hovered_idx: None,
                    use_backdrop_layer: true,
                    speed_idx: 1,
                })
            },
        )
        .detach();
    });
}
