//! The measurement harness: runs a named scenario, records every frame, takes
//! screenshots at marked steps, writes a JSON report, and fails if a budget is
//! exceeded.
//!
//! Run it with `cargo scenario <name>`; see `docs/notes/S0.md`.
//!
//! The scenario, budget, statistics, and report modules are plain Rust and are
//! tested without a window. [`runner`] is the Bevy plugin that plays a scenario in
//! the app.

pub mod budget;
pub mod contention;
pub mod machine;
pub mod memory;
pub mod report;
pub mod runner;
pub mod scenario;
pub mod stats;
pub mod timestamp;
