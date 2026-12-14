//! Joint registration of matched reference marks. Work in metres and source
//! pixels. The first camera fixes scale and orientation. The named origin
//! fixes translation. Evaluation tracks are never passed to the optimizer.
use super::Fitted;
use crate::tools::query::{Detail, Page};
use glam::{DMat3, DVec2 as V, DVec3 as P};
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use vre_core::{
    Control, Error, Result,
    views::{Role, Workspace},
};

type Marks = BTreeMap<String, Vec<[f64; 2]>>;

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Request {
    /// Ordered fit views. First fixes orientation and scale.
    #[schemars(length(min = 3, max = 32))]
    pub views: Vec<String>,
    pub px_per_m: f64,
    /// Name of the training mark at world zero.
    pub origin: String,
    /// One source [x,y] per view in order, keyed by landmark.
    pub fit_px: Marks,
    pub check_px: Marks,
    /// Angular half range per yaw and pitch, 0..20 degrees.
    pub search_deg: f64,
    /// Shared inverse distance ceiling in 1/m. 0 for parallel.
    #[serde(default)]
    pub max_inverse_m: f64,
    #[serde(default)]
    pub detail: Detail,
    #[serde(default)]
    pub offset: usize,
    #[serde(default = "limit")]
    pub limit: usize,
}
fn limit() -> usize {
    4
}

impl Request {
    pub(crate) fn validate(&self, ws: &Workspace) -> Result<()> {
        if !(3..=32).contains(&self.views.len())
            || self.views.iter().collect::<BTreeSet<_>>().len() != self.views.len()
        {
            return Err(Error::range("need 3..32 distinct construction views").with_target("views"));
        }
        if !(6..=32).contains(&self.fit_px.len())
            || !(1..=16).contains(&self.check_px.len())
            || !self.fit_px.contains_key(&self.origin)
            || self.check_px.keys().any(|k| self.fit_px.contains_key(k))
        {
            return Err(Error::invalid(
                "use 6..32 fit marks including origin and 1..16 separate checks",
            )
            .with_target("fit_px"));
        }
        if !(4.0..=2.5e6).contains(&self.px_per_m)
            || !(0.0..=20.).contains(&self.search_deg)
            || !(0.0..=1000.).contains(&self.max_inverse_m)
        {
            return Err(Error::range(
                "expected 4..2500000 px/m, 0..20 degrees, 0..1000 inverse metres",
            )
            .with_target("registration"));
        }
        for (i, id) in self.views.iter().enumerate() {
            let v = ws.view(id)?;
            if v.role != Role::Fit || v.camera.is_none() {
                return Err(
                    Error::precondition("registration needs fit views with camera hints")
                        .with_target(id),
                );
            }
            let [l, t, r, b] = v.window_px.map(f64::from);
            for (name, row) in self.fit_px.iter().chain(&self.check_px) {
                vre_core::identifier(name)?;
                if row.len() != self.views.len()
                    || !(l..r).contains(&row[i][0])
                    || !(t..b).contains(&row[i][1])
                {
                    return Err(Error::range(
                        "expected one point in each source window in view order",
                    )
                    .with_target(name));
                }
            }
            let pixels: Vec<_> = self.fit_px.values().map(|row| V::from(row[i])).collect();
            let mean = pixels.iter().sum::<V>() / pixels.len() as f64;
            let (mut xx, mut xy, mut yy) = (0., 0., 0.);
            for d in pixels.iter().map(|p| *p - mean) {
                xx += d.x * d.x;
                xy += d.x * d.y;
                yy += d.y * d.y;
            }
            if xx * yy - xy * xy < 1e-4 * (xx + yy).powi(2) || xx + yy < 16. {
                return Err(Error::precondition(
                    "spread the registration marks across both image axes",
                )
                .with_target(id));
            }
        }
        Ok(())
    }
}

