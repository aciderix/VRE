//! Pair the lines, ovals and parallel runs of a reference view with those of
//! the model rendered in the same pixels, and say how each pair differs.
//!
//! Positions are render pixels inside this module and source pixels in its
//! report. A shift is what the model's feature needs to land on the
//! reference's: reference minus model.
use crate::cameras::Fitted;
use crate::features::Detected;
use glam::DVec2 as V;
use serde_json::{Value, json};

/// What the report needs to place and name features.
pub(crate) struct Frame<'a> {
    /// Render pixels per source pixel.
    pub s: f64,
    /// Source pixel of the render's corner.
    pub origin: [f64; 2],
    pub fitted: &'a Fitted,
    /// Metres per relative unit of the fitted box.
    pub unit_m: f64,
    pub names: &'a [String],
    /// Largest shift considered, render pixels.
    pub search: f64,
}

/// A paired or unpaired feature, ranked by how far it is off.
struct Row {
    error: f64,
    value: Value,
    /// Reference and model anchors for the sheet, render pixels.
    anchors: (Option<V>, Option<V>),
}

fn round(x: f64) -> f64 {
    (x * 1000.).round() / 1000.
}

/// Pixel positions and lengths to a tenth of a pixel.
fn px(x: f64) -> f64 {
    (x * 10.).round() / 10.
}

impl Frame<'_> {
    fn source(&self, p: V) -> [f64; 2] {
        [
            px(self.origin[0] + p.x / self.s),
            px(self.origin[1] + p.y / self.s),
        ]
    }

    /// The world move, in metres, of a shift in this view's image plane.
    /// Depth along the view stays unknown.
    fn in_plane(&self, shift: V) -> [f64; 3] {
        let (right, up) = self.fitted.axes();
        let per_px = self.unit_m / self.fitted.scale / self.s;
        std::array::from_fn(|i| {
            round((shift.x * right[i] - shift.y * up[i]) * per_px * 1000.) / 1000.
        })
    }

    fn name(&self, part: Option<usize>) -> Value {
        part.map_or(Value::Null, |i| json!(self.names[i]))
    }
}

/// Greedy assignment by ascending cost.
fn assign(mut candidates: Vec<(f64, usize, usize)>) -> Vec<(usize, usize)> {
    candidates.sort_by(|a, b| a.0.total_cmp(&b.0));
    let (mut left, mut right) = (Vec::new(), Vec::new());
    let mut pairs = Vec::new();
    for (_, i, j) in candidates {
        if !left.contains(&i) && !right.contains(&j) {
            left.push(i);
            right.push(j);
            pairs.push((i, j));
        }
    }
    pairs
}

fn majority(owners: impl Iterator<Item = Option<usize>>) -> Option<usize> {
    let mut count = std::collections::BTreeMap::new();
    for o in owners.flatten() {
        *count.entry(o).or_insert(0usize) += 1;
    }
    count
        .into_iter()
        .max_by_key(|&(i, n)| (n, std::cmp::Reverse(i)))
        .map(|(i, _)| i)
}

