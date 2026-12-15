//! Cross-check local shape on separate per-frame inverse depth maps.
//! Contrast polarity is evidence for tracking only, never the relief sign.
use super::*;

#[derive(Deserialize)]
struct Track {
    frame: usize,
    offset_px: [f32; 2],
    matched: bool,
    observed: usize,
    tested: usize,
    contrast: f32,
}
#[derive(Deserialize)]
struct Line {
    id: String,
    part: String,
    polarity: String,
    radius_px: f32,
    pixels: Vec<[f32; 2]>,
    xyz: Vec<[f32; 3]>,
    views: Vec<Track>,
}

#[derive(Deserialize)]
struct Alignment {
    frame: usize,
    raw_min: f32,
    raw_max: f32,
    fit: Fit,
}
#[derive(Deserialize)]
struct Fit {
    scale: f32,
    usable: bool,
}

fn prediction(parent: &Path, view: &View, anchor: Option<&Value>) -> Result<(Vec<f32>, Value)> {
    let dir = parent.join(format!("frame-{:06}", view.frame));
    let image_path = dir.join("neural.png");
    let path = dir.join("alignment.json");
    require(path.metadata()?.len() < 65536, "large depth fit")?;
    let prediction_hash = digest(&image_path)?;
    let hash = digest(&path)?;
    if let Some(doc) = anchor {
        require(
            doc["alignment_sha256"] == hash && doc["neural_sha256"] == prediction_hash,
            "reference prediction changed",
        )?;
    }
    let a: Alignment = serde_json::from_slice(&fs::read(path)?)?;
    let k = (a.raw_max - a.raw_min) * a.fit.scale * view.cam.scale / 65534.;
    require(
        a.frame == view.frame && k.is_finite() && (!a.fit.usable || k > 0.),
        "invalid depth fit",
    )?;
    let values = if a.fit.usable {
        image(&image_path, [view.w, view.h], 2)?
            .as_chunks::<2>()
            .0
            .iter()
            .map(|&code| {
                let v = u16::from_be_bytes(code);
                if v == 0 { f32::NAN } else { (v - 1) as f32 * k }
            })
            .collect()
    } else {
        vec![]
    };
    Ok((
        values,
        json!({"frame":view.frame,"source":digest(&dir.join("source.png"))?,"depth":digest(&dir.join("depth.png"))?,"neural_sha256":prediction_hash,"alignment_sha256":hash,"usable":a.fit.usable}),
    ))
}

#[derive(Clone, Copy, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
enum Vote {
    Raised,
    Groove,
    Flat,
    Mixed,
    Missing,
}
#[derive(Serialize)]
struct Profile {
    frame: usize,
    matched: bool,
    samples: usize,
    median_px: Option<f32>,
    mad_px: Option<f32>,
    vote: Vote,
}
fn median(data: &mut [f32]) -> f32 {
    data.sort_unstable_by(f32::total_cmp);
    (data[(data.len() - 1) / 2] + data[data.len() / 2]) * 0.5
}

fn cross_section([left, a, mid, b, right]: [f32; 5]) -> Option<f32> {
    // Fourth difference cancels position, slope and quadratic curvature.
    let near = mid - 0.5 * (a + b);
    let far = mid - 0.5 * (left + right);
    let residual = (4. * near - far) / 3.;
    (residual.is_finite()
        && residual.abs() <= 4.
        && near.abs() <= 5.
        && far.abs() <= 10.
        && (left - right).abs() < 24.)
        .then_some(residual)
}

