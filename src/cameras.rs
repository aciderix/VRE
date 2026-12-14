//! Camera hypotheses for reference views and their consistency.
//!
//! Each view states where it looks from: yaw and pitch, as VRE's own
//! cameras. In a parallel projection, the width and height of a subject's
//! silhouette are linear in the three sides of its bounding box. The fit
//! estimates those sides relative to each other, a scale in pixels per
//! unit for each source (one sheet is drawn at one scale) or each view,
//! and where the box's centre falls in each view. A view whose silhouette
//! the others cannot explain is reported as inconsistent: a wrong
//! orientation, another scale, perspective, or a different subject.
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::{Value, json};
use vre_core::views::{Role, Workspace};
use vre_core::{Error, Result};

pub mod bundle;
pub mod refine;
pub(crate) mod track;

/// Arguments of `fit_cameras`.
#[derive(Clone, Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Fit {
    /// Views to fit, 2 to 512. Default: every `fit` view with a camera
    /// hypothesis.
    #[serde(default)]
    pub views: Vec<String>,
    /// `source`: views on one source share a scale, as on one sheet.
    /// `view`: each view has its own. Default `source`.
    #[serde(default)]
    pub scale: Grouping,
    /// Largest residual, as a share of the observed extent, before a view
    /// is reported as inconsistent. 0.001 to 0.2. Default 0.03.
    #[serde(default = "tolerance")]
    #[schemars(range(min = 0.001, max = 0.2))]
    pub tolerance: f64,
    /// Same point in two or more fitted views, keyed by ID in source pixels.
    #[serde(default)]
    pub track_px: std::collections::BTreeMap<String, [f64; 2]>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, serde::Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Grouping {
    #[default]
    Source,
    View,
}

fn tolerance() -> f64 {
    0.03
}

/// One view's evidence: its orientation and the observed extents of the
/// subject in source pixels.
#[derive(Clone, Debug, PartialEq)]
pub struct Observation {
    pub id: String,
    pub group: String,
    pub yaw_deg: f64,
    pub pitch_deg: f64,
    /// `[left, top, right, bottom]` of the silhouette in source pixels.
    pub bounds_px: [f64; 4],
}

impl Observation {
    /// How much each side of the box adds to the projected width and
    /// height: `|right|` and `|up|` of the view, as in the renderer.
    fn weights(&self) -> ([f64; 3], [f64; 3]) {
        let (sy, cy) = self.yaw_deg.to_radians().sin_cos();
        let (sp, cp) = self.pitch_deg.to_radians().sin_cos();
        let right = [cy.abs(), 0., sy.abs()];
        let up = [(sy * sp).abs(), cp.abs(), (cy * sp).abs()];
        (right, up)
    }

    fn extents(&self) -> [f64; 2] {
        [
            self.bounds_px[2] - self.bounds_px[0],
            self.bounds_px[3] - self.bounds_px[1],
        ]
    }
}

fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// One fitted parallel camera.
#[derive(Clone, Debug, PartialEq)]
pub struct Fitted {
    pub id: String,
    pub yaw_deg: f64,
    pub pitch_deg: f64,
    /// Pixels per relative unit.
    pub scale: f64,
    /// Where the box's centre falls, in source pixels.
    pub centre_px: [f64; 2],
}

impl Fitted {
    /// The view's right and up vectors, as in the renderer.
    pub fn axes(&self) -> ([f64; 3], [f64; 3]) {
        let (sy, cy) = self.yaw_deg.to_radians().sin_cos();
        let (sp, cp) = self.pitch_deg.to_radians().sin_cos();
        ([cy, 0., -sy], [-sy * sp, cp, -cy * sp])
    }

    /// A point of the box's frame, in relative units, in source pixels.
    pub fn project(&self, p: [f64; 3]) -> [f64; 2] {
        self.projector()(p)
    }

    /// Cache orientation for projecting many points with this camera.
    pub(crate) fn projector(&self) -> impl Fn([f64; 3]) -> [f64; 2] + '_ {
        let (right, up) = self.axes();
        move |p| {
            [
                self.centre_px[0] + self.scale * dot(right, p),
                self.centre_px[1] - self.scale * dot(up, p),
            ]
        }
    }

    /// The direction from the subject toward the eye.
    pub fn eye(&self) -> [f64; 3] {
        let (sy, cy) = self.yaw_deg.to_radians().sin_cos();
        let (sp, cp) = self.pitch_deg.to_radians().sin_cos();
        [sy * cp, sp, cy * cp]
    }
}

/// The fitted box and scales, and each view's residuals.
#[derive(Debug)]
pub struct Solution {
    /// One camera per view, in the order of the observations.
    pub cameras: Vec<Fitted>,
    /// Width, height and depth, the largest 1. `None` where no view sees it.
    pub sides: [Option<f64>; 3],
    /// Pixels per unit, by group.
    pub scales: Vec<(String, f64)>,
    pub views: Vec<Value>,
    pub inconsistent: Vec<String>,
    pub rms_px: f64,
}

