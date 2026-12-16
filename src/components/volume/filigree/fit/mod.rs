//! Fit a separate openwork layer to a textured sculpture along the reference rays.
use super::*;
mod contact;
mod solve;
use contact::{Hit, Index};
use solve::Constraints;

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Fit {
    pub asset: String,
    pub clearance_px: f32,
    pub slope: f32,
    pub max_lift_px: f32,
    pub max_gap_p90_px: f32,
}
impl Fit {
    pub(super) fn validate(&self) -> Result<()> {
        require(
            valid_id(&self.asset)
                && (0.02..=2.).contains(&self.clearance_px)
                && (0.0..=0.6).contains(&self.slope)
                && (self.clearance_px..=32.).contains(&self.max_gap_p90_px)
                && (0.1..=96.).contains(&self.max_lift_px),
            "invalid fit limits",
        )
    }
}

struct Piece {
    mesh: Mesh,
    data: Value,
    start: usize,
    count: usize,
    closed: bool,
    before: Option<f64>,
    after: Option<f64>,
    drift: f32,
}
impl Piece {
    fn section(&self, k: usize) -> usize {
        self.start
            + if k < self.count * SIDES {
                k / SIDES
            } else {
                (k - self.count * SIDES) * (self.count - 1)
            }
    }
    fn load(dir: &Path, data: Value, start: usize, cancel: &AtomicBool) -> Result<Self> {
        let id = data["id"].as_str().unwrap();
        let mesh = overlap::load(&dir.join("parts").join(format!("{id}.ply")), &data, cancel)?.mesh;
        let (count, closed) = if data["class"] == "designed_wire" {
            (
                data["knots"].as_array().map_or(0, Vec::len),
                data["closed"] == true,
            )
        } else {
            require(data["class"] == "designed_rim", "unknown section type")?;
            (data["inner_outer_px"].as_array().map_or(0, Vec::len), true)
        };
        require(
            (3..=4096).contains(&count)
                && mesh.p.len() == count * SIDES + if closed { 0 } else { 2 }
                && mesh.t.len() == 2 * SIDES * count,
            "invalid section layout",
        )?;
        Ok(Self {
            mesh,
            data,
            start,
            count,
            closed,
            before: None,
            after: None,
            drift: 0.,
        })
    }
    fn apply(&mut self, cam: Camera, shift: &[f32]) -> Result<()> {
        let d = &shift[self.start..self.start + self.count];
        for i in 0..self.mesh.p.len() {
            let p = self.mesh.p[i];
            let u = p + cam.eye * (shift[self.section(i)] / cam.scale);
            self.drift = self.drift.max(cam.project(u).distance(cam.project(p)));
            self.mesh.p[i] = u;
        }
        require(self.drift <= 0.002, "excessive projection drift")?;
        if let Some(knots) = self.data["knots"].as_array_mut() {
            for (i, k) in knots.iter_mut().enumerate() {
                let p = self.mesh.p[i * SIDES..(i + 1) * SIDES].iter().sum::<Vec3>() / SIDES as f32;
                k["position"] = json!(p.to_array());
            }
        } else {
            let z = self.data["front_z"]
                .as_f64()
                .ok_or_else(|| Error::Invalid("missing rim depth".into()))?;
            self.data["front_z_by_section"] = json!(
                d.iter()
                    .map(|&s| z - (s / cam.scale) as f64)
                    .collect::<Vec<_>>()
            );
            self.data["original_front_z"] = self.data["front_z"].take();
        }
        self.data["fit"] = json!({"shift_px":d,"peak_px":d.iter().copied().fold(0.,f32::max),
            "mean_px":d.iter().sum::<f32>()/self.count as f32,"projection_drift_px":self.drift,
            "original_min_gap_px":self.before});
        Ok(())
    }
}

#[derive(Clone, Copy)]
struct Seat {
    hit: Hit,
    owner: usize,
    parent_face: usize,
    layer_face: usize,
}
impl Seat {
    fn record(self, cam: Camera, parts: &[Value]) -> Value {
        let xy = self.hit.xy.as_vec2() + cam.center;
        let front = unproject(cam, xy, 1.5 - self.hit.z as f32 / cam.scale);
        let back = front - cam.eye * (self.hit.gap as f32 / cam.scale);
        json!({"parent":parts[self.owner]["id"],"pixel":xy.to_array(),
        "parent_xyz":back.to_array(),"layer_xyz":front.to_array(),"gap_px":self.hit.gap,
        "parent_triangle":self.parent_face,"layer_triangle":self.layer_face})
    }
}