fn profile(line: &Line, v: &View, cam: Camera, map: &[f32], track: Option<&Track>) -> Profile {
    let mut heights = vec![];
    let offset = track.map_or(Vec2::ZERO, |t| t.offset_px.into());
    let matched = track.is_none_or(|t| t.matched);
    let cos = cam.eye.dot(v.cam.eye);
    if !map.is_empty() {
        for (i, &p) in line.xyz.iter().enumerate() {
            let a = Vec2::from(line.pixels[i.saturating_sub(1)]);
            let b = Vec2::from(line.pixels[(i + 1).min(line.pixels.len() - 1)]);
            let tangent = (b - a).normalize_or_zero();
            let world = cam.right * tangent.x - cam.up * tangent.y;
            let t = Vec2::new(world.dot(v.cam.right), -world.dot(v.cam.up));
            if t.length() < 0.45 {
                continue;
            }
            let n = t.perp() * (line.radius_px * cos / t.length_squared());
            let point = Vec3::from(p);
            let uv = v.cam.project(point) + offset;
            let Some(k) = v.index(uv) else { continue };
            if (v.z[k] - v.cam.depth(point)).abs() > 0.03 {
                continue;
            }
            let values = [-2., -1., 0., 1., 2.]
                .map(|d| sample(v, uv + n * d, |j| map[j]).unwrap_or(f32::NAN));
            if let Some(h) = cross_section(values) {
                heights.push(h * cos);
            }
        }
    }
    let count = heights.len();
    let mut result = Profile {
        frame: v.frame,
        matched,
        samples: count,
        median_px: None,
        mad_px: None,
        vote: Vote::Missing,
    };
    if count < 5 || count * 2 < line.xyz.len() {
        return result;
    }
    let center = median(&mut heights);
    let positive = heights.iter().filter(|&&d| d >= 0.05).count();
    let negative = heights.iter().filter(|&&d| d <= -0.05).count();
    for x in &mut heights {
        *x = (*x - center).abs();
    }
    let mad = median(&mut heights);
    result.median_px = Some(center);
    result.mad_px = Some(mad);
    result.vote = if center >= 0.08 && positive * 5 >= count * 3 && center >= mad {
        Vote::Raised
    } else if center <= -0.08 && negative * 5 >= count * 3 && -center >= mad {
        Vote::Groove
    } else if center.abs() <= 0.05 && mad <= 0.06 {
        Vote::Flat
    } else {
        Vote::Mixed
    };
    result
}

#[derive(Serialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
enum Kind {
    Raised,
    Groove,
    FlatContrast,
    VariableAppearance,
    Conflict,
    Uncertain,
}

fn decide(profiles: &[Profile], tracks: &[Track]) -> Kind {
    let reference = profiles[0].vote;
    let votes = |vote| {
        profiles[1..]
            .iter()
            .filter(|p| p.matched && p.vote == vote)
            .count()
    };
    let (a, b, f) = (votes(Vote::Raised), votes(Vote::Groove), votes(Vote::Flat));
    let aligned = tracks.iter().filter(|t| t.matched).count();
    if (a > 0 || reference == Vote::Raised) && (b > 0 || reference == Vote::Groove) {
        return Kind::Conflict;
    }
    if a >= 2 && reference == Vote::Raised && a * 2 > aligned {
        return Kind::Raised;
    }
    if b >= 2 && reference == Vote::Groove && b * 2 > aligned {
        return Kind::Groove;
    }
    if f >= 2 && reference == Vote::Flat && a + b == 0 && f * 2 > aligned {
        return Kind::FlatContrast;
    }
    let fades = tracks
        .iter()
        .filter(|t| t.tested >= 3 && t.observed * 4 >= t.tested * 3 && t.contrast < 4.)
        .count();
    if aligned == 0 && fades >= 2 {
        return Kind::VariableAppearance;
    }
    Kind::Uncertain
}