#[derive(Clone)]
pub(crate) struct Camera {
    pub base: Fitted,
    pub inverse_m: f64,
}
impl Camera {
    fn axes(&self) -> [P; 3] {
        let (r, u) = self.base.axes();
        [P::from(r), -P::from(u), P::from(self.base.eye())]
    }
    pub fn ray(&self, p: V) -> (P, P) {
        let [x, y, z] = self.axes();
        let uv = (p - V::from(self.base.centre_px)) / self.base.scale;
        let origin = x * uv.x + y * uv.y;
        (origin, z - origin * self.inverse_m)
    }
    // Shared projective denominator. Keep a margin from the focal plane.
    fn derivatives(&self, p: P) -> Option<(V, [P; 2])> {
        let [x, y, z] = self.axes();
        let d = 1. - self.inverse_m * p.dot(z);
        if d < 0.05 {
            return None;
        }
        let s = self.base.scale / d;
        let uv = V::new(x.dot(p), y.dot(p)) * s;
        let q = z * (self.inverse_m / d);
        Some((
            uv + V::from(self.base.centre_px),
            [s * x + uv.x * q, s * y + uv.y * q],
        ))
    }
    pub fn project(&self, p: P) -> Result<V> {
        self.derivatives(p).map(|a| a.0).ok_or_else(|| {
            Error::precondition("point at or behind focal plane").with_target(&self.base.id)
        })
    }
}

fn outer(a: P) -> DMat3 {
    DMat3::from_cols(a * a.x, a * a.y, a * a.z)
}
fn inverse(m: DMat3) -> Result<DMat3> {
    let d = m.determinant();
    if !d.is_finite() || d <= 1e-14 * m.x_axis.x.max(m.y_axis.y).max(m.z_axis.z).powi(3) {
        return Err(Error::precondition("ill-conditioned triangulation").with_target("views"));
    }
    Ok(m.inverse())
}

/// Intersect measured rays then minimize reprojection error. Return the
/// angular baseline and local RMS position noise for one-pixel iid marks.
pub(crate) fn intersect(
    cameras: &[Camera],
    marks: &[[f64; 2]],
    skip: Option<usize>,
) -> Result<(P, f64, f64)> {
    let pairs = || {
        cameras
            .iter()
            .zip(marks)
            .enumerate()
            .filter(|(i, _)| Some(*i) != skip)
            .map(|(_, p)| p)
    };
    let mut normal = DMat3::ZERO;
    let mut rhs = P::ZERO;
    let mut dirs = Vec::<P>::new();
    let mut cosine = 1_f64;
    for (c, &mark) in pairs() {
        let [x, y, z] = c.axes();
        let d = V::from(mark) - V::from(c.base.centre_px);
        let direction = c.ray(mark.into()).1.normalize();
        for other in &dirs {
            cosine = cosine.min(other.dot(direction).abs());
        }
        dirs.push(direction);
        for (axis, offset) in [(x, d.x), (y, d.y)] {
            let a = axis * c.base.scale + z * (c.inverse_m * offset);
            normal += outer(a);
            rhs += a * offset;
        }
    }
    let angle = cosine.acos().to_degrees();
    if angle < 5. {
        return Err(Error::precondition(
            "need rays separated by at least 5 degrees after withholding any check",
        )
        .with_target("views"));
    }
    let mut p = inverse(normal)? * rhs;
    let mut noise = 0.;
    let cost = |q: P| {
        pairs().try_fold(0., |sum, (c, &m)| {
            Some(sum + c.derivatives(q)?.0.distance_squared(m.into()))
        })
    };
    for _ in 0..10 {
        let mut h = DMat3::ZERO;
        let mut b = P::ZERO;
        let mut current = 0.;
        for (c, &m) in pairs() {
            let (prediction, [dx, dy]) = c.derivatives(p).ok_or_else(|| {
                Error::precondition("invalid triangulated depth").with_target(&c.base.id)
            })?;
            let residual = V::from(m) - prediction;
            current += residual.length_squared();
            h += outer(dx) + outer(dy);
            b += dx * residual.x + dy * residual.y;
        }
        let cov = inverse(h)?;
        noise = (cov.x_axis.x + cov.y_axis.y + cov.z_axis.z).sqrt();
        let step = cov * b;
        if step.length() < 1e-12 {
            break;
        }
        let Some(next) = (0..8)
            .map(|i| p + step * 0.5_f64.powi(i))
            .find(|q| cost(*q).is_some_and(|s| s < current))
        else {
            break;
        };
        p = next;
    }
    Ok((p, angle, noise))
}