/// Fit the box and the scales to `observations` by alternating least
/// squares: scales given the sides, then sides given the scales.
pub fn solve(observations: &[Observation], tolerance: f64) -> Result<Solution> {
    if observations.len() < 2 {
        return Err(Error::precondition(
            "fitting cameras needs at least two views",
        ));
    }
    let mut groups: Vec<String> = observations.iter().map(|o| o.group.clone()).collect();
    groups.sort();
    groups.dedup();
    let group_of: Vec<usize> = observations
        .iter()
        .map(|o| groups.binary_search(&o.group).unwrap_or(0))
        .collect();
    let rows: Vec<([f64; 3], f64)> = observations
        .iter()
        .flat_map(|o| {
            let (right, up) = o.weights();
            let [w, h] = o.extents();
            [(right, w), (up, h)]
        })
        .collect();
    // Which sides any view sees at all.
    let seen: [bool; 3] = std::array::from_fn(|k| rows.iter().any(|(a, _)| a[k] > 1e-6));
    let mut sides = [1.0f64; 3];
    let mut scales = vec![1.0f64; groups.len()];
    for _ in 0..200 {
        // Scales: closed form per group.
        for (g, scale) in scales.iter_mut().enumerate() {
            let (mut num, mut den) = (0., 0.);
            for (i, row) in rows.iter().enumerate() {
                if group_of[i / 2] == g {
                    let p = dot(row.0, sides);
                    num += p * row.1;
                    den += p * p;
                }
            }
            if den > 0. {
                *scale = num / den;
            }
        }
        // Sides: normal equations over every row, unseen sides held.
        let mut a = [[0.; 3]; 3];
        let mut b = [0.; 3];
        for (i, (weights, observed)) in rows.iter().enumerate() {
            let k = scales[group_of[i / 2]];
            let row = weights.map(|w| w * k);
            for r in 0..3 {
                for c in 0..3 {
                    a[r][c] += row[r] * row[c];
                }
                b[r] += row[r] * observed;
            }
        }
        for k in 0..3 {
            if !seen[k] {
                a[k] = [0.; 3];
                a[k][k] = 1.;
                b[k] = sides[k];
            }
        }
        let Some(next) = solve3(a, b) else { break };
        let change = (0..3)
            .map(|k| (next[k] - sides[k]).abs())
            .fold(0., f64::max);
        sides = next.map(|s| s.max(1e-9));
        if change < 1e-12 {
            break;
        }
    }
    // Gauge: the largest seen side is 1; scales absorb the factor.
    let largest = (0..3)
        .filter(|&k| seen[k])
        .map(|k| sides[k])
        .fold(0., f64::max);
    if largest <= 0. {
        return Err(Error::precondition(
            "the views do not constrain the subject's size",
        ));
    }
    for s in &mut sides {
        *s /= largest;
    }
    for k in &mut scales {
        *k *= largest;
    }
    let mut views = Vec::new();
    let mut cameras = Vec::new();
    let mut inconsistent = Vec::new();
    let mut squares = 0.;
    for (i, o) in observations.iter().enumerate() {
        let k = scales[group_of[i]];
        let (right, up) = o.weights();
        let predicted = [k * dot(right, sides), k * dot(up, sides)];
        let observed = o.extents();
        let residual = [observed[0] - predicted[0], observed[1] - predicted[1]];
        let share = [
            residual[0].abs() / observed[0].max(1.),
            residual[1].abs() / observed[1].max(1.),
        ];
        squares += residual[0].powi(2) + residual[1].powi(2);
        let consistent = share[0] <= tolerance && share[1] <= tolerance;
        if !consistent {
            inconsistent.push(o.id.clone());
        }
        let centre = [
            (o.bounds_px[0] + o.bounds_px[2]) / 2.,
            (o.bounds_px[1] + o.bounds_px[3]) / 2.,
        ];
        cameras.push(Fitted {
            id: o.id.clone(),
            yaw_deg: o.yaw_deg,
            pitch_deg: o.pitch_deg,
            scale: k,
            centre_px: centre,
        });
        views.push(json!({
            "id": o.id, "group": o.group, "yaw_deg": o.yaw_deg, "pitch_deg": o.pitch_deg,
            "projection": "parallel", "scale_px_per_unit": k, "centre_px": centre,
            "observed_px": observed, "predicted_px": predicted, "residual_px": residual,
            "residual_share": share, "consistent": consistent,
        }));
    }
    Ok(Solution {
        cameras,
        sides: std::array::from_fn(|k| seen[k].then_some(sides[k])),
        scales: groups.into_iter().zip(scales).collect(),
        views,
        inconsistent,
        rms_px: (squares / (2 * observations.len()) as f64).sqrt(),
    })
}

