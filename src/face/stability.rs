//! Repeat the same measurement under explicit perturbations. A missing
//! family or an unsupported plane stays visible in the denominator.
mod overlay;
mod rim;
use super::{Image, Plane, Request, V, compare::Kind, round1, round3};
use crate::views::Raster;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{collections::BTreeSet, f64::consts::TAU};
use vre_core::{Control, Error, ErrorCode, Result, views::View};

#[derive(Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Check {
    pub measurement: Request,
    #[schemars(length(min = 3, max = 7))]
    pub tolerances: Vec<f64>,
    pub rim_px: Option<Vec<[f64; 2]>>,
    #[schemars(length(min = 1, max = 4))]
    pub features: Vec<Feature>,
}

#[derive(Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Feature {
    pub id: String,
    pub centre: usize,
    pub kind: Kind,
    pub band_r0: [f64; 2],
}

impl Check {
    pub(crate) fn validate(&self, view: &View) -> Result<()> {
        let q = &self.measurement;
        super::validate(view, q)?;
        let n = self.tolerances.len();
        if !(3..=7).contains(&n)
            || !self.tolerances.contains(&q.tolerance)
            || self.tolerances.iter().any(|t| !(2.0..=60.).contains(t))
            || self.tolerances.windows(2).any(|p| p[1] - p[0] < 0.5)
        {
            return Err(Error::range("supply 3..7 increasing tolerances in 2..60, at least 0.5 apart, including the nominal value").with_target("tolerances"));
        }
        let mut ids = BTreeSet::new();
        if !(1..=4).contains(&self.features.len()) {
            return Err(Error::range("supply 1..4 radial features").with_target("features"));
        }
        for f in &self.features {
            let [a, b] = f.band_r0;
            if f.id.trim().is_empty()
                || f.id.len() > 48
                || !ids.insert(&f.id)
                || f.centre > q.centres_px.len()
                || !(0. <= a && a < b && b <= 2.)
            {
                return Err(Error::invalid("check unique ID, centre and radial band")
                    .with_target("features"));
            }
            if matches!(f.kind, Kind::Spots) && q.spot_px.is_none() {
                return Err(
                    Error::precondition("a spot check needs a spot seed").with_target("spot_px")
                );
            }
        }
        if let Some(hints) = &self.rim_px {
            let [l, t, r, b] = view.window_px.map(f64::from);
            if !(12.max(3 * n)..=48).contains(&hints.len())
                || hints.iter().enumerate().any(|(i, &[x, y])| {
                    !(l..r).contains(&x)
                        || !(t..b).contains(&y)
                        || hints[..i]
                            .iter()
                            .any(|&p| V::from(p).distance(V::new(x, y)) < 2.)
                })
            {
                return Err(Error::range(
                    "use 12..48 distinct rim marks in the view, at least three per fold",
                )
                .with_target("rim_px"));
            }
        }
        Ok(())
    }
}

struct Trial {
    plane: Plane,
    evidence: Value,
    supported: bool,
    data: Value,
}

fn trial(
    img: &Image,
    q: &Request,
    points: &super::Seeds,
    rim: Option<&[V]>,
    fold: usize,
    n: usize,
    control: &Control,
) -> Result<Trial> {
    let (plane, evidence, supported) = if let Some(hints) = rim {
        rim::trial(img, hints, fold, n)?
    } else if q.plane == super::PlaneMethod::Rings {
        let (fit, sharp) = super::fit_plane(img, points.seed, q, q.tolerance, control)?;
        // A ring search needs radial edges on at least two circles.
        let rings = sharp
            .as_ref()
            .map_or(0, |s| s.rings.iter().filter(|r| r.2 >= 0.02).count());
        let ok = sharp.is_some() && rings >= 2;
        (
            fit.plane,
            json!({"method":"rings","sharpness":sharp.as_ref().map(|s| round3(s.score)),
                "start_sharpness":sharp.as_ref().map(|s| round3(s.start_score)),"rings":rings,"passed":ok}),
            ok,
        )
    } else {
        let fit = super::fit_colour(img, points.seed, q.tolerance, control)?;
        let spread = fit.spread.map(f64::to_degrees);
        let ok = spread.is_some_and(|d| d <= 3.);
        (
            fit.plane,
            json!({"edge_spread_deg":spread.map(round1),"passed":ok}),
            ok,
        )
    };
    let m = super::measure(img, plane, q, points, control)?;
    Ok(Trial {
        plane,
        evidence,
        supported,
        data: json!({"centres":m.centres,"rings":m.ring_rows,"repeats":m.repeats,"spots":m.spots_json}),
    })
}

fn span(values: impl Iterator<Item = f64>) -> Option<[f64; 2]> {
    values
        .map(|x| [x, x])
        .reduce(|[a, b], [x, y]| [a.min(x), b.max(y)])
}

fn diameter<T>(rows: &[T], distance: impl Fn(&T, &T) -> f64) -> f64 {
    let mut max: f64 = 0.;
    for (i, a) in rows.iter().enumerate() {
        for b in &rows[..i] {
            max = max.max(distance(a, b));
        }
    }
    max
}