#[derive(Clone)]
struct State {
    cameras: Vec<Camera>,
    points: Vec<P>,
}
impl State {
    fn start(ws: &Workspace, r: &Request, tracks: &[&Vec<[f64; 2]>]) -> Result<Self> {
        let mut cameras = Vec::new();
        for (i, id) in r.views.iter().enumerate() {
            let hint = ws
                .view(id)?
                .camera
                .ok_or_else(|| Error::precondition("camera hint required").with_target(id))?;
            cameras.push(Camera {
                base: Fitted {
                    id: id.clone(),
                    yaw_deg: hint.yaw_deg,
                    pitch_deg: hint.pitch_deg,
                    scale: r.px_per_m,
                    centre_px: tracks[0][i],
                },
                inverse_m: 0.,
            });
        }
        let points = tracks
            .iter()
            .map(|row| intersect(&cameras, row, None).map(|p| p.0))
            .collect::<Result<Vec<_>>>()?;
        Ok(Self { cameras, points })
    }
    fn score(&self, tracks: &[&Vec<[f64; 2]>]) -> Option<f64> {
        let mut score = 0.;
        for (&p, row) in self.points.iter().zip(tracks) {
            for (c, &m) in self.cameras.iter().zip(*row) {
                let d = c.derivatives(p)?.0.distance(m.into());
                score += if d <= 3. { d * d } else { 6. * d - 9. };
            }
        }
        Some(score)
    }
}

// Sparse Jacobian rows, dense symmetric normal equations. Point blocks
// precede cameras so eliminating them introduces fill only among cameras.
struct Normal {
    a: Vec<Vec<f64>>,
    b: Vec<f64>,
}
impl Normal {
    fn new(n: usize) -> Self {
        Self {
            a: vec![vec![0.; n]; n],
            b: vec![0.; n],
        }
    }
    fn add(&mut self, terms: &[(usize, V)], e: V) {
        let weight = 3. / e.length().max(3.);
        for &(i, u) in terms {
            self.b[i] += weight * u.dot(e);
            for &(j, v) in terms {
                self.a[i][j] += weight * u.dot(v);
            }
        }
    }
    fn step(mut self, lambda: f64) -> Vec<f64> {
        let n = self.b.len();
        for (i, row) in self.a.iter_mut().enumerate() {
            row[i] += lambda * row[i].max(1e-12);
        }
        for i in 0..n {
            let (leading, rest) = self.a.split_at_mut(i + 1);
            let pivot = &leading[i];
            for (j, row) in rest.iter_mut().enumerate() {
                if row[i] == 0. {
                    continue;
                }
                let ratio = row[i] / pivot[i];
                for (v, &u) in row[i + 1..].iter_mut().zip(&pivot[i + 1..]) {
                    *v -= ratio * u;
                }
                self.b[j + i + 1] -= ratio * self.b[i];
            }
        }
        for i in (0..n).rev() {
            let tail = self.a[i][i + 1..]
                .iter()
                .zip(&self.b[i + 1..])
                .map(|(x, y)| x * y)
                .sum::<f64>();
            self.b[i] = (self.b[i] - tail) / self.a[i][i];
        }
        self.b
    }
}

