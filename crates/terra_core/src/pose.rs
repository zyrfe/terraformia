//! A 64-bit look-at pose, and the interpolation used by scripted camera paths.

use glam::{DQuat, DVec3};
use serde::{Deserialize, Serialize};

/// A viewpoint: where the eye is, what it looks at, and which way is up.
///
/// All three are 64-bit. The renderer converts to 32-bit camera-relative values
/// at the last moment (ROADMAP invariant 3).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LookAtPose {
    pub position: DVec3,
    pub target: DVec3,
    #[serde(default = "default_up")]
    pub up: DVec3,
}

fn default_up() -> DVec3 {
    DVec3::Y
}

impl LookAtPose {
    pub fn new(position: DVec3, target: DVec3, up: DVec3) -> Self {
        Self {
            position,
            target,
            up,
        }
    }

    /// Checks that the pose defines a view direction and a usable up vector.
    pub fn validate(&self) -> Result<(), String> {
        let finite = self.position.is_finite() && self.target.is_finite() && self.up.is_finite();
        if !finite {
            return Err("pose has a non-finite component".into());
        }
        let forward = self.target - self.position;
        if forward.length_squared() == 0.0 {
            return Err("pose position and target coincide".into());
        }
        if self.up.length_squared() == 0.0 {
            return Err("pose up vector is zero".into());
        }
        if forward.normalize().cross(self.up.normalize()).length() < 1e-9 {
            return Err("pose up vector is parallel to the view direction".into());
        }
        Ok(())
    }

    /// Linear interpolation of position, target, and up. `t` is clamped to 0..=1.
    ///
    /// The up vector is renormalised. If it passes through zero, the start up is kept.
    pub fn lerp(&self, end: &Self, t: f64) -> Self {
        let t = t.clamp(0.0, 1.0);
        let up = self.up.lerp(end.up, t);
        let up = if up.length_squared() > 0.0 {
            up.normalize()
        } else {
            self.up
        };
        Self {
            position: self.position.lerp(end.position, t),
            target: self.target.lerp(end.target, t),
            up,
        }
    }

    /// The pose rotated rigidly by `angle` radians about the line through `center`
    /// along `axis`. Positive angles turn anticlockwise looking down the axis.
    pub fn orbited(&self, center: DVec3, axis: DVec3, angle: f64) -> Self {
        let rotation = DQuat::from_axis_angle(axis.normalize(), angle);
        Self {
            position: center + rotation * (self.position - center),
            target: center + rotation * (self.target - center),
            up: rotation * self.up,
        }
    }
}

/// Smoothstep easing on 0..=1: zero velocity at both ends.
pub fn smoothstep(t: f64) -> f64 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pose() -> LookAtPose {
        LookAtPose::new(
            DVec3::new(6.0, 4.0, 6.0),
            DVec3::new(0.0, 0.5, 0.0),
            DVec3::Y,
        )
    }

    #[test]
    fn lerp_hits_both_ends_and_clamps() {
        let a = pose();
        let b = LookAtPose::new(DVec3::new(1.0, 1.0, 1.0), DVec3::ZERO, DVec3::Y);
        assert_eq!(a.lerp(&b, 0.0), a);
        assert_eq!(a.lerp(&b, 1.0).position, b.position);
        assert_eq!(a.lerp(&b, 7.0).position, b.position);
        assert_eq!(a.lerp(&b, -1.0).position, a.position);
    }

    #[test]
    fn full_orbit_returns_to_start() {
        let a = pose();
        let center = DVec3::new(0.0, 0.5, 0.0);
        let b = a.orbited(center, DVec3::Y, std::f64::consts::TAU);
        assert!((a.position - b.position).length() < 1e-12);
        assert!((a.target - b.target).length() < 1e-12);
    }

    #[test]
    fn orbit_preserves_distance_to_center_at_planet_scale() {
        // At the largest planet radius, a 64-bit orbit keeps sub-millimetre error.
        let center = DVec3::ZERO;
        let radius = 15_928_000.0;
        let a = LookAtPose::new(DVec3::new(radius, 0.0, 0.0), center, DVec3::Z);
        for step in 0..360 {
            let b = a.orbited(center, DVec3::Z, (step as f64).to_radians());
            assert!((b.position.length() - radius).abs() < 1e-3);
        }
    }

    #[test]
    fn quarter_orbit_about_y_is_anticlockwise() {
        let a = LookAtPose::new(DVec3::X, DVec3::ZERO, DVec3::Y);
        let b = a.orbited(DVec3::ZERO, DVec3::Y, std::f64::consts::FRAC_PI_2);
        assert!((b.position - DVec3::new(0.0, 0.0, -1.0)).length() < 1e-12);
    }

    #[test]
    fn validate_rejects_degenerate_poses() {
        assert!(pose().validate().is_ok());
        let p = DVec3::new(1.0, 2.0, 3.0);
        assert!(LookAtPose::new(p, p, DVec3::Y).validate().is_err());
        assert!(
            LookAtPose::new(DVec3::ZERO, DVec3::Y, DVec3::Y)
                .validate()
                .is_err()
        );
        assert!(
            LookAtPose::new(DVec3::ZERO, DVec3::X, DVec3::ZERO)
                .validate()
                .is_err()
        );
        assert!(
            LookAtPose::new(DVec3::ZERO, DVec3::new(f64::NAN, 0.0, 0.0), DVec3::Y)
                .validate()
                .is_err()
        );
    }

    #[test]
    fn smoothstep_endpoints_and_midpoint() {
        assert_eq!(smoothstep(0.0), 0.0);
        assert_eq!(smoothstep(1.0), 1.0);
        assert_eq!(smoothstep(0.5), 0.5);
        assert_eq!(smoothstep(-3.0), 0.0);
        assert_eq!(smoothstep(4.0), 1.0);
    }

    #[test]
    fn parses_from_ron_with_default_up() {
        let pose: LookAtPose =
            ron::from_str("(position: (1.0, 2.0, 3.0), target: (0.0, 0.0, 0.0))").unwrap();
        assert_eq!(pose.position, DVec3::new(1.0, 2.0, 3.0));
        assert_eq!(pose.up, DVec3::Y);
    }
}