fn solve(
    pieces: &mut [Piece],
    sculpt: &Path,
    parts: &[Value],
    cam: Camera,
    job: &Fit,
    cancel: &AtomicBool,
) -> Result<()> {
    let count = pieces.iter().map(|q| q.count).sum();
    let mut system = Constraints::new(count);
    system.follow(pieces, cam, job.slope);
    let mut grid = Index::layer(pieces, cam, cancel)?;
    grid.scan(sculpt, parts, cam, cancel, |f, _, hit| {
        let old = &mut pieces[f.part].before;
        *old = Some(old.unwrap_or(f64::INFINITY).min(hit.gap));
        for i in f.sections {
            system.shift[i] = system.shift[i].max(job.clearance_px - hit.gap as f32);
        }
    })?;
    grid.compare(cancel, |a, b, [lo, hi]| {
        let (front, rear, gap) = if lo.gap > 0. {
            (a, b, lo.gap)
        } else if hi.gap < 0. {
            (b, a, -hi.gap)
        } else {
            return Err(Error::Invalid("input strands intersect".into()));
        };
        let slack = (gap as f32 - job.clearance_px).max(0.);
        for i in rear.sections {
            for j in front.sections {
                system.link(i, j, slack);
            }
        }
        Ok(())
    })?;
    drop(grid);
    system.smooth(pieces);
    let peak = system.shift.iter().copied().fold(0., f32::max);
    require(
        peak <= job.max_lift_px,
        &format!("required lift {peak:.3} px exceeds limit"),
    )?;
    for q in &mut *pieces {
        q.apply(cam, &system.shift)?;
    }
    let mut grid = Index::layer(pieces, cam, cancel)?;
    grid.compare(cancel, |_, _, [lo, hi]| {
        require(lo.gap > 0. || hi.gap < 0., "adjusted strands intersect")
    })?;
    let mut seats: Vec<Option<Seat>> = vec![None; count];
    grid.scan(sculpt, parts, cam, cancel, |f, parent, hit| {
        let old = &mut pieces[f.part].after;
        *old = Some(old.unwrap_or(f64::INFINITY).min(hit.gap));
        for i in f.sections {
            if seats[i].is_none_or(|s| s.hit.gap > hit.gap) {
                seats[i] = Some(Seat {
                    hit,
                    owner: parent.part,
                    parent_face: parent.tri,
                    layer_face: f.tri,
                });
            }
        }
    })?;
    for q in pieces {
        require(
            q.after
                .is_some_and(|gap| gap >= job.clearance_px as f64 - 0.002),
            "no verified support or insufficient separation",
        )?;
        let local = &seats[q.start..q.start + q.count];
        let mut order: Vec<_> = local
            .iter()
            .enumerate()
            .filter_map(|(i, s)| s.map(|s| (i, s)))
            .collect();
        order.sort_by(|a, b| a.1.hit.gap.total_cmp(&b.1.hit.gap));
        let p90 = order[(9 * order.len()).div_ceil(10) - 1].1.hit.gap;
        q.data["fit"]["gap_p90_px"] = json!(p90);
        q.data["fit"]["sections_without_support"] = json!(local.len() - order.len());
        q.data["fit"]["section_gap_px"] = json!(
            local
                .iter()
                .map(|s| s.map(|t| t.hit.gap))
                .collect::<Vec<_>>()
        );
        let mut chosen = vec![];
        let mut anchors = vec![];
        for (i, s) in order {
            if s.hit.gap > job.clearance_px as f64 + 0.5 || anchors.len() == 8 {
                break;
            }
            if chosen.iter().any(|&j| {
                let d = i.abs_diff(j);
                d < 12 || (q.closed && q.count - d < 12)
            }) {
                continue;
            }
            chosen.push(i);
            anchors.push(s.record(cam, parts));
        }
        let decision = if anchors.is_empty() {
            "review_no_seat"
        } else if local.iter().any(Option::is_none) {
            "review_incomplete_support"
        } else if p90 > job.max_gap_p90_px as f64 {
            "review_large_gap"
        } else {
            "include"
        };
        q.data["fit"]["decision"] = json!(decision);
        q.data["fit"]["min_gap_px"] = json!(q.after);
        q.data["fit"]["seats"] = json!(anchors);
    }
    Ok(())
}

