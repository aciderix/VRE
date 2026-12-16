//! Non-destructive centreline discovery for sculpt.v1.
use super::*;
use art::lines::sample;
pub(super) mod detect;
mod evidence;
mod interpret;
pub use interpret::interpret;

fn key(i: usize) -> String {
    format!("ridge-{:04}", i + 1)
}

fn inputs(project: &Value, doc: &Value, parent: &Path) -> Result<Vec<View>> {
    let rows = doc["inputs"]
        .as_array()
        .ok_or_else(|| Error::Invalid("missing trace views".into()))?;
    require(
        (1..=10).contains(&rows.len())
            && rows[0]["id"] == doc["reference"]["id"]
            && project["views"]
                .as_array()
                .unwrap()
                .contains(&doc["reference"]),
        "invalid trace reference",
    )?;
    let reports: Vec<Report> = serde_json::from_value(project["views"].clone())?;
    let mut views = Vec::<View>::new();
    for row in rows {
        let report = reports
            .iter()
            .find(|r| row["id"] == r.id)
            .ok_or_else(|| Error::Invalid("unknown trace view".into()))?;
        let camera = report.camera()?;
        if let Some(anchor) = views.first() {
            let angle = camera.eye.dot(anchor.cam.eye);
            if !(0.55..0.985).contains(&angle) {
                continue;
            }
            require(report.size == [anchor.w, anchor.h], "different view sizes")?;
            if views.iter().any(|v| v.cam.eye.dot(camera.eye) > 0.997) {
                continue;
            }
        }
        let source = parent.join(&report.id);
        require(
            row["source"] == digest(&source.join("source.png"))?
                && row["depth"] == digest(&source.join("depth.png"))?,
            "trace view hash mismatch",
        )?;
        let mut v = load(parent, report)?;
        v.grey = v
            .rgb
            .as_chunks::<3>()
            .0
            .iter()
            .map(|c| {
                (0.299 * c[0] as f32 + 0.587 * c[1] as f32 + 0.114 * c[2] as f32).round() as u8
            })
            .collect();
        if !views.is_empty() {
            v.rgb = vec![];
        }
        views.push(v);
    }
    Ok(views)
}

fn mark(v: &View, p: Vec2, r: f32, mut set: impl FnMut(usize)) {
    let Some(i) = v.index(p) else {
        return;
    };
    let (x, y) = (i % v.w, i / v.w);
    let s = r.ceil() as usize;
    for b in y.saturating_sub(s)..=(y + s).min(v.h - 1) {
        for a in x.saturating_sub(s)..=(x + s).min(v.w - 1) {
            if p.distance_squared(Vec2::new(a as f32, b as f32)) <= r * r {
                set(b * v.w + a);
            }
        }
    }
}

struct Space {
    busy: Vec<bool>,
    work: usize,
}
impl Space {
    fn new(v: &View, study: &Study) -> Result<Self> {
        let mut busy = vec![false; v.w * v.h];
        let mut work = 0usize;
        for s in &study.strokes {
            let path = s.sample();
            work += path.len() * (2 * (s.radius_px + 4.).ceil() as usize + 1).pow(2);
            require(work <= 90_000_000, "stroke budget exceeded")?;
            for p in path {
                mark(v, p, s.radius_px + s.search_px + 1., |i| busy[i] = true);
            }
        }
        Ok(Self { busy, work })
    }
    fn offer(
        &mut self,
        v: &View,
        parts: &[u8],
        owner: u8,
        proposed: &mut Study,
        s: Stroke,
    ) -> &'static str {
        let path = s.sample();
        let cost = path.len() * (2 * (s.radius_px + 4.).ceil() as usize + 1).pow(2);
        if proposed.strokes.len() >= 96 || self.work + cost > 90_000_000 {
            "budget"
        } else if proposed.strokes.iter().any(|q| q.id == s.id) {
            "id_conflict"
        } else if path
            .iter()
            .any(|&p| v.index(p).is_none_or(|i| self.busy[i] || parts[i] != owner))
        {
            "protected"
        } else {
            for p in path {
                mark(v, p, s.radius_px + 1., |i| self.busy[i] = true);
            }
            self.work += cost;
            proposed.strokes.push(s);
            "proposed"
        }
    }
}