// Fit offsets, log scale, yaw, pitch and one optional inverse distance.
// Anchor rotation/scale and origin point stay fixed, removing the gauge.
fn optimize(
    state: &mut State,
    seed: &State,
    tracks: &[&Vec<[f64; 2]>],
    angle: f64,
    lens: f64,
    control: &Control,
) -> Result<usize> {
    let offset = 3 * (state.points.len() - 1);
    let last = offset + 5 * state.cameras.len();
    let mut damping = 1e-3;
    let mut accepted = 0;
    for _ in 0..80 {
        control.check()?;
        let mut eq = Normal::new(last + 1);
        for (i, c) in state.cameras.iter().enumerate() {
            let base = offset + 5 * i;
            for (j, (&p, row)) in state.points.iter().zip(tracks).enumerate() {
                let Some((q, [u, v])) = c.derivatives(p) else {
                    return Err(
                        Error::precondition("invalid projected depth").with_target(&c.base.id)
                    );
                };
                let mut terms = vec![(base, V::X), (base + 1, V::Y)];
                if j != 0 {
                    for k in 0..3 {
                        terms.push((3 * (j - 1) + k, V::new(u[k], v[k])));
                    }
                }
                let delta = q - V::from(c.base.centre_px);
                if i != 0 {
                    terms.push((base + 2, delta));
                    if angle > 0. {
                        for k in 0..2 {
                            let mut moved = c.clone();
                            let a = if k == 0 {
                                &mut moved.base.yaw_deg
                            } else {
                                &mut moved.base.pitch_deg
                            };
                            *a += 1e-5;
                            terms.push((base + 3 + k, (moved.project(p)? - q) * 1e5));
                        }
                    }
                }
                if lens > 0. {
                    let z = P::from(c.base.eye()).dot(p);
                    terms.push((last, delta * (z / (1. - c.inverse_m * z))));
                }
                eq.add(&terms, V::from(row[i]) - q);
            }
        }
        let d = eq.step(damping);
        let mut next = state.clone();
        let k = (state.cameras[0].inverse_m + d[last]).clamp(0., lens);
        for (i, c) in next.cameras.iter_mut().enumerate() {
            c.inverse_m = k;
            let v = &d[offset + 5 * i..];
            let h = &seed.cameras[i].base;
            let b = &mut c.base;
            b.centre_px = (V::from(b.centre_px) + V::new(v[0], v[1])).to_array();
            b.scale = (b.scale * v[2].exp()).clamp(h.scale / 4., h.scale * 4.);
            b.yaw_deg = (b.yaw_deg + v[3]).clamp(h.yaw_deg - angle, h.yaw_deg + angle);
            b.pitch_deg = (b.pitch_deg + v[4])
                .clamp(h.pitch_deg - angle, h.pitch_deg + angle)
                .clamp(-90., 90.);
        }
        for (p, step) in next.points.iter_mut().skip(1).zip(d.as_chunks::<3>().0) {
            *p += P::from_slice(step);
        }
        let old = state.score(tracks).unwrap_or(f64::INFINITY);
        if let Some(new) = next.score(tracks)
            && new < old
        {
            *state = next;
            accepted += 1;
            damping = (damping * 0.3).max(1e-9);
            if old - new < 1e-10 * (1. + old) {
                break;
            }
        } else {
            damping *= 8.;
            if damping > 1e8 {
                break;
            }
        }
    }
    Ok(accepted)
}

#[derive(Default)]
struct Errors {
    count: usize,
    sum: f64,
    max: f64,
}
impl Errors {
    fn add(&mut self, e: f64) {
        self.count += 1;
        self.sum += e * e;
        self.max = self.max.max(e);
    }
    fn report(&self) -> Value {
        json!({"count":self.count,"rms_px":(self.sum/self.count as f64).sqrt(),"max_px":self.max})
    }
}

pub(crate) struct Report {
    pub data: Value,
    pub fixed: Vec<[f64; 2]>,
    pub final_px: Vec<[f64; 2]>,
}
fn assessment(
    state: &State,
    train: &[(&String, &Vec<[f64; 2]>)],
    req: &Request,
    predictions: &mut Vec<[f64; 2]>,
    control: &Control,
) -> Result<(Value, Vec<Value>)> {
    let mut fit = Errors::default();
    let mut check = Errors::default();
    let mut rows = Vec::new();
    let mut per_view: Vec<_> = state.cameras.iter().map(|_| Errors::default()).collect();
    for (j, (name, obs)) in train.iter().copied().chain(&req.check_px).enumerate() {
        control.check()?;
        let test = j >= train.len();
        let (point, angle, noise) = intersect(&state.cameras, obs, None)?;
        let mut marks = Vec::new();
        for (i, c) in state.cameras.iter().enumerate() {
            let p = if test {
                intersect(&state.cameras, obs, Some(i))?.0
            } else {
                state.points[j]
            };
            let predicted = c.project(p)?;
            let e = predicted.distance(obs[i].into());
            if test {
                predictions.push(predicted.to_array());
                check.add(e);
                per_view[i].add(e);
            } else {
                fit.add(e);
            }
            marks.push(json!({"view":c.base.id,"observed_px":obs[i],"predicted_px":predicted.to_array(),"error_px":e}));
        }
        rows.push(json!({"name":name,"check_only":test,"marks":marks,"point_m":(if test{point}else{state.points[j]}).to_array(),
            "separation_deg":angle,"noise_m_per_px":noise}));
    }
    let checks: BTreeMap<_, _> = per_view
        .iter()
        .zip(&req.views)
        .map(|(e, id)| (id, e.report()))
        .collect();
    Ok((
        json!({"fit":fit.report(),"check":check.report(),"check_by_view":checks,"inverse_m":state.cameras[0].inverse_m}),
        rows,
    ))
}