pub fn fit(
    sculpt: &Path,
    source: &Path,
    job: &Fit,
    out: &Path,
    cancel: &AtomicBool,
) -> Result<Value> {
    job.validate()?;
    transaction(out, cancel, |dir| {
        let parent = rays::read(sculpt)?;
        let (mut doc, mut details) = read(source)?;
        require(
            parent["history"][1]["operation"] == "sculpt.v1"
                && doc["history"][1].is_null()
                && doc["history"][0]["sculpt_sha256"] == digest(&sculpt.join("volume.json"))?
                && doc["summary"]["asset"] == job.asset
                && parent["summary"]["asset"] == job.asset
                && parent["reference"] == doc["reference"],
            "fit requires matching sculpt and original filigree",
        )?;
        let parts = parent["summary"]["parts"].as_array().unwrap();
        let r: Report = serde_json::from_value(doc["reference"].clone())?;
        let cam = r.camera()?;
        let mut pieces = vec![];
        let mut count = 0;
        for data in details["parts"].as_array_mut().unwrap().drain(..) {
            checkpoint(cancel)?;
            require(
                parts.iter().all(|p| p["id"] != data["id"]),
                "ambiguous part id",
            )?;
            let q = Piece::load(source, data, count, cancel)?;
            count += q.count;
            require(
                count * SIDES * 2 <= 1_000_000,
                "fit triangle budget exceeded",
            )?;
            pieces.push(q);
        }
        require(!pieces.is_empty(), "no openwork pieces to fit")?;
        solve(&mut pieces, sculpt, parts, cam, job, cancel)?;
        let mut layer = Layer::default();
        fs::create_dir(dir.join("parts"))?;
        let mut report = vec![];
        for q in pieces {
            let id = q.data["id"].as_str().unwrap().to_string();
            let fit = &q.data["fit"];
            report.push(
                json!({"id":id,"decision":fit["decision"],"original_min_gap_px":q.before,"min_gap_px":q.after,
                "projection_drift_px":q.drift,"peak_px":fit["peak_px"],"mean_px":fit["mean_px"],
                "gap_p90_px":fit["gap_p90_px"],"sections_without_support":fit["sections_without_support"],"seats":fit["seats"].as_array().unwrap().len()}),
            );
            layer.add(dir, id, (q.mesh, q.data))?;
        }
        details["parts"] = json!(layer.parts);
        export::filigree_glb(dir, &layer.solids, cancel)?;
        layer.solids.retain(|(id, _)| {
            report
                .iter()
                .any(|q| q["id"] == *id && q["decision"] == "include")
        });
        if layer.solids.is_empty() {
            fs::copy(sculpt.join("model.glb"), dir.join("assembled.glb"))?;
        } else {
            export::assembled_glb(dir, sculpt, parts, &layer.solids, cancel)?;
        }
        doc["summary"]["included"] = json!(layer.solids.len());
        fs::copy(source.join("preview.png"), dir.join("preview.png"))?;
        fs::write(dir.join("details.json"), serde_json::to_vec(&details)?)?;
        for name in ["model.glb", "details.json", "assembled.glb"] {
            doc["sha256"][name] = json!(digest(&dir.join(name))?);
        }
        doc["engine"] = json!(env!("CARGO_PKG_VERSION"));
        doc["history"]
            .as_array_mut()
            .unwrap()
            .push(json!({"id":"op-2","operation":"fit.v1","settings":job,
          "layer_sha256":digest(&source.join("filigree.json"))?}));
        doc["summary"]["operation"] = json!("fit.v1");
        doc["summary"]["assembled_parts"] = json!(parts.len() + layer.solids.len());
        doc["summary"]["fit"] = json!(report);
        doc["summary"]["warnings"] = json!([
            "relative_scale",
            "designed_sections",
            "axial_clearance_only",
            "seats_are_proposals"
        ]);
        // Return the same numeric representation as a subsequent inspect.
        let bytes = serde_json::to_vec_pretty(&doc)?;
        fs::write(dir.join("filigree.json"), &bytes)?;
        Ok(serde_json::from_slice::<Value>(&bytes)?["summary"].take())
    })
}
