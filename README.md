# GPUI Animation

`gpui-animation` is a lightweight, VSync-driven declarative animation wrapper for [GPUI](https://github.com/zed-industries/gpui) (`0.3`). It brings CSS-like fluent transitions, analytical damped springs, and mount/unmount presence animations to standard GPUI elements with minimal boilerplate and **zero extra runtime dependencies** beyond `gpui`.

## ✨ Highlights (v0.3)

- **Zero Extra Dependencies**: Built directly on GPUI 0.3 — no `dashmap`, no `smol`, no background polling threads.
- **Window-Scoped & Auto-GC'd**: Per-element state lives in GPUI's `window.use_keyed_state`, so unmounted elements are reclaimed automatically without leaking memory or colliding across windows.
- **VSync Frame Scheduling**: Driven by `window.request_animation_frame()`, locking cleanly to the display refresh rate (60/120/144/240 Hz) and consuming zero CPU while idle.
- **Zero-Clone Hot Path & Style Pass-Through**: Mutates styles in place on idle and active frames; uses a property mask (`StyleMask`) so untargeted styles (dynamic layout updates, live theme switches) always pass through fresh.
- **Analytical Spring Physics**: Built-in `Spring::snappy()`, `Spring::smooth()`, `Spring::bouncy()`, and custom `(stiffness, damping, mass)` springs with physical velocity continuity on mid-flight interruption.
- **Presence Lifecycle**: `Presence` keeps conditionally rendered modals/overlays mounted until their exit animation finishes, then cleanly unmounts them.
- **High-Level Presets**: `preset::pop` for origin-anchored modal/popover morphs, `preset::backdrop` for unified zero-lag under-element glow/shadow layers, and global `set_time_scale()` for live animation speed control.
- **Smart Color & Gradient Interpolation**: Shortest-path HSLA hue interpolation (with achromatic endpoint handling and overshoot clamping) plus `LinearGradient` support.

## 🚀 Getting Started

```toml
[dependencies]
gpui = "0.3"
gpui-animation = "0.3"
```

### Basic Hover & Spring Usage

```rust
use std::time::Duration;
use gpui::*;
use gpui_animation::prelude::*;

fn render_card() -> impl IntoElement {
    div()
        .id("my-card")
        .relative()
        .w(px(240.0))
        .h(px(64.0))
        .rounded(px(12.0))
        .bg(rgb(0x161922))
        .with_transition("my-card")
        .transition_on_hover(
            Duration::from_millis(240),
            Spring::bouncy(),
            |hovered, state| {
                if *hovered {
                    state.bg(rgb(0x212634)).translate_y(px(-4.0))
                } else {
                    state.origin().translate_y(px(0.0))
                }
            },
        )
}
```

### Presence (Exit Before Unmount)

```rust
use std::time::Duration;
use gpui::*;
use gpui_animation::prelude::*;

fn render_modal(open: bool, window: &mut Window, cx: &mut App) -> impl IntoElement {
    let modal = Presence::new("modal", open, Duration::from_millis(220), EaseOutCubic)
        .sample(window, cx);

    div().when(modal.is_mounted(), |el| {
        el.child(div().opacity(modal.progress).child("Animated modal"))
    })
}
```

### Unified Backdrop Glow Layer (`preset::backdrop`)

```rust
use gpui::*;
use gpui_animation::prelude::*;

fn render_card_grid(cards: Vec<Div>) -> impl IntoElement {
    div()
        .flex()
        .flex_wrap()
        .gap_3()
        .children(cards.into_iter().map(|card| {
            card.with_backdrop_draw(|_bounds, _window, _cx| {
                Some(Box::new(|bounds, window, _cx| {
                    window.paint_drop_shadows(bounds, Corners::all(px(10.0)), &[/* ... */]);
                }))
            })
        }))
        .with_backdrop_layer()
}
```

## 🛠 Supported Properties

| Category | Supported Styles |
| -------- | ---------------- |
| **Colors** | Background (`Solid`, `LinearGradient`), Border Color, Text Color, Text Background |
| **Layout** | Size (`w` / `h`), Min/Max Size, Margin, Padding, Gap, Inset (`translate_x` / `translate_y`), Flex |
| **Visual** | Opacity, Corner Radii, Border Widths, Box Shadows (incl. `inset`) |
| **Font** | Font Size, Font Weight |

## 📖 Built-in Transitions

- **Springs** (`gpui_animation::transition::spring`): `Spring::snappy()`, `Spring::smooth()`, `Spring::bouncy()`, `Spring::new(stiffness, damping).mass(m)`
- **Easings** (`gpui_animation::transition::general`): `Linear`, `EaseInQuad`, `EaseOutQuad`, `EaseInOutQuad`, `EaseOutCubic`, `EaseInOutCubic`, `EaseOutQuart`, `EaseOutSine`, `EaseInOutSine`, `EaseInExpo`, `EaseOutExpo`, `Delay::new(duration, inner)`
- **Custom curves**: implement `gpui_animation::transition::Transition` (`calculate(&self, t: f32) -> f32`).

## ⚡ Performance

Designed for high-refresh-rate desktop UIs (60 / 120 / 144 / 240 Hz):

- **Zero-Clone Idle Path**: Steady-state frames move `child.style()` in and out with `std::mem::take` and perform **zero** full `StyleRefinement` clones.
- **In-Place Frame Interpolation (`FastInterpolatable` + `StyleMask`)**: Active animation frames interpolate directly into `cur` without cloning `StyleRefinement`, and a bitmask (`StyleMask`) copies back only the 1–2 fields actually animating while letting static/theme properties pass through untouched.
- **True Zero-Idle & Single-View VSync**: Driven exclusively by GPUI's `window.request_animation_frame()` on the owning view — no background threads, no `smol::Timer` polling, zero CPU usage when idle, and zero unnecessary repaints on other windows.
- **Automatic Memory Reclamation**: Animation state is stored in GPUI's `window.use_keyed_state` and automatically reclaimed when an element unmounts (no unbounded global `DashMap`).
- **O(1) Analytical Springs**: Closed-form damped harmonic oscillator solves position and velocity in constant time at any frame rate, carrying physical momentum seamlessly across mid-flight interruptions.
- **Allocation-Free Gradient Interpolation (`ShadowBackground`)**: Uses `#[repr(C)]` layout to interpolate `Solid` and 2-stop `LinearGradient` fills directly.

## 🎮 Examples

Run any example from the repository root:

```bash
cargo run --example backdrop_glow
cargo run --example pop_origin
cargo run --example synchronized_drawer
cargo run --example spring
cargo run --example presence
cargo run --example button
cargo run --example hover_color
cargo run --example hover_position
cargo run --example translate
```

## 🤝 License

Dual-licensed under `MIT OR Apache-2.0`.
