//! Image distances between annotated features. These are diagnostics only.
//! A persistent mismatch can reflect geometry, pose or the annotations.
use super::{Landmark, LensTrial, Point, Residual, points, projected, residuals};
use crate::render::{Camera, View};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use vre_core::{Error, Result, Scene};

#[derive(Debug, Serialize)]
pub struct SpanMeasurement {
    pub landmarks: [String; 2],
    /// Both endpoints were withheld from camera fitting.
    pub check_only: bool,
    pub observed_px: f64,
    pub projected_px: f64,
    /// Projected length minus annotated length.
    pub delta_px: f64,
    /// Inclusive extrema across all tested projections at their fitted poses.
    pub delta_range_px: [f64; 2],
}

pub(super) struct Span {
    names: [String; 2],
    points: [Point; 2],
    check_only: bool,
}

pub(super) fn resolve(
    landmarks: &[Landmark],
    pairs: &[[String; 2]],
    points: &[Point],
) -> Result<Vec<Span>> {
    if pairs.len() > 64 {
        return Err(Error::limit("at most 64 landmark spans").with_target("spans"));
    }
    let mut seen = BTreeSet::new();
    pairs
        .iter()
        .map(|names| {
            let find = |name: &str| {
                landmarks
                    .iter()
                    .position(|p| p.name == name)
                    .ok_or_else(|| Error::not_found("span landmark", name))
            };
            let (a, b) = (find(&names[0])?, find(&names[1])?);
            if a == b || !seen.insert((a.min(b), a.max(b))) {
                return Err(
                    Error::invalid("spans must be unique pairs of distinct landmarks")
                        .with_target("spans"),
                );
            }
            Ok(Span {
                names: names.clone(),
                points: [points[a], points[b]],
                check_only: landmarks[a].check_only && landmarks[b].check_only,
            })
        })
        .collect()
}

impl Span {
    pub(super) fn length(&self, view: &View) -> f64 {
        let [a, b] = self.points.map(|p| projected(view, p));
        a.distance(b)
    }

    pub(super) fn measure(
        &self,
        index: usize,
        view: &View,
        trials: &[LensTrial],
    ) -> SpanMeasurement {
        let [a, b] = self.points;
        let observed_px = a.image.distance(b.image);
        let projected_px = self.length(view);
        let delta_px = projected_px - observed_px;
        let mut delta_range_px = [delta_px; 2];
        for t in trials {
            let d = t.spans_px[index] - observed_px;
            delta_range_px[0] = delta_range_px[0].min(d);
            delta_range_px[1] = delta_range_px[1].max(d);
        }
        SpanMeasurement {
            landmarks: self.names.clone(),
            check_only: self.check_only,
            observed_px,
            projected_px,
            delta_px,
            delta_range_px,
        }
    }
}

/// Carry the annotations through a comparison without re-estimating the camera.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Tracking {
    #[schemars(length(min = 2, max = 64))]
    pub landmarks: Vec<Landmark>,
    #[schemars(length(min = 1, max = 64))]
    pub spans: Vec<[String; 2]>,
    /// Optional maximum increase in absolute error of any span from the baseline.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(range(min = 0.0))]
    pub max_span_increase_px: Option<f64>,
}

#[derive(Serialize)]
pub(crate) struct Tracked {
    pub landmarks: Vec<Residual>,
    pub spans: Vec<SpanMeasurement>,
    pub check_rms_px: Option<f64>,
}

impl Tracking {
    pub(crate) fn validate(&self) -> Result<()> {
        if !(2..=64).contains(&self.landmarks.len())
            || !(1..=64).contains(&self.spans.len())
            || self
                .max_span_increase_px
                .is_some_and(|v| !v.is_finite() || v < 0.)
        {
            return Err(Error::range("tracking needs 2..64 landmarks, 1..64 spans and a finite nonnegative tolerance if supplied").with_target("tracking"));
        }
        Ok(())
    }

    pub(crate) fn measure(
        &self,
        scene: &Scene,
        camera: &Camera,
        owners: &[Option<usize>],
    ) -> Result<Tracked> {
        let view = View::new(scene, camera)?;
        let all = points(scene, camera, &self.landmarks)?;
        let pairs = resolve(&self.landmarks, &self.spans, &all)?;
        let mut visibility = vec![0; scene.parts.len()];
        for &idx in owners.iter().flatten() {
            visibility[idx] += 1;
        }
        let landmarks = residuals(scene, &view, &all, &self.landmarks, &visibility);
        if landmarks.iter().any(|r| !r.error_px.is_finite()) {
            return Err(
                Error::precondition("invalid tracked landmarks, check camera plane")
                    .with_target("camera"),
            );
        }
        let check = landmarks.iter().filter(|r| r.check_only);
        let count = check.clone().count();
        let check_rms_px = (count > 0)
            .then(|| (check.map(|r| r.error_px.powi(2)).sum::<f64>() / count as f64).sqrt());
        let spans = pairs
            .iter()
            .enumerate()
            .map(|(i, s)| s.measure(i, &view, &[]))
            .collect();
        Ok(Tracked {
            landmarks,
            spans,
            check_rms_px,
        })
    }
}