pub(crate) fn report(ws: &Workspace, req: &Request, control: &Control) -> Result<Report> {
    req.validate(ws)?;
    let train: Vec<_> = std::iter::once((&req.origin, &req.fit_px[&req.origin]))
        .chain(req.fit_px.iter().filter(|(k, _)| **k != req.origin))
        .collect();
    let tracks: Vec<_> = train.iter().map(|x| x.1).collect();
    let seed = State::start(ws, req, &tracks)?;
    let mut state = seed.clone();
    let mut trials = Vec::new();
    let mut records = Vec::new();
    let mut fixed = Vec::new();
    let mut final_px = Vec::new();
    for (label, a, k) in [
        ("fixed_angles", 0., 0.),
        ("parallel", req.search_deg, 0.),
        ("lens_trial", req.search_deg, req.max_inverse_m),
    ] {
        if (label == "parallel" && a == 0.) || (label == "lens_trial" && k == 0.) {
            continue;
        }
        let steps = optimize(&mut state, &seed, &tracks, a, k, control)?;
        final_px.clear();
        let (mut metrics, rows) = assessment(&state, &train, req, &mut final_px, control)?;
        if fixed.is_empty() {
            fixed.clone_from(&final_px);
        }
        metrics["model"] = json!(label);
        metrics["accepted_steps"] = json!(steps);
        if req.detail != Detail::Full
            && let Some(obj) = metrics.as_object_mut()
        {
            obj.remove("check_by_view");
        }
        trials.push(metrics);
        records = rows;
    }
    let digest = crate::likeness::digest(ws)?;
    let mut bounds = Vec::new();
    let mut drawings = Vec::new();
    for (c, start) in state.cameras.iter().zip(&seed.cameras) {
        let b = &c.base;
        let s = &start.base;
        if req.search_deg > 0.
            && ((b.yaw_deg - s.yaw_deg)
                .abs()
                .max((b.pitch_deg - s.pitch_deg).abs())
                >= req.search_deg - 1e-6)
            || b.scale <= s.scale / 4.
            || b.scale >= s.scale * 4.
        {
            bounds.push(&b.id);
        }
        drawings.push(json!({"view":b.id,"origin_px":b.centre_px,"px_per_m":b.scale,
            "pose":{"view":b.id,"workspace_sha256":digest,"yaw_deg":b.yaw_deg,"pitch_deg":b.pitch_deg,"inverse_m":c.inverse_m}}));
    }
    let mut result = json!({"workspace":ws.id,"revision":ws.revision,"workspace_sha256":digest,"trials":trials,
        "anchor_view":req.views[0],"origin":req.origin,"bounds_hit":bounds,
        "lens_at_ceiling":req.max_inverse_m>0. && state.cameras[0].inverse_m>=req.max_inverse_m-1e-9,
        "note":"Last requested trial returned, never selected by checks. Each check prediction excludes that observation and uses fixed cameras. Scale is supplied. Noise assumes one pixel iid and fixed poses. Full detail returns blueprint drawings without rows."});
    match req.detail {
        Detail::Summary => {}
        Detail::Parts => {
            result["tracks"] = Page {
                offset: req.offset,
                limit: req.limit,
            }
            .apply(records)?
        }
        Detail::Full => {
            result["tracks"] = json!(records);
            result["drawings"] = json!(drawings);
        }
    }
    Ok(Report {
        data: result,
        fixed,
        final_px,
    })
}

#[cfg(test)]
mod tests;
