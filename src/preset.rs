//! Built-in high-level motion presets for GPUI 0.3.
//!
//! Presets package common, opinionated desktop UI choreography on top of the
//! core [`crate::animation`] and [`crate::transition`] primitives so apps can
//! opt in with one or two chained calls:
//!
//! - [`backdrop`] — Unified prepaint-collected backdrop layer so card glows
//!   and drop shadows batch cleanly underneath all sibling surfaces with zero
//!   1-frame lag.
//! - [`pop`] — Origin-anchored pop/morph transitions where any interactive
//!   element becomes the launch point for a modal, popover, or edit sheet.
//! - [`popover`] — Non-scaling directional-slide floating popovers driven by
//!   [`crate::presence::Presence`], sliding up when opening above the trigger
//!   and down when opening below.
//! - [`reveal`] — Declarative directional slide + opacity presence wrapper
//!   ([`reveal::Reveal`]) for floating pills, toolbar items, and disclosures.

pub mod backdrop;
pub mod pop;
pub mod popover;
pub mod reveal;