fn accept(sign: f32, matched: usize, bump: (usize, usize, f32), n: usize) -> &'static str {
    if sign < 0. {
        "dark"
    } else if matched < 2 {
        "weak_views"
    } else if bump.0 * 3 < n * 2 || bump.1 * 2 < bump.0 || bump.2 < 0.05 {
        "weak_depth"
    } else {
        "eligible"
    }
}

/// Writes a study that the caller can review, edit and replay with sculpt.
pub fn trace(
    parent: &Path,
    assembly: &Path,
    study: &Study,
    out: &Path,
    cancel: &AtomicBool,
) -> Result<Value> {
    transaction(out, cancel, |dir| {
        let project = open_project(parent)?;
        let doc = open(assembly)?;
        let parent_hash = digest(&parent.join("project.json"))?;
        require(
            doc["history"][0]["parent_project_sha256"] == parent_hash
                && project["history"][1]["operation"] == "tsdf.v1",
            "expected matching tsdf.v1 parent",
        )?;
        let recipe: Recipe = serde_json::from_value(doc["history"][0]["settings"].clone())?;
        let mut views = inputs(&project, &doc, parent)?;
        let (v, others) = views.split_first_mut().unwrap();
        let size = [v.w, v.h];
        study.validate(&recipe, size)?;
        let mut parts = image(&assembly.join("part.png"), size, 1)?;
        require(
            parts.iter().all(|&p| p as usize <= recipe.pieces.len() + 1),
            "bad part index",
        )?;
        let completion = image(&assembly.join("completion.png"), size, 3)?;
        v.z = image(&assembly.join("depth.png"), size, 2)?
            .as_chunks::<2>()
            .0
            .iter()
            .enumerate()
            .map(|(i, &d)| {
                let z = u16::from_be_bytes(d);
                if z == 0 || completion[i * 3] != 0 || parts[i] == 0 {
                    parts[i] = 0;
                    f32::INFINITY
                } else {
                    z as f32 / 20000.
                }
            })
            .collect();
        let mut space = Space::new(v, study)?;
        let mut lines = detect::chains(v, &parts, cancel)?;
        lines.retain(|c| {
            c.points.iter().all(|&p| {
                v.index(p)
                    .is_some_and(|i| parts[i] == c.part && v.z[i].is_finite())
            })
        });
        let peers = evidence::symmetries(&lines, v.cam.center);
        let mut records = vec![];
        let mut proposed = study.clone();
        let mut eligible = vec![];
        for (j, c) in lines.iter().enumerate() {
            checkpoint(cancel)?;
            let id = key(j);
            let xyz: Vec<_> = c
                .points
                .iter()
                .map(|&p| unproject(v.cam, p, v.z[v.index(p).unwrap()]))
                .collect();
            let support: Vec<_> = others
                .iter()
                .map(|view| evidence::check(view, c, v.cam, &xyz))
                .collect();
            let matched = support.iter().filter(|s| s["matched"] == true).count();
            let bump = evidence::bump(v, &parts, c);
            let status = accept(c.sign, matched, bump, c.points.len());
            let score = 0.35 * (matched as f32 / 3.).min(1.)
                + 0.3 * bump.1 as f32 / c.points.len() as f32
                + 0.2 * (c.strength / 65.).min(1.)
                + 0.15 * (c.length / 75.).min(1.);
            if status == "eligible" {
                eligible.push((j, score));
            }
            records.push(json!({"id":id,"part":doc["summary"]["parts"][c.part as usize-1]["id"],
                "polarity":if c.sign>0.{"bright"}else{"dark"},"radius_px":c.radius,"length_px":c.length,
                "contrast":c.strength,"score":score,"decision":status,"matched":matched,"views":support,
                "depth":{"paired":bump.0,"raised":bump.1,"median_px":bump.2},"peers":peers[j],
                "pixels":c.points.iter().map(|p|p.to_array()).collect::<Vec<_>>(),
                "xyz":xyz.iter().map(|p|p.to_array()).collect::<Vec<_>>() }));
        }
        eligible.sort_by(|a, b| b.1.total_cmp(&a.1));
        for &(j, _) in &eligible {
            let c = &lines[j];
            let s = Stroke {
                id: key(j),
                points: c.points.iter().map(|p| p.to_array()).collect(),
                radius_px: c.radius,
                lift_px: (0.18 * c.radius).min(0.85),
                search_px: 0.5,
                dark: false,
            };
            let status = space.offer(v, &parts, c.part, &mut proposed, s);
            records[j]["decision"] = json!(status);
        }
        proposed.validate(&recipe, size)?;
        let settings = serde_json::to_vec(&proposed)?;
        require(
            settings.len() <= 262144,
            "proposal exceeds sculpt CLI limit",
        )?;
        let mut preview = v.rgb.clone();
        for draw in [false, true] {
            for (c, r) in lines.iter().zip(&records) {
                if (r["decision"] == "proposed") != draw {
                    continue;
                }
                let color = if draw {
                    [54, 255, 162]
                } else if c.sign < 0. {
                    [65, 173, 255]
                } else {
                    [255, 177, 49]
                };
                for pair in c.points.windows(2) {
                    for k in 0..5 {
                        mark(
                            v,
                            pair[0].lerp(pair[1], k as f32 / 5.),
                            if draw { 1.8 } else { 0.95 },
                            |i| preview[3 * i..3 * i + 3].copy_from_slice(&color),
                        );
                    }
                }
            }
        }
        fs::write(
            dir.join("preview.png"),
            render::png_bytes(v.w, v.h, 3, &preview)?,
        )?;
        fs::write(dir.join("study.json"), settings)?;
        fs::write(dir.join("features.json"), serde_json::to_vec(&records)?)?;
        let summary = json!({"operation":"trace.v1","asset":study.asset,"reference":v.frame,"size":size,
            "other_frames":others.iter().map(|t|t.frame).collect::<Vec<_>>(),
            "candidates":records.len(),"eligible":eligible.len(),"proposed":proposed.strokes.len()-study.strokes.len(),
            "existing":study.strokes.len(),"with_peer":peers.iter().filter(|p|!p.is_empty()).count(),
            "warnings":["estimated_geometry","appearance_not_material","designed_lift","relative_scale"]});
        let mut manifest = json!({"schema_version":1,"engine":env!("CARGO_PKG_VERSION"),"summary":summary,
            "inputs":doc["inputs"],"project_sha256":parent_hash,"assembly_sha256":digest(&assembly.join("assembly.json"))?,
            "study":study,"center":v.cam.center.to_array()});
        for name in FILES {
            manifest["sha256"][name] = json!(digest(&dir.join(name))?);
        }
        fs::write(
            dir.join("trace.json"),
            serde_json::to_vec_pretty(&manifest)?,
        )?;
        Ok(summary)
    })
}