/// Solve a 3 × 3 system, or `None` when it is singular.
fn solve3(mut a: [[f64; 3]; 3], mut b: [f64; 3]) -> Option<[f64; 3]> {
    for col in 0..3 {
        let pivot = (col..3).max_by(|&i, &j| a[i][col].abs().total_cmp(&a[j][col].abs()))?;
        if a[pivot][col].abs() < 1e-12 {
            return None;
        }
        a.swap(col, pivot);
        b.swap(col, pivot);
        let top = a[col];
        for row in col + 1..3 {
            let f = a[row][col] / top[col];
            for (value, &above) in a[row].iter_mut().zip(&top) {
                *value -= f * above;
            }
            b[row] -= f * b[col];
        }
    }
    let mut x = [0.; 3];
    for row in (0..3).rev() {
        let tail: f64 = (row + 1..3).map(|k| a[row][k] * x[k]).sum();
        x[row] = (b[row] - tail) / a[row][row];
    }
    Some(x)
}

/// Gather the observations of `fit` from a workspace: each view's camera
/// hypothesis and the bounds of its approved silhouette, or of `measure`
/// when it has none.
pub fn observations(
    workspace: &Workspace,
    fit: &Fit,
    mut measure: impl FnMut(&vre_core::views::View) -> Result<[f64; 4]>,
) -> Result<Vec<Observation>> {
    if !(0.001..=0.2).contains(&fit.tolerance) {
        return Err(Error::range("tolerance must be 0.001 to 0.2").with_target("tolerance"));
    }
    if fit.views.len() > vre_core::views::MAX_VIEWS {
        return Err(Error::limit("at most 512 camera observations").with_target("views"));
    }
    let chosen: Vec<&vre_core::views::View> = if fit.views.is_empty() {
        workspace
            .views
            .iter()
            .filter(|v| v.role == Role::Fit && v.camera.is_some())
            .collect()
    } else {
        fit.views
            .iter()
            .map(|id| workspace.view(id))
            .collect::<Result<_>>()?
    };
    if !(2..=vre_core::views::MAX_VIEWS).contains(&chosen.len()) {
        return Err(Error::precondition(format!(
            "fitting cameras needs 2 to {} views with a camera hypothesis; found {}",
            vre_core::views::MAX_VIEWS,
            chosen.len()
        ))
        .with_hint("set yaw_deg and pitch_deg in each view's camera with views_edit"));
    }
    let mut ids = std::collections::BTreeSet::new();
    for view in &chosen {
        if view.role != Role::Fit {
            return Err(
                Error::precondition("only fit views can determine cameras or geometry")
                    .with_target(&view.id),
            );
        }
        if !ids.insert(&view.id) {
            return Err(Error::invalid("duplicate camera observation").with_target(&view.id));
        }
    }
    chosen
        .into_iter()
        .map(|view| {
            let camera = view.camera.ok_or_else(|| {
                Error::precondition("this view has no camera hypothesis")
                    .with_target(&view.id)
                    .with_hint("set yaw_deg and pitch_deg in the view's camera with views_edit")
            })?;
            let bounds_px = match &view.silhouette {
                Some(outline) => {
                    let points = outline.outer.iter().flatten();
                    let mut b = [
                        f64::INFINITY,
                        f64::INFINITY,
                        f64::NEG_INFINITY,
                        f64::NEG_INFINITY,
                    ];
                    for &[x, y] in points {
                        b = [b[0].min(x), b[1].min(y), b[2].max(x), b[3].max(y)];
                    }
                    b
                }
                None => measure(view)?,
            };
            Ok(Observation {
                id: view.id.clone(),
                group: match fit.scale {
                    Grouping::Source => view.source.clone(),
                    Grouping::View => view.id.clone(),
                },
                yaw_deg: camera.yaw_deg,
                pitch_deg: camera.pitch_deg,
                bounds_px,
            })
        })
        .collect()
}

/// The report of `fit_cameras`.
pub fn report(solution: &Solution) -> Value {
    let [w, h, d] = solution.sides;
    let unobserved: Vec<&str> = ["width", "height", "depth"]
        .into_iter()
        .zip(solution.sides)
        .filter(|(_, s)| s.is_none())
        .map(|(n, _)| n)
        .collect();
    json!({
        "subject": {"width": w, "height": h, "depth": d, "unobserved": unobserved,
            "unit": "relative: the largest side is 1 until a dimension is supplied"},
        "scales": solution.scales.iter().map(|(g, k)| json!({"group": g, "px_per_unit": k})).collect::<Vec<_>>(),
        "views": solution.views,
        "inconsistent": solution.inconsistent,
        "rms_px": solution.rms_px,
        "note": "Parallel projection of the subject's bounding box. A view is inconsistent when the others cannot explain its silhouette: check its orientation, its scale, perspective or the outline.",
    })
}

#[cfg(test)]
mod tests;
