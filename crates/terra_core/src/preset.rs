//! World presets: data files under `assets/worlds/`.
//!
//! S0 defines the format with the two parameters every world will have, its
//! radius and its seed. S1.2 adds the base terrain parameters and the
//! `moon_min`, `earthlike`, and `max` presets.

use serde::{Deserialize, Serialize};
use std::fmt;

/// Smallest supported planet radius: Moon-sized (ROADMAP R9).
pub const MIN_RADIUS_M: f64 = 1_737_000.0;
/// Largest supported planet radius: 2.5 times Earth's (ROADMAP R9).
pub const MAX_RADIUS_M: f64 = 15_928_000.0;

/// An error reading or validating a preset file.
#[derive(Debug, Clone, PartialEq)]
pub struct PresetError(pub String);

impl fmt::Display for PresetError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for PresetError {}

/// The parameters of a world.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WorldPreset {
    pub description: String,
    /// Mean planet radius in metres.
    pub radius_m: f64,
    /// Seed for everything procedural about the world.
    pub seed: u64,
}

impl WorldPreset {
    /// Parses and validates a preset from RON text.
    pub fn from_ron(text: &str) -> Result<Self, PresetError> {
        let preset: Self =
            ron::from_str(text).map_err(|e| PresetError(format!("world preset: {e}")))?;
        preset.validate()?;
        Ok(preset)
    }

    pub fn validate(&self) -> Result<(), PresetError> {
        if !(MIN_RADIUS_M..=MAX_RADIUS_M).contains(&self.radius_m) {
            return Err(PresetError(format!(
                "world radius {} m is outside the supported range {MIN_RADIUS_M}..={MAX_RADIUS_M} m",
                self.radius_m
            )));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_a_valid_preset() {
        let p =
            WorldPreset::from_ron("(description: \"x\", radius_m: 1737400.0, seed: 7)").unwrap();
        assert_eq!(p.seed, 7);
    }

    #[test]
    fn radius_bounds_are_inclusive_and_enforced() {
        for (radius, ok) in [
            (MIN_RADIUS_M, true),
            (MAX_RADIUS_M, true),
            (MIN_RADIUS_M - 1.0, false),
            (MAX_RADIUS_M + 1.0, false),
            (f64::NAN, false),
        ] {
            let p = WorldPreset {
                description: String::new(),
                radius_m: radius,
                seed: 0,
            };
            assert_eq!(p.validate().is_ok(), ok, "radius {radius}");
        }
    }

    #[test]
    fn rejects_unknown_fields() {
        assert!(
            WorldPreset::from_ron(
                "(description: \"x\", radius_m: 1737400.0, seed: 7, gravity: 1.0)"
            )
            .is_err()
        );
    }

    #[test]
    fn shipped_world_presets_are_valid() {
        let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/worlds");
        let mut count = 0;
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.extension().is_some_and(|e| e == "ron") {
                let text = std::fs::read_to_string(&path).unwrap();
                WorldPreset::from_ron(&text).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
                count += 1;
            }
        }
        assert!(count > 0, "no world presets found in {dir}");
    }
}