const FILES: [&str; 3] = ["features.json", "study.json", "preview.png"];

fn checked(dir: &Path) -> Result<Value> {
    let path = dir.join("trace.json");
    require(
        path.metadata()?.len() < 2_000_000,
        "bad feature ID or large manifest",
    )?;
    let manifest: Value = serde_json::from_slice(&fs::read(path)?)?;
    require(
        manifest["schema_version"] == 1
            && matches!(
                manifest["summary"]["operation"].as_str(),
                Some("trace.v1" | "interpret.v1")
            ),
        "invalid trace",
    )?;
    for name in FILES {
        let p = dir.join(name);
        require(
            p.metadata()?.len() <= 20_000_000 && manifest["sha256"][name] == digest(&p)?,
            "trace data hash mismatch",
        )?;
    }
    Ok(manifest)
}
pub fn feature(dir: &Path, id: &str) -> Result<Value> {
    require(valid_id(id), "bad feature id")?;
    let manifest = checked(dir)?;
    let all: Vec<Value> = serde_json::from_slice(&fs::read(dir.join("features.json"))?)?;
    let found = all
        .into_iter()
        .find(|s| s["id"] == id)
        .ok_or_else(|| Error::Invalid("unknown feature".into()))?;
    Ok(
        json!({"asset":manifest["summary"]["asset"],"frame":manifest["summary"]["reference"],
        "assembly_sha256":manifest["assembly_sha256"],"feature":found}),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    fn view() -> View {
        View {
            frame: 0,
            time: 0.,
            yaw: 0.,
            w: 128,
            h: 128,
            cam: Camera::new(128, 128, 0., &Settings::default()),
            rgb: vec![],
            grey: vec![110; 128 * 128],
            z: vec![1.5; 128 * 128],
            sdf: vec![],
        }
    }

    fn stripe(v: &mut View, x: usize, level: u8) {
        for y in 18..110 {
            for u in x - 1..=x + 1 {
                v.grey[y * 128 + u] = level;
            }
        }
    }

    #[test]
    fn ignore_flat_regions_and_one_sided_edges() {
        let mut v = view();
        let mask = vec![1; v.z.len()];
        let run = |v: &View| detect::chains(v, &mask, &AtomicBool::new(false)).unwrap();
        assert!(run(&v).is_empty());
        for row in v.grey.as_chunks_mut::<128>().0 {
            row[64..].fill(200);
        }
        assert!(run(&v).is_empty());
        stripe(&mut v, 40, 255);
        stripe(&mut v, 87, 0);
        let lines = run(&v);
        assert_eq!(lines.len(), 2);
        assert!(lines.iter().any(|c| c.sign > 0. && c.length > 75.));
        assert!(lines.iter().any(|c| c.sign < 0. && c.length > 75.));
        assert!(
            detect::chains(&v, &vec![0; mask.len()], &AtomicBool::new(false))
                .unwrap()
                .is_empty()
        );
        assert!(detect::chains(&v, &mask, &AtomicBool::new(true)).is_err());
    }

    #[test]
    fn reflect_pair_and_reject_appearance_without_depth() {
        let mut v = view();
        stripe(&mut v, 40, 238);
        stripe(&mut v, 87, 238);
        let mask = vec![1; v.z.len()];
        let lines = detect::chains(&v, &mask, &AtomicBool::new(false)).unwrap();
        let peers = evidence::symmetries(&lines, Vec2::splat(63.5));
        assert_eq!(peers[0][0]["transform"], "mirror_x");
        assert_eq!(peers[0][0]["id"], key(1));
        let c = &lines[0];
        let n = c.points.len();
        let xyz = c
            .points
            .iter()
            .map(|&p| unproject(v.cam, p, 1.5))
            .collect::<Vec<_>>();
        let mut other = view();
        assert_eq!(evidence::check(&other, c, v.cam, &xyz)["matched"], false);
        stripe(&mut other, c.points[1].x.round() as usize + 3, 230);
        assert_eq!(evidence::check(&other, c, v.cam, &xyz)["matched"], true);
        other.z.fill(1.1);
        assert_eq!(evidence::check(&other, c, v.cam, &xyz)["matched"], false);
        assert_eq!(
            accept(c.sign, 2, evidence::bump(&v, &mask, c), n),
            "weak_depth"
        );
        for (z, &p) in v.z.iter_mut().zip(&v.grey) {
            if p > 200 {
                *z -= 0.005;
            }
        }
        let bump = evidence::bump(&v, &mask, c);
        assert_eq!(accept(c.sign, 1, bump, n), "weak_views");
        assert_eq!(accept(-1., 3, bump, n), "dark");
        assert_eq!(accept(c.sign, 2, bump, n), "eligible");
    }
}