/// The report for one view and the anchors to draw, at most `limit` rows
/// per list.
pub(crate) fn pair(
    reference: &Detected,
    model: &Detected,
    frame: &Frame,
    owner_of: &dyn Fn(V, V) -> Option<usize>,
    (limit, unpaired_limit): (usize, usize),
) -> (Value, Vec<(V, Option<V>)>) {
    let mean = |a: V| (a.x + a.y) / 2.;
    let oval_owner = |o: &crate::features::Oval| {
        majority((0..12).map(|k| {
            let p = o.at(k as f64 / 12.);
            owner_of(p, (p - o.center).normalize_or_zero())
        }))
    };
    let line_owner = |a: V, b: V| {
        let n = (b - a).normalize_or_zero().perp();
        majority((1..6).map(|k| owner_of(a.lerp(b, k as f64 / 6.), n)))
    };

    // Ovals: near centres, comparable sizes and the same shape. A rim and
    // the outline of the rim with its shadow can sit a few pixels apart, so
    // shape decides between them.
    let ratio = |a: V| a.min_element() / a.max_element().max(1e-9);
    let mut candidates = Vec::new();
    for (i, r) in reference.ovals.iter().enumerate() {
        for (j, m) in model.ovals.iter().enumerate() {
            let (rr, mr) = (mean(r.axes), mean(m.axes));
            let d = r.center.distance(m.center);
            let shape = (ratio(r.axes) - ratio(m.axes)).abs();
            if d > (0.35 * rr).max(frame.search)
                || !(0.6..=1.67).contains(&(rr / mr))
                || shape > 0.25
            {
                continue;
            }
            let mut cost = d + (rr - mr).abs() + 3. * rr * shape;
            if ratio(r.axes) < 0.9 && ratio(m.axes) < 0.9 {
                cost += rr * (r.angle - m.angle).sin().abs();
            }
            candidates.push((cost, i, j));
        }
    }
    let oval_pairs = assign(candidates);
    let mut rows = Vec::new();
    for &(i, j) in &oval_pairs {
        let (r, m) = (&reference.ovals[i], &model.ovals[j]);
        let shift = r.center - m.center;
        let (rr, mr) = (mean(r.axes), mean(m.axes));
        rows.push(Row {
            error: (shift.length() + (rr - mr).abs()) / frame.s,
            value: json!({
                "kind": "oval", "part": frame.name(oval_owner(m)),
                "reference": {"centre_px": frame.source(r.center), "radii_px": (r.axes / frame.s).to_array().map(px)},
                "model": {"centre_px": frame.source(m.center), "radii_px": (m.axes / frame.s).to_array().map(px)},
                "shift_px": (shift / frame.s).to_array().map(px),
                "radius_ratio": round(rr / mr),
                "move_m": frame.in_plane(shift),
            }),
            anchors: (Some(r.center), Some(m.center)),
        });
    }

    // Lines: parallel within 8 degrees, close, overlapping by half the
    // shorter one.
    let take = 160;
    let mut candidates = Vec::new();
    for (i, r) in reference.lines.iter().take(take).enumerate() {
        let dr = (r.b - r.a).normalize_or_zero();
        for (j, m) in model.lines.iter().take(take).enumerate() {
            let dm = (m.b - m.a).normalize_or_zero();
            let cos = dr.dot(dm).abs();
            if cos < 8f64.to_radians().cos() {
                continue;
            }
            let offset = (m.mid() - r.a).dot(dr.perp());
            if offset.abs() > frame.search {
                continue;
            }
            let (p, q) = ((m.a - r.a).dot(dr), (m.b - r.a).dot(dr));
            let overlap = r.length().min(p.max(q)) - p.min(q).max(0.);
            if overlap < 0.5 * r.length().min(m.length()) {
                continue;
            }
            let cost = offset.abs() + 0.05 * (r.length() - m.length()).abs() + 20. * (1. - cos);
            candidates.push((cost, i, j));
        }
    }
    let line_pairs = assign(candidates);
    for &(i, j) in &line_pairs {
        let (r, m) = (&reference.lines[i], &model.lines[j]);
        let n = (r.b - r.a).normalize_or_zero().perp();
        let shift = -n * (m.mid() - r.a).dot(n);
        let angle = (r.b - r.a).angle_to(m.b - m.a).to_degrees();
        let angle = (angle + 90.).rem_euclid(180.) - 90.;
        rows.push(Row {
            error: shift.length() / frame.s,
            value: json!({
                "kind": "line", "part": frame.name(line_owner(m.a, m.b)),
                "reference": {"ends_px": [frame.source(r.a), frame.source(r.b)]},
                "model": {"ends_px": [frame.source(m.a), frame.source(m.b)]},
                "shift_px": (shift / frame.s).to_array().map(px),
                "angle_deg": round(-angle),
                "length_ratio": round(r.length() / m.length()),
                "move_m": frame.in_plane(shift),
            }),
            anchors: (Some(r.mid()), Some(m.mid())),
        });
    }

    // Parallel runs: same direction, neighbouring regions.
    let direction = |d: &Detected, run: &crate::features::Repeat| {
        let s = &d.lines[run.members[0]];
        (s.b - s.a).normalize_or_zero()
    };
    let centre = |d: &Detected, run: &crate::features::Repeat| {
        run.members
            .iter()
            .fold(V::ZERO, |a, &k| a + d.lines[k].mid())
            / run.members.len() as f64
    };
    let mut candidates = Vec::new();
    for (i, r) in reference.runs.iter().enumerate() {
        for (j, m) in model.runs.iter().enumerate() {
            let cos = direction(reference, r).dot(direction(model, m)).abs();
            let d = centre(reference, r).distance(centre(model, m));
            if cos >= 8f64.to_radians().cos() && d <= 4. * frame.search {
                candidates.push((d, i, j));
            }
        }
    }
    let run_pairs = assign(candidates);
    for &(i, j) in &run_pairs {
        let (r, m) = (&reference.runs[i], &model.runs[j]);
        let members = &model.runs[j].members;
        let part = majority(
            members
                .iter()
                .map(|&k| line_owner(model.lines[k].a, model.lines[k].b)),
        );
        let shift = centre(reference, r) - centre(model, m);
        rows.push(Row {
            error: (r.pitch - m.pitch).abs() * r.members.len() as f64 / frame.s,
            value: json!({
                "kind": "run", "part": frame.name(part),
                "reference": {"pitch_px": px(r.pitch / frame.s), "count": r.members.len(), "centre_px": frame.source(centre(reference, r))},
                "model": {"pitch_px": px(m.pitch / frame.s), "count": m.members.len(), "centre_px": frame.source(centre(model, m))},
                "pitch_ratio": round(r.pitch / m.pitch),
                "count_difference": r.members.len() as i64 - m.members.len() as i64,
                "shift_px": (shift / frame.s).to_array().map(px),
            }),
            anchors: (Some(centre(reference, r)), Some(centre(model, m))),
        });
    }
    rows.sort_by(|a, b| b.error.total_cmp(&a.error));

    // What one image shows and the other lacks, largest first.
    let unpaired = |d: &Detected,
                    paired_ovals: Vec<usize>,
                    paired_lines: Vec<usize>,
                    model: bool| {
        let mut out = Vec::new();
        for (i, o) in d.ovals.iter().enumerate() {
            if !paired_ovals.contains(&i) {
                let part = if model {
                    frame.name(oval_owner(o))
                } else {
                    Value::Null
                };
                out.push(Row {
                    error: mean(o.axes) / frame.s,
                    value: json!({"kind": "oval", "centre_px": frame.source(o.center), "radii_px": (o.axes / frame.s).to_array().map(px), "part": part}),
                    anchors: if model { (None, Some(o.center)) } else { (Some(o.center), None) },
                });
            }
        }
        for (i, l) in d.lines.iter().take(take).enumerate() {
            if !paired_lines.contains(&i) && l.length() >= 2. * frame.search {
                let part = if model {
                    frame.name(line_owner(l.a, l.b))
                } else {
                    Value::Null
                };
                out.push(Row {
                    error: l.length() / frame.s / 4.,
                    value: json!({"kind": "line", "ends_px": [frame.source(l.a), frame.source(l.b)], "length_px": px(l.length() / frame.s), "part": part}),
                    anchors: if model { (None, Some(l.mid())) } else { (Some(l.mid()), None) },
                });
            }
        }
        out.sort_by(|a, b| b.error.total_cmp(&a.error));
        out
    };
    let missing = unpaired(
        reference,
        oval_pairs.iter().map(|p| p.0).collect(),
        line_pairs.iter().map(|p| p.0).collect(),
        false,
    );
    let extra = unpaired(
        model,
        oval_pairs.iter().map(|p| p.1).collect(),
        line_pairs.iter().map(|p| p.1).collect(),
        true,
    );
    let counted = reference.ovals.len() + reference.lines.len().min(take);
    let paired = oval_pairs.len() + line_pairs.len();
    let mut marks = Vec::new();
    for row in rows.iter().take(limit) {
        if let (Some(r), m) = row.anchors {
            marks.push((r, m));
        }
    }
    let data = json!({
        "reference": {"ovals": reference.ovals.len(), "lines": reference.lines.len(), "runs": reference.runs.len()},
        "model": {"ovals": model.ovals.len(), "lines": model.lines.len(), "runs": model.runs.len()},
        "paired": {"ovals": oval_pairs.len(), "lines": line_pairs.len(), "runs": run_pairs.len()},
        "reference_paired_share": round(paired as f64 / counted.max(1) as f64),
        "pairs": rows.iter().take(limit).map(|r| r.value.clone()).collect::<Vec<_>>(),
        "missing": missing.iter().take(unpaired_limit).map(|r| r.value.clone()).collect::<Vec<_>>(),
        "extra": extra.iter().take(unpaired_limit).map(|r| r.value.clone()).collect::<Vec<_>>(),
    });
    (data, marks)
}
