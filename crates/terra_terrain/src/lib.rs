//! Base terrain function, column model, edit store, sampling and query interface,
//! and persistence.
//!
//! Every system that reads the ground reads it through this crate's single
//! sampling interface (ROADMAP invariant 1). Simulation crate: plain Rust with
//! 64-bit `glam` types, no rendering dependency.
//!
//! Empty until S1.2 (base terrain function) and S3 (deformable terrain).

// The planned dependency shape, declared now so later stages build on it.
// Remove a line once the crate uses that dependency for real.
use glam as _;
use terra_core as _;
