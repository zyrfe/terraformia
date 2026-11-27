//! System definition, orbits, rotation, ephemeris, and sky and eclipse queries.
//!
//! Simulation crate: plain Rust with 64-bit `glam` types, no rendering
//! dependency. S0 provides only the system preset format, so scenarios can name
//! a system. S4.1 replaces it with the full body hierarchy.

pub mod preset;

pub use preset::{StarPreset, SystemPreset};
