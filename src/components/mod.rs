//! Editable layered reconstruction from a verified turntable project.
use super::*;
use export::Label;
use surface::Mesh;
use video::{Camera, View};
mod audit;
pub use audit::audit;
mod compare;
mod geometry;
pub use compare::compare;
mod patterns;
mod preview;
pub use patterns::{Study, patterns};
mod refine;
mod relief;
pub mod volume;

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Recipe {
    pub asset: String,
    pub source_sha256: String,
    pub frame: usize,
    pub pieces: Vec<Piece>,
    #[serde(default)]
    pub rounding: f32,
    #[serde(default)]
    pub clip: Vec<[f32; 2]>,
    #[serde(default)]
    pub fill_clip: bool,
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Piece {
    pub id: String,
    pub outline: Vec<[f32; 2]>,
    #[serde(default)]
    pub holes: Vec<Vec<[f32; 2]>>,
    /// None cuts through the whole object. Some specifies an inset depth.
    pub inset: Option<f32>,
    pub detail: f32,
    pub max_thickness: Option<f32>,
    pub explode: [f32; 3],
}
impl Recipe {
    fn validate(&self, w: usize, h: usize) -> Result<()> {
        require(
            valid_id(&self.asset)
                && (0.0..=0.25).contains(&self.rounding)
                && (1..=24).contains(&self.pieces.len()),
            "expected 1..24 pieces",
        )?;
        require(
            self.clip.is_empty()
                || ((3..=128).contains(&self.clip.len())
                    && self
                        .clip
                        .iter()
                        .all(|&[x, y]| x >= 0. && x < w as f32 && y >= 0. && y < h as f32)),
            "invalid clipping polygon",
        )?;
        require(
            !self.fill_clip || !self.clip.is_empty(),
            "fill_clip requires polygon",
        )?;
        for (i, p) in self.pieces.iter().enumerate() {
            require(
                valid_id(&p.id)
                    && p.id != "body"
                    && p.id != self.asset
                    && self.pieces[..i].iter().all(|q| q.id != p.id),
                "invalid or duplicate part ID",
            )?;
            require(
                p.holes.len() <= 8
                    && p.inset.is_none_or(|t| (0.001..=0.15).contains(&t))
                    && p.max_thickness
                        .is_none_or(|t| p.inset.is_none() && (0.006..=1.).contains(&t))
                    && (0.0..=2.).contains(&p.detail)
                    && p.explode.iter().all(|v| v.abs() <= 2.),
                "invalid depth or explosion settings",
            )?;
            for poly in std::iter::once(&p.outline).chain(&p.holes) {
                require(
                    (3..=128).contains(&poly.len())
                        && poly
                            .iter()
                            .all(|&[x, y]| x >= 0. && y >= 0. && x < w as f32 && y < h as f32),
                    "invalid outline in frame pixels",
                )?;
            }
        }
        Ok(())
    }
}

#[derive(Deserialize)]
struct Report {
    id: String,
    frame: usize,
    right: [f32; 3],
    up: [f32; 3],
    toward_eye: [f32; 3],
    center_px: [f32; 2],
    size: [usize; 2],
    yaw_deg: f32,
}
impl Report {
    fn camera(&self) -> Result<Camera> {
        let [w, h] = self.size;
        let c = Camera {
            right: self.right.into(),
            up: self.up.into(),
            eye: self.toward_eye.into(),
            center: self.center_px.into(),
            scale: h as f32,
        };
        require(
            self.id == format!("frame-{:06}", self.frame)
                && (128..=1080).contains(&h)
                && (64..=4096).contains(&w)
                && c.center.is_finite()
                && c.center.abs().max_element() <= 4096.
                && c.right.is_normalized()
                && c.up.is_normalized()
                && c.eye.is_normalized()
                && c.right.cross(c.up).distance(c.eye) < 1e-4,
            "invalid camera",
        )?;
        Ok(c)
    }
}
fn image(path: &Path, [w, h]: [usize; 2], bpp: usize) -> Result<Vec<u8>> {
    let mut r = png::Decoder::new(io::BufReader::new(fs::File::open(path)?)).read_info()?;
    let i = r.info();
    require(
        i.width as usize == w
            && i.height as usize == h
            && !i.interlaced
            && i.color_type
                == if bpp == 3 {
                    png::ColorType::Rgb
                } else {
                    png::ColorType::Grayscale
                }
            && i.bit_depth
                == if bpp == 2 {
                    png::BitDepth::Sixteen
                } else {
                    png::BitDepth::Eight
                },
        "unexpected component image",
    )?;
    let mut buf = vec![0; w * h * bpp];
    r.next_frame(&mut buf)?;
    Ok(buf)
}
fn load(dir: &Path, r: &Report) -> Result<View> {
    let cam = r.camera()?;
    let d = dir.join(&r.id);
    let [w, h] = r.size;
    let z = image(&d.join("depth.png"), r.size, 2)?
        .as_chunks::<2>()
        .0
        .iter()
        .map(|&p| {
            let v = u16::from_be_bytes(p);
            if v == 0 {
                f32::INFINITY
            } else {
                v as f32 / 20000.
            }
        })
        .collect();
    Ok(View {
        frame: r.frame,
        time: 0.,
        yaw: r.yaw_deg,
        w,
        h,
        cam,
        rgb: image(&d.join("source.png"), r.size, 3)?,
        z,
        grey: vec![],
        sdf: vec![],
    })
}
fn unproject(c: Camera, uv: Vec2, z: f32) -> Vec3 {
    let xy = (uv - c.center) / c.scale;
    c.right * xy.x - c.up * xy.y + c.eye * (1.5 - z)
}
fn inside(poly: &[[f32; 2]], uv: Vec2) -> bool {
    let [mut x, mut y] = poly[poly.len() - 1];
    let mut hit = false;
    for &[a, b] in poly {
        if (b > uv.y) != (y > uv.y) && uv.x < x + (a - x) * (uv.y - y) / (b - y) {
            hit = !hit;
        }
        [x, y] = [a, b];
    }
    hit
}
fn bounds(p: &Piece) -> [usize; 4] {
    let mut lo = Vec2::splat(f32::INFINITY);
    let mut hi = Vec2::ZERO;
    for &v in &p.outline {
        lo = lo.min(v.into());
        hi = hi.max(v.into());
    }
    [
        lo.x as usize,
        lo.y as usize,
        hi.x.ceil() as usize,
        hi.y.ceil() as usize,
    ]
}
// Remove small disconnected foreground specks, then reassign tiny label
// fragments to their most frequent non-background neighbor.
fn clean(ids: &mut [u8], w: usize, foreground: bool) {
    let mut seen = vec![false; ids.len()];
    let mut sizes = [0_usize; 26];
    for &id in ids.iter() {
        sizes[id as usize] += 1;
    }
    for k in 0..ids.len() {
        if seen[k] || ids[k] == 0 {
            continue;
        }
        let id = ids[k];
        let mut group = vec![k];
        seen[k] = true;
        let mut counts = [0usize; 26];
        let mut n = 0;
        while n < group.len() {
            let i = group[n];
            n += 1;
            for j in [i.wrapping_sub(w), i + w, i.wrapping_sub(1), i + 1] {
                if j >= ids.len() || ids[j] == 0 || (j % w).abs_diff(i % w) > 1 {
                    continue;
                }
                if !foreground && ids[j] != id {
                    counts[ids[j] as usize] += 1;
                } else if !seen[j] {
                    seen[j] = true;
                    group.push(j);
                }
            }
        }
        let limit = if foreground {
            (ids.len() / 10000).clamp(2, 128)
        } else {
            (sizes[id as usize] / 20).min(32)
        };
        if group.len() <= limit {
            let neighbor = counts.iter().enumerate().max_by_key(|(_, n)| *n).unwrap().0;
            if foreground || counts[neighbor] > 0 {
                for j in group {
                    ids[j] = if foreground { 0 } else { neighbor as u8 };
                }
            }
        }
    }
}

fn segment(v: &View, mask: &[u8], job: &Recipe, cancel: &AtomicBool) -> Result<Vec<u8>> {
    let mut ids = vec![0; mask.len()];
    for (i, p) in job.pieces.iter().enumerate() {
        checkpoint(cancel)?;
        let [a, b, c, d] = bounds(p);
        for y in b..=d.min(v.h - 1) {
            for x in a..=c.min(v.w - 1) {
                let k = y * v.w + x;
                let uv = Vec2::new(x as f32, y as f32);
                if mask[k] > 0
                    && ids[k] == 0
                    && inside(&p.outline, uv)
                    && !p.holes.iter().any(|q| inside(q, uv))
                {
                    ids[k] = (i + 1) as u8;
                }
            }
        }
    }
    let body = (job.pieces.len() + 1) as u8;
    for (k, m) in mask.iter().enumerate() {
        if *m > 0 && ids[k] == 0 {
            ids[k] = body;
        }
    }
    if !job.clip.is_empty() {
        for (k, id) in ids.iter_mut().enumerate() {
            if *id > 0 && !inside(&job.clip, Vec2::new((k % v.w) as f32, (k / v.w) as f32)) {
                *id = 0;
            }
        }
    }
    // Refine boundaries within two pixels using a spatial/color bilateral vote.
    let mut next = ids.clone();
    for _ in 0..2 {
        for y in 2..v.h - 2 {
            for x in 2..v.w - 2 {
                let k = y * v.w + x;
                if ids[k] == 0
                    || [k - 1, k + 1, k - v.w, k + v.w]
                        .iter()
                        .all(|&j| ids[j] == ids[k])
                {
                    continue;
                }
                let mut weights = [0f32; 26];
                for b in y - 2..=y + 2 {
                    for a in x - 2..=x + 2 {
                        let j = b * v.w + a;
                        if ids[j] == 0 {
                            continue;
                        }
                        let color = (0..3)
                            .map(|l| (v.rgb[3 * k + l] as f32 - v.rgb[3 * j + l] as f32).powi(2))
                            .sum::<f32>();
                        let d = x.abs_diff(a).pow(2) + y.abs_diff(b).pow(2);
                        weights[ids[j] as usize] += (-color / 4800. - d as f32 * 0.18).exp();
                    }
                }
                next[k] = weights
                    .iter()
                    .enumerate()
                    .max_by(|a, b| a.1.total_cmp(b.1))
                    .unwrap()
                    .0 as u8;
            }
        }
        std::mem::swap(&mut ids, &mut next);
    }
    clean(&mut ids, v.w, true);
    clean(&mut ids, v.w, false);
    for i in 1..=body {
        require(
            ids.iter().filter(|&&x| x == i).count() >= 16,
            "empty or obscured piece, check reference and priority",
        )?;
    }
    Ok(ids)
}

/// Generate an independent editable assembly. None reuses only the parent maps.
pub fn build(
    parent: &Path,
    job: &Recipe,
    out: &Path,
    device: Option<Device>,
    cancel: &AtomicBool,
) -> Result<Value> {
    run(parent, job, None, out, device, cancel)
}

pub fn refine(
    parent: &Path,
    study: &Study,
    out: &Path,
    device: Option<Device>,
    cancel: &AtomicBool,
) -> Result<Value> {
    run(parent, &study.recipe, Some(study), out, device, cancel)
}
fn run(
    parent: &Path,
    job: &Recipe,
    study: Option<&Study>,
    out: &Path,
    device: Option<Device>,
    cancel: &AtomicBool,
) -> Result<Value> {
    checkpoint(cancel)?;
    let doc = open_project(parent)?;
    require(
        doc["summary"]["asset"] == job.asset
            && doc["source"]["sha256"] == job.source_sha256
            && doc["history"][1]["operation"] == "tsdf.v1",
        "expected matching tsdf.v1 project",
    )?;
    let mut reports: Vec<Report> = serde_json::from_value(doc["views"].clone())?;
    let anchor = reports
        .iter()
        .position(|v| v.frame == job.frame)
        .ok_or_else(|| Error::Invalid("unknown reference".into()))?;
    reports.swap(0, anchor);
    let r = &reports[0];
    let [w, h] = r.size;
    let cam = r.camera()?;
    job.validate(w, h)?;
    let mut choices = vec![r];
    for deg in [-50f32, -30., -15., 15., 30., 50., -90., 90., 180.] {
        let target = cam.eye * deg.to_radians().cos() - cam.right * deg.to_radians().sin();
        let score = |r: &&Report| target.dot(r.toward_eye.into());
        if let Some(q) = reports
            .iter()
            .skip(1)
            .max_by(|a, b| score(a).total_cmp(&score(b)))
            && score(&q) > 0.955
            && !choices.iter().any(|v| v.frame == q.frame)
        {
            choices.push(q);
        }
    }
    transaction(out, cancel, |dir| {
        let mut views = vec![];
        let mut inputs = vec![];
        for q in &choices {
            checkpoint(cancel)?;
            require(q.size == [w, h], "mixed view sizes")?;
            views.push(load(parent, q)?);
            let d = parent.join(&q.id);
            inputs.push(json!({"id":q.id,"source":digest(&d.join("source.png"))?,"depth":digest(&d.join("depth.png"))?}));
        }
        let found = study
            .map(|s| patterns::expand(&views[0], s, cancel))
            .transpose()?;
        let job = found.as_ref().map_or(job, |f| &f.job);
        let base = parent.join(&r.id);
        let mask = image(&base.join("mask.png"), r.size, 1)?;
        require(
            mask.iter().filter(|&&m| m != 0).count() <= 700000,
            "component budget exceeded, use lower resolution",
        )?;
        let mut guided = mask.clone();
        if job.fill_clip {
            for (i, m) in guided.iter_mut().enumerate() {
                *m = if inside(&job.clip, Vec2::new((i % w) as f32, (i / w) as f32)) {
                    255
                } else {
                    0
                };
            }
            require(
                guided.iter().filter(|&&m| m != 0).count() <= 700000,
                "filled mask exceeds budget",
            )?;
        }
        let ids = segment(&views[0], &guided, job, cancel)?;
        fs::write(dir.join("part.png"), render::png_bytes(w, h, 1, &ids)?)?;
        let mut field = relief::solve(&base, &views, &ids, job, dir, device, cancel)?;
        let mut evaluation = None;
        if let Some(f) = &found {
            let before = field.front.clone();
            let mut stats = refine::apply(&views, &ids, &mut field, f, dir, cancel)?;
            stats["held_out"] = json!(refine::holdouts(
                parent,
                &reports,
                &views,
                &ids,
                &before,
                &field.front,
                cancel
            )?);
            stats["patterns"] = f.report["groups"].clone();
            evaluation = Some(stats);
            fs::write(
                dir.join("patterns.json"),
                serde_json::to_vec_pretty(&f.report)?,
            )?;
        }
        let parts = geometry::assemble(&views, &ids, &field, job, dir, cancel)?;
        let mut result = json!({"asset":job.asset,"parts":parts,"view_count":views.len(),"added_mask_pixels":mask.iter().zip(&ids).filter(|(m,id)|**m==0&&**id>0).count(),"removed_mask_pixels":mask.iter().zip(&ids).filter(|(m,id)|**m>0&&**id==0).count(),"evidence":field.stats,"warnings":["guided_segmentation","relative_scale","one_depth_interval_per_reference_ray","inferred_sidewalls_and_seats","inspect_undercuts_and_occlusions"]});
        if let Some(stats) = evaluation {
            result["refinement"] = stats;
        }
        let mut hashes = json!({});
        for name in MAPS {
            hashes[name] = json!(digest(&dir.join(format!("{name}.png")))?);
        }
        let mut manifest = json!({"schema_version":1,"engine":env!("CARGO_PKG_VERSION"),"summary":result,
        "history":[{"id":"op-1","operation":"components.v1","parent_project_sha256":digest(&parent.join("project.json"))?,"settings":job,"device":device}],
        "map_sha256":hashes,"inputs":inputs,"mask_sha256":digest(&base.join("mask.png"))?,"neural_sha256":digest(&base.join("neural.png"))?,"alignment_sha256":digest(&base.join("alignment.json"))?,
        "reference":doc["views"][anchor],"scene":{"model":"model.glb","sha256":digest(&dir.join("model.glb"))?,"exploded_sha256":digest(&dir.join("exploded.glb"))?},
        "maps":{"part":"1-based index in summary.parts, 0 background","support":"number of oblique projections with compatible geometry and color","depth":"front surface pixel samples, PNG16 / 20000","rear":"back surface pixel samples, PNG16 / 20000","completion":"R inferred front without parent depth, G inferred rear without reverse sample, B inset footprint"}});
        if let Some(study) = study {
            manifest["history"].as_array_mut().unwrap().push(json!({"id":"op-2","operation":"refine.v1","study":study,"pattern_sha256":digest(&dir.join("patterns.json"))?}));
            for name in EXTRA {
                manifest["map_sha256"][name] = json!(digest(&dir.join(format!("{name}.png")))?);
            }
            manifest["maps"]["changes"] =
                json!("signed depth delta=(PNG16-32768)/4000000, 0 background");
            manifest["maps"]["evidence"] =
                json!("R=eligible oblique views, G=compatible motif peers, B=foreground");
            manifest["maps"]["before"] = json!("front before refinement, PNG16/20000");
        }
        fs::write(
            dir.join("assembly.json"),
            serde_json::to_vec_pretty(&manifest)?,
        )?;
        Ok(result)
    })
}

pub(crate) fn open(dir: &Path) -> Result<Value> {
    let file = dir.join("assembly.json");
    require(file.metadata()?.len() < 2_000_000, "oversized assembly")?;
    let doc: Value = serde_json::from_slice(&fs::read(file)?)?;
    require(
        doc["schema_version"] == 1 && doc["history"][0]["operation"] == "components.v1",
        "unsupported assembly",
    )?;
    let r: Report = serde_json::from_value(doc["reference"].clone())?;
    r.camera()?;
    let job: Recipe = serde_json::from_value(doc["history"][0]["settings"].clone())?;
    job.validate(r.size[0], r.size[1])?;
    let parts = doc["summary"]["parts"]
        .as_array()
        .ok_or_else(|| Error::Invalid("missing parts".into()))?;
    require(
        job.frame == r.frame
            && parts.len() == job.pieces.len() + 1
            && doc["summary"]["asset"] == job.asset,
        "inconsistent assembly",
    )?;
    for (i, p) in parts.iter().enumerate() {
        let id = job.pieces.get(i).map_or("body", |p| p.id.as_str());
        require(
            p["id"] == id && p["sha256"] == digest(&dir.join(format!("{id}.ply")))?,
            "part hash or identity mismatch",
        )?;
    }
    for (k, name) in [("sha256", "model.glb"), ("exploded_sha256", "exploded.glb")] {
        require(
            doc["scene"][k] == digest(&dir.join(name))?,
            "assembly GLB hash mismatch",
        )?;
    }
    for name in MAPS {
        require(
            doc["map_sha256"][name] == digest(&dir.join(format!("{name}.png")))?,
            "assembly map hash mismatch",
        )?;
    }
    if doc["history"][1]["operation"] == "refine.v1" {
        for name in EXTRA {
            require(
                doc["map_sha256"][name] == digest(&dir.join(format!("{name}.png")))?,
                "refinement map hash mismatch",
            )?;
        }
        require(
            doc["history"][1]["pattern_sha256"] == digest(&dir.join("patterns.json"))?,
            "pattern hash mismatch",
        )?;
    }
    Ok(doc)
}
const EXTRA: [&str; 3] = ["changes", "before", "evidence"];
const MAPS: [&str; 5] = ["depth", "rear", "support", "part", "completion"];

pub(crate) fn query(dir: &Path, frame: usize, x: usize, y: usize) -> Result<Value> {
    let doc = open(dir)?;
    let v: Report = serde_json::from_value(doc["reference"].clone())?;
    require(
        frame == v.frame && x < v.size[0] && y < v.size[1],
        "expected reference frame and valid pixel",
    )?;
    let k = y * v.size[0] + x;
    let read = |name: &str, n: usize| image(&dir.join(format!("{name}.png")), v.size, n);
    let id = read("part", 1)?[k] as usize;
    if id == 0 {
        return Ok(json!({"status":"background","frame":frame,"pixel":[x,y]}));
    }
    let part = &doc["summary"]["parts"][id - 1];
    require(part["id"].is_string(), "invalid part")?;
    let depth = |name: &str| -> Result<f32> {
        let buf = read(name, 2)?;
        Ok(u16::from_be_bytes([buf[2 * k], buf[2 * k + 1]]) as f32 / 20000.)
    };
    let front = depth("depth")?;
    let rear = depth("rear")?;
    let flags = read("completion", 3)?;
    let p = unproject(v.camera()?, Vec2::new(x as f32, y as f32), front);
    let seat = doc["history"][0]["settings"]["pieces"][id - 1]["inset"]
        .as_f64()
        .map(|t| front as f64 + t);
    let detail = if doc["history"][1]["operation"] == "refine.v1" {
        let ev = read("evidence", 3)?;
        let delta = read("changes", 2)?;
        json!({"oblique_views":ev[3*k],"motif_peers":ev[3*k+1],"depth_delta":(u16::from_be_bytes([delta[2*k],delta[2*k+1]])as f32-32768.)/4000000.})
    } else {
        Value::Null
    };
    Ok(
        json!({"status":"inferred_layer_sample","refinement":detail,"frame":frame,"pixel":[x,y],"xyz_relative":p.to_array(),
        "part":part["id"],"kind":part["kind"],"node":part["node"],"support_oblique":read("support",1)?[k],
        "front":front,"rear_of_assembly":rear,"designed_contact_depth":seat,
        "missing_parent_depth":flags[k*3]>0,"rear_completed":flags[k*3+1]>0}),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn component_contract() {
        for file in fs::read_dir("recipes").unwrap() {
            let mut job: Recipe =
                serde_json::from_slice(&fs::read(file.unwrap().path()).unwrap()).unwrap();
            job.validate(1920, 1080).unwrap();
            let copy: Recipe = serde_json::from_value(serde_json::to_value(&job).unwrap()).unwrap();
            assert_eq!(job.pieces[0].id, copy.pieces[0].id);
            job.pieces[0].inset = Some(-0.2);
            assert!(job.validate(1920, 1080).is_err());
            job.pieces[0].inset = None;
            job.pieces[0].id = "body".into();
            assert!(job.validate(1920, 1080).is_err());
        }
    }
    #[test]
    fn isolated_fragments() {
        let mut ids = vec![1; 144];
        ids[65] = 2;
        ids[66] = 2;
        ids[0..48].fill(2);
        ids[100] = 0;
        clean(&mut ids, 12, false);
        assert_eq!(ids[65], 1);
        assert_eq!(ids[0], 2);
        assert_eq!(ids[100], 0);
    }
}