fn arc(a: f64, b: f64, period: f64) -> f64 {
    let d = (a - b).rem_euclid(period);
    d.min(period - d)
}

// Respect circular order and one-to-one matching. A gap at 359 degrees
// and one at 1 degree differ by two degrees.
fn rotation_error(a: &[f64], b: &[f64]) -> f64 {
    if a.len() != b.len() {
        return 360.;
    }
    if a.is_empty() {
        return 0.;
    }
    (0..b.len())
        .map(|shift| {
            a.iter()
                .enumerate()
                .map(|(i, &x)| arc(x, b[(i + shift) % b.len()], 360.))
                .fold(0., f64::max)
        })
        .fold(360., f64::min)
}
fn angles(row: &Value, key: &str) -> Vec<f64> {
    let mut a: Vec<_> = row[key]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_f64)
        .collect();
    a.sort_by(f64::total_cmp);
    a
}

fn assess(f: &Feature, trials: &[Option<Trial>], plane_ok: bool) -> Value {
    let mut rows = Vec::new();
    let mut counts = Vec::new();
    let mut observations = Vec::new();
    for trial in trials {
        let Some(t) = trial else {
            counts.push(None);
            observations.push(Value::Null);
            continue;
        };
        let found = f.kind.select(&t.data, f.centre, f.band_r0);
        counts.push(Some(found.len()));
        if let [v] = found.as_slice() {
            rows.push(*v);
            let mut item = json!({});
            for key in [
                "order",
                "seen",
                "phase_deg",
                "radius_r0",
                "brighter",
                "from_r0",
                "to_r0",
            ] {
                if !v[key].is_null() {
                    item[key] = v[key].clone();
                }
            }
            observations.push(item);
        } else {
            observations.push(Value::Null);
        }
    }
    let mut issues = Vec::new();
    let complete = rows.len() == trials.len();
    if !complete {
        issues.push("incomplete_or_ambiguous");
    }
    let mut stats = json!({});
    if let Some([a, b]) = span(rows.iter().filter_map(|v| v["radius_r0"].as_f64())) {
        stats["radius_r0"] = json!([a, b]);
        if b - a > 0.015 + 1e-9 {
            issues.push("radius");
        }
    }
    if rows
        .windows(2)
        .any(|w| w[0]["brighter"] != w[1]["brighter"])
    {
        issues.push("polarity");
    }
    let orders: BTreeSet<_> = rows
        .iter()
        .filter_map(|row| row["order"].as_u64())
        .collect();
    if orders.len() > 1 {
        issues.push("order");
    } else if let Some(&order) = orders.first() {
        let period = 360. / order as f64;
        let phases: Vec<_> = rows
            .iter()
            .filter_map(|v| v["phase_deg"].as_f64())
            .collect();
        let phase = diameter(&phases, |a, b| arc(*a, *b, period));
        stats["phase_span_deg"] = json!(round3(phase));
        if phase > period * 0.1 {
            issues.push("phase");
        }
        if matches!(f.kind, Kind::Spots) {
            for key in ["angles_deg", "missing_deg"] {
                let sets: Vec<_> = rows.iter().map(|v| angles(v, key)).collect();
                if sets.windows(2).any(|s| s[0].len() != s[1].len()) {
                    issues.push(key);
                    continue;
                }
                let err = diameter(&sets, |a, b| rotation_error(a, b));
                stats[format!("{key}_max_shift")] = json!(round3(err));
                if err > period * 0.1 {
                    issues.push(key);
                }
            }
        }
    }
    let mut centre_ok = true;
    if f.centre > 0 {
        let centres: Vec<_> = trials
            .iter()
            .flatten()
            .map(|t| &t.data["centres"][f.centre - 1])
            .collect();
        let shifts: Vec<_> = centres
            .iter()
            .filter_map(|v| {
                Some(V::new(
                    v["refined_px"][0].as_f64()?,
                    v["refined_px"][1].as_f64()?,
                ))
            })
            .collect();
        let movement = diameter(&shifts, |a, b| a.distance(*b));
        stats["centre_span_px"] = json!(round3(movement));
        centre_ok = movement <= 3.
            && centres
                .iter()
                .all(|v| v["orders_used"].as_array().is_some_and(|a| !a.is_empty()));
        if !centre_ok {
            issues.push("centre");
        }
        let heights: Vec<_> = centres
            .iter()
            .filter_map(|v| v["height_r0"].as_f64().map(f64::abs))
            .collect();
        let range = span(heights.iter().copied());
        stats["abs_height_r0"] = json!(range);
        stats["height_repeatable"] = json!(
            plane_ok
                && centre_ok
                && heights.len() == trials.len()
                && range.is_some_and(|[a, b]| b - a <= 0.03 + 1e-9)
        );
    }
    let repeatable = issues.is_empty() && plane_ok && centre_ok;
    if !plane_ok {
        issues.push("plane");
    }
    json!({"feature":f,"candidates":counts,"observations":observations,"matched":rows.len(),
        "repeatable":repeatable,"issues":issues,"variation":stats})
}

