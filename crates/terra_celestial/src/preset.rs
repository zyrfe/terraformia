//! System presets: data files under `assets/systems/`.
//!
//! S0 records which stars a system has. Orbits, moons, rotation, and axes are
//! added in S4.1, which owns this format.

use serde::{Deserialize, Serialize};
use terra_core::PresetError;

/// The most stars a system may hold (ROADMAP, "Frames, time, and addresses").
pub const MAX_STARS: usize = 4;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SystemPreset {
    pub description: String,
    pub stars: Vec<StarPreset>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StarPreset {
    pub name: String,
    /// Effective surface temperature in kelvin.
    pub temperature_k: f64,
    /// Total radiated power in watts.
    pub luminosity_w: f64,
}

impl SystemPreset {
    /// Parses and validates a preset from RON text.
    pub fn from_ron(text: &str) -> Result<Self, PresetError> {
        let preset: Self =
            ron::from_str(text).map_err(|e| PresetError(format!("system preset: {e}")))?;
        preset.validate()?;
        Ok(preset)
    }

    pub fn validate(&self) -> Result<(), PresetError> {
        if self.stars.is_empty() || self.stars.len() > MAX_STARS {
            return Err(PresetError(format!(
                "a system has 1 to {MAX_STARS} stars, this one has {}",
                self.stars.len()
            )));
        }
        for star in &self.stars {
            let positive = |v: f64| v.is_finite() && v > 0.0;
            if !positive(star.temperature_k) || !positive(star.luminosity_w) {
                return Err(PresetError(format!(
                    "star {:?} needs a positive temperature and luminosity",
                    star.name
                )));
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn star(name: &str) -> StarPreset {
        StarPreset {
            name: name.into(),
            temperature_k: 5772.0,
            luminosity_w: 3.828e26,
        }
    }

    #[test]
    fn star_count_bounds() {
        for (n, ok) in [(0, false), (1, true), (4, true), (5, false)] {
            let p = SystemPreset {
                description: String::new(),
                stars: (0..n).map(|i| star(&format!("s{i}"))).collect(),
            };
            assert_eq!(p.validate().is_ok(), ok, "{n} stars");
        }
    }

    #[test]
    fn rejects_non_positive_star_values() {
        let mut s = star("a");
        s.temperature_k = 0.0;
        let p = SystemPreset {
            description: String::new(),
            stars: vec![s],
        };
        assert!(p.validate().is_err());
    }

    #[test]
    fn shipped_system_presets_are_valid() {
        let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/systems");
        let mut count = 0;
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.extension().is_some_and(|e| e == "ron") {
                let text = std::fs::read_to_string(&path).unwrap();
                SystemPreset::from_ron(&text).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
                count += 1;
            }
        }
        assert!(count > 0, "no system presets found in {dir}");
    }
}
