//! The part of GridCraft's `gridcraft_core` crate that the ported functions need: cell values with
//! Excel's coercion rules, error values, arrays and date serials.
//!
//! Origin: https://github.com/storytold/gridcraft, crates/core/src (commit 11a5711).
//! Copyright (c) 2026 ArtCraft Team and the GridCraft contributors.
//! Licensed under MIT OR Apache-2.0; modified for officework (serde removed).

pub mod date;
pub mod parse;
pub mod value;

pub use date::DateSystem;
pub use value::{Array, CellError, Value};
