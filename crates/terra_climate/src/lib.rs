//! Insolation, temperature, and the atmosphere profile.
//!
//! Simulation crate: plain Rust with 64-bit `glam` types, no rendering
//! dependency. Empty until S5.

// The planned dependency shape, declared now so later stages build on it.
// Remove a line once the crate uses that dependency for real.
use glam as _;
use terra_celestial as _;
use terra_core as _;
use terra_terrain as _;
