//! View settings shared by renders, comparisons and stored reviews. A review
//! keeps the cameras its grades refer to, so the project owns their definition.
use crate::{Error, Result};
use glam::Vec3;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Mode {
    #[default]
    Shaded,
    /// Supersampled presentation with material finishes, soft shadows and ambient occlusion.
    Beauty,
    Clay,
    Wireframe,
    Silhouette,
    Depth,
    Normals,
    Ids,
}

/// Right-handed camera, orthographic by default. Front is viewed from +Z, up is +Y.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct Camera {
    /// Output width in pixels (1..=2048).
    pub width: u32,
    /// Output height in pixels (1..=2048).
    pub height: u32,
    /// Azimuth in degrees, increasing toward +X.
    pub yaw: f32,
    /// Elevation in degrees (-90..=90).
    pub pitch: f32,
    /// Magnification relative to span or automatic framing (0.01..=100).
    pub zoom: f32,
    /// World point at image center in metres. Defaults to projected bounds center.
    pub target: Option<[f32; 3]>,
    /// Vertical span at unit zoom in metres. Defaults to fit with a 12% margin.
    pub span: Option<f32>,
    /// Vertical pinhole field of view at unit zoom in degrees. Omit for parallel rays.
    /// The span is measured at the target plane.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schemars(range(min = 5.0, max = 110.0))]
    pub fov_y_deg: Option<f32>,
    pub mode: Mode,
    /// Beauty pass exposure compensation in stops, from -4 through 4.
    pub exposure_ev: f32,
    /// Nonzero direction from surface to key in camera axes (right, up, toward eye).
    pub key_light: [f32; 3],
    /// In Beauty, receive the key shadow on a virtual horizontal plane at the asset base.
    pub ground_shadow: bool,
    /// Omit the backdrop and ground shadow for Beauty, Shaded and Clay cutouts.
    pub transparent: bool,
}

impl Default for Camera {
    fn default() -> Self {
        Self {
            width: 768,
            height: 768,
            yaw: 0.,
            pitch: 0.,
            zoom: 1.,
            target: None,
            span: None,
            fov_y_deg: None,
            mode: Mode::Shaded,
            exposure_ev: 0.,
            key_light: [-0.49, 0.68, 0.59],
            ground_shadow: false,
            transparent: false,
        }
    }
}

impl Camera {
    /// Check the documented ranges before rendering or storing a view.
    pub fn validate(&self) -> Result<()> {
        if !(1..=2048).contains(&self.width) || !(1..=2048).contains(&self.height) {
            return Err(Error::range("camera width and height must be 1..=2048"));
        }
        if !self.yaw.is_finite()
            || !(-90.0..=90.0).contains(&self.pitch)
            || !(0.01..=100.).contains(&self.zoom)
            || self.span.is_some_and(|s| !s.is_finite() || s <= 0.)
            || self
                .target
                .is_some_and(|t| t.iter().any(|v| !v.is_finite()))
        {
            return Err(Error::range(
                "expected finite yaw and target, pitch in ±90°, zoom in 0.01..=100 and positive finite span",
            ));
        }
        if self.fov_y_deg.is_some_and(|f| !(5.0..=110.).contains(&f)) {
            return Err(
                Error::range("vertical field of view must be in 5..=110 degrees")
                    .with_target("fov_y_deg"),
            );
        }
        if !(-4.0..=4.0).contains(&self.exposure_ev)
            || Vec3::from(self.key_light).try_normalize().is_none()
        {
            return Err(Error::range(
                "expected exposure_ev in [-4,4] and a finite nonzero key_light",
            ));
        }
        Ok(())
    }

    /// Unit vector from the target toward the eye.
    pub fn direction(&self) -> Vec3 {
        let (s, c) = self.yaw.to_radians().sin_cos();
        let (sp, cp) = self.pitch.to_radians().sin_cos();
        Vec3::new(s * cp, sp, c * cp)
    }

    /// Whether two views are at least `degrees` apart.
    pub fn apart_from(&self, other: &Camera, degrees: f32) -> bool {
        self.direction().dot(other.direction()) <= degrees.to_radians().cos() + 1e-6
    }
}
