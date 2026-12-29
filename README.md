# GPUI Animation

> A **declarative**, zero-dependency, VSync-driven animation engine for [GPUI](https://github.com/zed-industries/gpui) (`0.3`) — featuring analytical springs, `Presence` lifecycles, `MotionTrack`, and built-in UI presets.

## ✨ Highlights (v0.3)

- **Zero Extra Dependencies**: Built directly on GPUI 0.3 — no `dashmap`, no `smol`, no background polling threads.
- **Window-Scoped & Auto-GC'd**: Per-element state lives in GPUI's `window.use_keyed_state`, so unmounted elements are reclaimed automatically without leaking memory or colliding across windows.
- **VSync Frame Scheduling**: Driven by `window.request_animation_frame()`, locking cleanly to the display refresh rate (60/120/144/240 Hz) and consuming zero CPU while idle.
- **Zero-Clone Hot Path & Style Pass-Through**: Mutates styles in place on idle and active frames; uses a property mask (`StyleMask`) so untargeted styles (dynamic layout updates, live theme switches) always pass through fresh.
- **Analytical Spring Physics**: Built-in `Spring::snappy()`, `Spring::smooth()`, `Spring::bouncy()`, and custom `(stiffness, damping, mass)` springs with physical velocity continuity on mid-flight interruption.
- **Presence Lifecycle**: `Presence` keeps conditionally rendered modals/overlays mounted until their exit animation finishes, then cleanly unmounts them.
- **High-Level Presets**: `preset::pop` for origin-anchored modal/popover morphs, `preset::popover` for non-scaling directional-slide floating popovers, `preset::reveal` for declarative slide+fade disclosures, `preset::backdrop` for unified zero-lag under-element glow/shadow layers, `MotionTrack<N>` for generic animated tracks, and global `set_time_scale()` for live animation speed control.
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

- **Zero-Alloc Transitions & Curves**: All built-in easing curves (`&'static dyn Transition`) and analytical `Spring`s (`Copy`) are stored inline inside `TransitionKind` with **zero `Arc` heap allocations** and zero atomic refcount traffic on every render frame.
- **Zero-Entity `Presence`**: `Presence` stores its tiny state directly in GPUI's `(GlobalElementId, TypeId)` element state slot (`window.with_element_state`) — zero `Entity` creation, zero observer subscriptions, zero `NamedChild` boxing, and zero clock syscalls when idle.
- **Lock-Free Hot Path**: Reset-epoch checks use relaxed `AtomicU64` version counters (`item_reset_version()`), and `preset::pop` uses a lock-free `AtomicUsize` count guard — zero mutex locks on normal frames.
- **Bitmask-Scoped In-Place Interpolation (`StyleMask`)**: Active animation frames iterate only the set bits in `StyleMask` via `trailing_zeros()`, interpolating directly into `cur` without cloning `StyleRefinement` or scanning untouched style fields; `Solid -> Solid` backgrounds stay on GPUI's fast solid-color quad path (1× HSLA lerp instead of downgrading to a `LinearGradient` shader).
- **Pooled Backdrop Layer**: `preset::backdrop` recycles command buffers via a thread-local pool and keeps `BackdropEmitter<F>` generic over the prepaint closure — zero `Rc`, `RefCell`, or closure `Box` allocations per card per frame.
- **True Zero-Idle & Single-View VSync**: Driven exclusively by GPUI's `window.request_animation_frame()` on the owning view — no background threads, no polling timers, zero CPU usage when idle.
- **Single-Pass O(1) Analytical Springs**: Closed-form damped harmonic oscillator solves `(position, velocity, settled)` in a single pass with `sin_cos()` and one `sqrt()`, carrying physical momentum seamlessly across mid-flight interruptions.

## 🎮 Examples

Run any example from the repository root:

```bash
# Built-in presets (one example per preset)
cargo run --example backdrop_glow
cargo run --example pop_origin
cargo run --example popover
cargo run --example reveal

# Core engine & transitions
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
