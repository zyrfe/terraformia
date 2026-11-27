//! Frames, time, 64-bit math helpers, icosahedral addressing, and lattice geometry.
//!
//! This is a simulation crate: plain Rust, deterministic, and testable without a
//! window. Positions are 64-bit (`glam::DVec3`) in the planet's frame. See
//! `docs/ROADMAP.md`, "Frames, time, and addresses".
//!
//! S0 provides only what the measurement harness needs: a 64-bit look-at pose for
//! scripted camera paths, and the world preset format. Frames, time, and
//! addressing arrive in S1.1.

pub mod pose;
pub mod preset;

pub use glam::{DQuat, DVec3};
pub use pose::LookAtPose;
pub use preset::{PresetError, WorldPreset};