fn validate(line: &Line, idx: usize, views: &[View], parts: &[u8], owner: u8) -> Result<()> {
    let v = &views[0];
    require(
        line.id == key(idx)
            && matches!(line.polarity.as_str(), "bright" | "dark")
            && (1.2..=16.).contains(&line.radius_px)
            && (5..=128).contains(&line.pixels.len())
            && line.xyz.len() == line.pixels.len()
            && line.views.len() + 1 == views.len(),
        "invalid line geometry",
    )?;
    for (p, q) in line.pixels.iter().zip(&line.xyz) {
        let xy = Vec2::from(*p);
        let point = Vec3::from(*q);
        require(
            point.is_finite()
                && point.abs().max_element() <= 4.
                && v.cam.project(point).distance(xy) < 0.02
                && v.index(xy).is_some_and(|i| parts[i] == owner),
            "trace outside source part",
        )?;
    }
    for (track, target) in line.views.iter().zip(&views[1..]) {
        let [x, y] = track.offset_px;
        require(
            track.frame == target.frame
                && x.abs() <= 6.
                && y.abs() <= 2.
                && track.observed <= track.tested
                && track.tested == line.pixels.len() / 2
                && track.contrast.is_finite(),
            "invalid trace correspondence",
        )?;
    }
    Ok(())
}