pub(crate) fn report(
    raster: &Raster,
    view: &View,
    q: &Check,
    control: &Control,
) -> Result<(Value, Vec<u8>)> {
    control.check()?;
    q.validate(view)?;
    let img = Image::new(raster, view, control)?;
    let points = super::seeds(&img, &q.measurement)?;
    let rim = q.rim_px.as_ref().map(|marks| {
        marks
            .iter()
            .map(|&p| V::from(p) - img.origin)
            .collect::<Vec<_>>()
    });
    let mut trials = Vec::new();
    let mut results = Vec::new();
    let n = q.tolerances.len();
    let mut request = q.measurement.clone();
    for (i, &tolerance) in q.tolerances.iter().enumerate() {
        control.step("check face", i as u64, Some(n as u64))?;
        request.tolerance = tolerance;
        match trial(&img, &request, &points, rim.as_deref(), i, n, control) {
            Ok(t) => {
                let p = t.plane;
                results.push(json!({"tolerance":tolerance,"centre_px":(p.c+img.origin).to_array().map(round3),
                    "tilt_deg":round3(p.tilt().to_degrees()),"radius_px":round3(p.r0),
                    "minor_axis_deg":round3(p.minor().y.atan2(p.minor().x).to_degrees().rem_euclid(180.)),
                    "check":t.evidence}));
                trials.push(Some(t));
            }
            Err(err) if err.code == ErrorCode::Precondition => {
                results.push(json!({"tolerance":tolerance,"error":err}));
                trials.push(None);
            }
            Err(err) => return Err(err),
        }
    }
    let planes: Vec<_> = trials.iter().flatten().map(|t| t.plane).collect();
    let tilt = span(planes.iter().map(|p| p.tilt().to_degrees()));
    // Compare the image of the same unit circle. This also catches a
    // changed axis direction without mistaking a half-turn for a change.
    let drift = diameter(&planes, |a, b| {
        (0..72)
            .map(|k| {
                let u = V::from_angle(TAU * f64::from(k) / 72.);
                a.image(u * a.r0).distance(b.image(u * b.r0))
            })
            .fold(0., f64::max)
    });
    let mut issues = Vec::new();
    if planes.len() != n {
        issues.push("incomplete");
    }
    if trials.iter().flatten().any(|t| !t.supported) {
        issues.push("weak_support");
    }
    if tilt.is_some_and(|[a, b]| b - a > 3.) {
        issues.push("tilt");
    }
    if drift > 3. {
        issues.push("projection");
    }
    let records: Vec<_> = q
        .features
        .iter()
        .map(|f| assess(f, &trials, issues.is_empty()))
        .collect();
    let png = overlay::draw(raster, view, request.max_px, &trials, rim.as_deref())?;
    control.step("checked face", n as u64, Some(n as u64))?;
    Ok((
        json!({"view":view.id,"source":view.source,"window_px":view.window_px,
        "request_sha256":crate::likeness::digest(q)?,
        "method":if rim.is_some(){"rim_folds"}else{"colour_sweep"},
        "trials":results,"plane":{"repeatable":issues.is_empty(),"issues":issues,
            "tilt_deg":tilt.map(|x|x.map(round3)),"projection_span_px":(planes.len()>1).then(||round3(drift))},
        "records":records,"note":"Repeatability under this test only. Heights assume concentricity and parallel projection. Missing spots remain predictions. Trial indices follow tolerances. Rim crosses: green within 2.5 px, amber within 5 px, red above or circled if unsupported."}),
        png,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cyclic_shifts_preserve_identity_across_the_seam() {
        assert_eq!(rotation_error(&[80., 359.], &[1., 80.]), 2.);
        assert_eq!(arc(44., 1., 45.), 2.);
        // One detection cannot serve two positions.
        assert_eq!(rotation_error(&[1., 2., 180.], &[1., 179., 180.]), 177.);
    }
    #[test]
    fn same_count_can_hide_a_different_gap_and_other_centres_never_vote() {
        let f = Feature {
            id: "gems".into(),
            kind: Kind::Spots,
            centre: 0,
            band_r0: [0.2, 0.5],
        };
        let row = |around: &str, gap: f64| {
            Some(Trial {
                plane: Plane {
                    c: V::ZERO,
                    r0: 100.,
                    phi: 0.,
                    q: 0.9,
                },
                supported: true,
                evidence: Value::Null,
                data: json!({"spots":[{"around":around,"order":8,"phase_deg":0.0,"seen":7,
            "radius_r0":0.31,"includes_the_spot":true,"missing_deg":[gap]}]}),
            })
        };
        let result = assess(
            &f,
            &[
                row("face", 359.),
                row("face", 1.),
                row("face", 45.),
                row("centre 1", 30.),
            ],
            true,
        );
        assert_eq!(result["candidates"], json!([1, 1, 1, 0]));
        assert_eq!(result["matched"], 3);
        assert_eq!(result["repeatable"], false);
        assert_eq!(result["variation"]["missing_deg_max_shift"], 46.);
    }
}