pub fn interpret(
    parent: &Path,
    assembly: &Path,
    traces: &Path,
    out: &Path,
    cancel: &AtomicBool,
) -> Result<Value> {
    transaction(out, cancel, |dir| {
        let trace = checked(traces)?;
        let doc = open(assembly)?;
        let project = open_project(parent)?;
        require(
            trace["summary"]["operation"] == "trace.v1"
                && trace["assembly_sha256"] == digest(&assembly.join("assembly.json"))?
                && trace["project_sha256"] == digest(&parent.join("project.json"))?
                && doc["history"][0]["parent_project_sha256"] == trace["project_sha256"]
                && project["history"][1]["operation"] == "tsdf.v1"
                && trace["inputs"] == doc["inputs"],
            "incompatible trace parents",
        )?;
        let recipe: Recipe = serde_json::from_value(doc["history"][0]["settings"].clone())?;
        let mut proposed: Study = serde_json::from_value(trace["study"].clone())?;
        let views = inputs(&project, &doc, parent)?;
        let v = &views[0];
        let size = [v.w, v.h];
        proposed.validate(&recipe, size)?;
        let mut space = Space::new(v, &proposed)?;
        let mut parts = image(&assembly.join("part.png"), size, 1)?;
        let flags = image(&assembly.join("completion.png"), size, 3)?;
        for (p, f) in parts.iter_mut().zip(flags.as_chunks::<3>().0) {
            if f[0] != 0 {
                *p = 0;
            }
        }
        let mut sources = vec![];
        let mut maps = vec![];
        for (i, view) in views.iter().enumerate() {
            checkpoint(cancel)?;
            let (prediction, metadata) = prediction(parent, view, (i == 0).then_some(&doc))?;
            maps.push(prediction);
            sources.push(metadata);
        }
        let mut rows: Vec<Value> =
            serde_json::from_slice(&fs::read(traces.join("features.json"))?)?;
        require(
            rows.len() <= 384 && trace["summary"]["candidates"] == rows.len(),
            "invalid trace count",
        )?;
        let mut ready = vec![];
        let mut counts = std::collections::BTreeMap::new();
        let mut original = 0;
        let mut colors = vec![];
        for (i, row) in rows.iter_mut().enumerate() {
            checkpoint(cancel)?;
            let line: Line = serde_json::from_value(row.clone())?;
            let owner = doc["summary"]["parts"]
                .as_array()
                .unwrap()
                .iter()
                .position(|p| p["id"] == line.part)
                .ok_or_else(|| Error::Invalid("unknown trace part".into()))?
                as u8
                + 1;
            validate(&line, i, &views, &parts, owner)?;
            let profiles: Vec<_> = views
                .iter()
                .zip(&maps)
                .enumerate()
                .map(|(j, (view, map))| {
                    profile(
                        &line,
                        view,
                        v.cam,
                        map,
                        j.checked_sub(1).map(|k| &line.views[k]),
                    )
                })
                .collect();
            let class = decide(&profiles, &line.views);
            let vote = profiles[0].vote;
            let mut supporting: Vec<_> = profiles
                .iter()
                .filter(|p| p.matched && p.vote == vote)
                .filter_map(|p| p.median_px)
                .collect();
            *counts
                .entry(serde_json::to_value(class)?.as_str().unwrap().to_string())
                .or_insert(0usize) += 1;
            original += usize::from(row["decision"] == "proposed");
            row["previous_decision"] = row["decision"].take();
            row["decision"] = json!("review");
            row["class"] = json!(class);
            row["profiles"] = json!(profiles);
            colors.push(match class {
                Kind::Raised => [46, 245, 173],
                Kind::Groove => [109, 182, 255],
                Kind::FlatContrast => [215, 163, 245],
                Kind::VariableAppearance => [254, 197, 72],
                Kind::Conflict => [255, 92, 80],
                Kind::Uncertain => [160, 164, 168],
            });
            if matches!(class, Kind::Raised | Kind::Groove) {
                let h = median(&mut supporting);
                let limit = if class == Kind::Raised { 0.8 } else { 0.45 };
                let lift = h.signum() * (h.abs() * 0.5).clamp(0.1, limit);
                let s = Stroke {
                    id: line.id,
                    points: line.pixels,
                    radius_px: line.radius_px,
                    lift_px: lift,
                    search_px: 0.,
                    dark: line.polarity == "dark",
                };
                row["suggested_lift_px"] = json!(lift);
                ready.push((i, owner, s, supporting.len()));
            }
        }
        ready.sort_by_key(|r| std::cmp::Reverse(r.3));
        let mut added = [0usize; 2];
        let mut retained = 0;
        let mut preview = v.rgb.clone();
        for (i, owner, s, _) in ready {
            let groove = s.lift_px < 0.;
            let status = space.offer(v, &parts, owner, &mut proposed, s);
            rows[i]["decision"] = json!(status);
            if status == "proposed" {
                added[usize::from(groove)] += 1;
                retained += usize::from(rows[i]["previous_decision"] == "proposed");
            }
        }
        for selected in [false, true] {
            for (r, color) in rows.iter().zip(&colors) {
                if (r["decision"] == "proposed") != selected {
                    continue;
                }
                let points: Vec<[f32; 2]> = serde_json::from_value(r["pixels"].clone())?;
                for w in points.windows(2) {
                    for k in 0..5 {
                        let p = Vec2::from(w[0]).lerp(w[1].into(), k as f32 / 5.);
                        mark(v, p, if selected { 2. } else { 0.9 }, |j| {
                            preview[3 * j..3 * j + 3].copy_from_slice(color)
                        });
                    }
                }
            }
        }
        proposed.validate(&recipe, size)?;
        let bytes = serde_json::to_vec(&proposed)?;
        require(
            bytes.len() <= 262144,
            "interpretation exceeds CLI study limit",
        )?;
        fs::write(dir.join("study.json"), bytes)?;
        fs::write(dir.join("features.json"), serde_json::to_vec(&rows)?)?;
        fs::write(
            dir.join("preview.png"),
            render::png_bytes(v.w, v.h, 3, &preview)?,
        )?;
        let summary = json!({"operation":"interpret.v1","asset":recipe.asset,"reference":v.frame,
            "classes":counts,"candidates":rows.len(),"existing":proposed.strokes.len()-added[0]-added[1],
            "raised":added[0],"grooves":added[1],"previous_additions":original,"retained_ids":retained,
            "warnings":["correlated_predictions","appearance_not_material","inferred_relief","relative_scale"]});
        let mut result = json!({"schema_version":1,"engine":env!("CARGO_PKG_VERSION"),"summary":summary,
            "project_sha256":trace["project_sha256"],"assembly_sha256":trace["assembly_sha256"],
            "trace_sha256":digest(&traces.join("trace.json"))?,"inputs":sources,"study":trace["study"]});
        for name in FILES {
            result["sha256"][name] = json!(digest(&dir.join(name))?);
        }
        fs::write(dir.join("trace.json"), serde_json::to_vec_pretty(&result)?)?;
        Ok(summary)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    // Intersect orthographic rays with an analytic surface in object space.
    // Paint polarity and shape sign vary independently. Depth is exact here,
    // bypassing the neural predictor so this isolates the interpretation.
    fn render_surface(yaw: f32, height: f32, paint: f32) -> (View, Vec<f32>) {
        let c = Settings {
            elevation: 0.,
            center: [0.5, 0.5],
            ..Settings::default()
        };
        let cam = Camera::new(129, 129, yaw, &c);
        let mut v = View {
            frame: 0,
            time: 0.,
            yaw,
            w: 129,
            h: 129,
            cam,
            rgb: vec![],
            grey: vec![],
            z: vec![],
            sdf: vec![],
        };
        let (s, k) = yaw.to_radians().sin_cos();
        let mut map = vec![];
        let stripe = |x: f32| (-0.5 * (x / 1.6).powi(2)).exp();
        let level = |x: f32| height * stripe(x) + 0.01 * x + 0.0007 * x * x;
        for _ in 0..129 {
            for i in 0..129 {
                let u = i as f32 - 64.;
                let mut x = u / k;
                for _ in 0..12 {
                    x = (u - level(x) * s) / k;
                }
                let z = level(x) * k - x * s;
                v.z.push(1.5 - z / 129.);
                map.push(110. + z);
                v.grey.push((128. + paint * stripe(x)).round() as u8);
            }
        }
        (v, map)
    }

    fn trial(height: f32, paint: f32, other_height: f32, other_paint: f32, n: usize) -> Kind {
        let (v, map) = render_surface(0., height, paint);
        let c = detect::Chain {
            points: (28..101)
                .step_by(3)
                .map(|y| Vec2::new(64., y as f32))
                .collect(),
            sign: paint.signum(),
            radius: 4.,
            strength: 90.,
            length: 72.,
            part: 1,
        };
        let points: Vec<_> = c
            .points
            .iter()
            .map(|&p| unproject(v.cam, p, 1.5 - height / 129.))
            .collect();
        let mut line = Line {
            id: key(0),
            part: "body".into(),
            polarity: if paint < 0. { "dark" } else { "bright" }.into(),
            radius_px: 4.,
            pixels: c.points.iter().map(|p| p.to_array()).collect(),
            xyz: points.iter().map(|p| p.to_array()).collect(),
            views: vec![],
        };
        let mut results = vec![profile(&line, &v, v.cam, &map, None)];
        for yaw in [-32., -16., 16., 32.].into_iter().take(n) {
            let (q, depth) = render_surface(yaw, other_height, other_paint);
            let track = serde_json::from_value(evidence::check(&q, &c, v.cam, &points)).unwrap();
            results.push(profile(&line, &q, v.cam, &depth, Some(&track)));
            line.views.push(track);
        }
        decide(&results, &line.views)
    }

    #[test]
    fn paint_is_independent_of_shape() {
        for paint in [-100., 100.] {
            for height in [-0.8, -0.35, 0., 0.35, 0.8] {
                let expected = if height > 0. {
                    Kind::Raised
                } else if height < 0. {
                    Kind::Groove
                } else {
                    Kind::FlatContrast
                };
                assert_eq!(trial(height, paint, height, paint, 4), expected);
            }
        }
    }

    #[test]
    fn abstain_on_conflict_vanishing_contrast_or_one_view() {
        assert_eq!(trial(0.55, 100., -0.55, 100., 4), Kind::Conflict);
        assert_eq!(trial(0., 100., 0., 0., 4), Kind::VariableAppearance);
        assert_eq!(trial(0.6, -95., 0.6, -95., 1), Kind::Uncertain);
        assert_eq!(trial(0.6, 95., 0.6, 95., 0), Kind::Uncertain);
    }

    #[test]
    fn reject_invalid_depth_and_remove_background_curvature() {
        assert_eq!(cross_section([f32::NAN, 0., 1., 0., 0.]), None);
        assert_eq!(cross_section([1., 1., 30., 1., 1.]), None);
        assert_eq!(cross_section([4., 1., 0., 1., 4.]), Some(0.));
        assert_eq!(cross_section([0., 0., -1., 0., 0.]), Some(-1.));
    }
}
