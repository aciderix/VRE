//! Attach measured fragments to sculpted triangles and prepare a reversible morph.
use super::*;
use std::collections::{BTreeMap, HashSet};
mod solve;

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Binding {
    pub asset: String,
    pub max_move_px: f32,
    pub min_gain: f32,
    pub max_gap_px: f32,
}

impl Binding {
    fn validate(&self) -> Result<()> {
        require(
            valid_id(&self.asset)
                && (0.01..=1.).contains(&self.max_move_px)
                && (0.0..=0.5).contains(&self.min_gain)
                && (0.1..=4.).contains(&self.max_gap_px),
            "invalid binding plan",
        )
    }
}

#[derive(Deserialize)]
struct Line {
    id: String,
    frame: usize,
    owner: String,
    points: Vec<Source>,
}
#[derive(Deserialize)]
struct Source {
    pixel: [f32; 2],
    position: [f32; 3],
    parent_triangle: usize,
}

#[derive(Serialize)]
struct Anchor {
    pixel: [f32; 2],
    triangle: usize,
    bary: [f32; 3],
    observed: [f32; 3],
    before: [f32; 3],
    after: [f32; 3],
    check: Option<[f32; 2]>,
    gap_px: f32,
    final_gap_px: f32,
    driver: bool,
}
#[derive(Serialize)]
struct Guide {
    id: String,
    owner: String,
    frame: usize,
    points: Vec<Anchor>,
    gain: Option<f32>,
    decision: &'static str,
}

struct Part {
    id: String,
    mesh: Mesh,
}

fn bary(cam: Camera, pixel: Vec2, tri: [Vec3; 3]) -> Result<Vec3> {
    let [a, b, c] = tri.map(|p| cam.project(p));
    let (u, v, q) = (b - a, c - a, pixel - a);
    let area = u.perp_dot(v);
    require(area.abs() >= 1e-8, "edge-on anchor")?;
    let (b, c) = (q.perp_dot(v) / area, u.perp_dot(q) / area);
    let w = Vec3::new(1. - b - c, b, c);
    require(w.min_element() >= -1.1e-5, "anchor outside parent triangle")?;
    let w = w.max(Vec3::ZERO);
    Ok(w / w.element_sum())
}
fn blend(p: [Vec3; 3], w: Vec3) -> Vec3 {
    p[0] * w.x + p[1] * w.y + p[2] * w.z
}

fn guides(
    dir: &Path,
    doc: &Value,
    plan: &Facets,
    parts: &[Part],
    cfg: &Binding,
    cancel: &AtomicBool,
) -> Result<Vec<Guide>> {
    let path = dir.join("strands.json");
    require(path.metadata()?.len() <= 64_000_000, "oversized strands")?;
    let lines: Vec<Line> = serde_json::from_slice(&fs::read(path)?)?;
    require(
        lines.len() <= 10000 && lines.iter().map(|q| q.points.len()).sum::<usize>() <= 100000,
        "binding sample budget",
    )?;
    let mut ids = HashSet::new();
    let mut out = vec![];
    for (i, spec) in plan.views.iter().enumerate() {
        let r: Report = serde_json::from_value(doc["inputs"][i]["camera"].clone())?;
        let cam = r.camera()?;
        let step = plan.step_px;
        let [w, h] = r.size.map(|k| k.div_ceil(step));
        let path = dir.join(&r.id).join("samples.bin");
        require(
            path.metadata()?.len() == (w * h * records::N) as u64,
            "bad samples",
        )?;
        let data = fs::read(path)?;
        for q in lines.iter().filter(|q| q.frame == spec.frame) {
            checkpoint(cancel)?;
            require(
                q.points.len() >= 4 && valid_id(&q.id) && ids.insert(&q.id),
                "invalid strand",
            )?;
            let k = parts
                .iter()
                .position(|p| p.id == q.owner)
                .ok_or_else(|| Error::Invalid("unknown owner".into()))?;
            let m = &parts[k].mesh;
            let mut points = vec![];
            for p in &q.points {
                let [x, y] = p.pixel.map(|x| x as usize);
                require(
                    x < r.size[0]
                        && y < r.size[1]
                        && p.pixel == [x as f32, y as f32]
                        && x % step == 0
                        && y % step == 0,
                    "invalid source pixel",
                )?;
                let start = (y / step * w + x / step) * records::N;
                let c = records::decode(data[start..start + records::N].try_into().unwrap())?;
                let t = p.parent_triangle;
                let uv = Vec2::from(p.pixel);
                let obs = Vec3::from(p.position);
                require(
                    c.state == 4
                        && c.part as usize == k + 1
                        && t == c.tri as usize
                        && t < m.t.len()
                        && unproject(cam, uv, c.z(cam.scale)).distance(obs) * cam.scale < 0.002
                        && c.check
                            .is_none_or(|a| a.iter().all(|v| (-1.0..=1.).contains(v))),
                    "inconsistent strand evidence",
                )?;
                let tri = m.t[t].map(|j| m.p[j]);
                let weights = bary(cam, uv, tri)?;
                let base = blend(tri, weights);
                let gap = base.distance(obs) * cam.scale;
                let driver =
                    c.check.is_some_and(|[a, b]| b - a > cfg.min_gain) && gap <= cfg.max_gap_px;
                points.push(Anchor {
                    pixel: p.pixel,
                    triangle: t,
                    bary: weights.to_array(),
                    observed: p.position,
                    before: base.to_array(),
                    after: base.to_array(),
                    gap_px: gap,
                    final_gap_px: gap,
                    check: c.check,
                    driver,
                });
            }
            let scores: Vec<_> = points
                .iter()
                .filter_map(|p| p.check.map(|[a, b]| b - a))
                .collect();
            let gain =
                (!scores.is_empty()).then(|| scores.iter().sum::<f32>() / scores.len() as f32);
            let decision = if scores.len() * 2 < points.len() {
                "few_checks"
            } else if gain.unwrap_or_default() <= cfg.min_gain {
                "weak_gain"
            } else if points.iter().filter(|p| p.driver).count() < 2 {
                "few_drivers"
            } else {
                "eligible"
            };
            out.push(Guide {
                id: q.id.clone(),
                owner: q.owner.clone(),
                frame: q.frame,
                points,
                gain,
                decision,
            });
        }
    }
    require(
        out.len() == lines.len() && doc["summary"]["strands"] == out.len(),
        "missing strand",
    )?;
    Ok(out)
}

fn load_parts(
    sculpt: &Path,
    fit: &Path,
    sc: &Value,
    details: &Value,
    cancel: &AtomicBool,
) -> Result<Vec<Part>> {
    let parents = sc["summary"]["parts"]
        .as_array()
        .ok_or_else(|| Error::Invalid("missing sculpture parts".into()))?;
    let ornaments = details["parts"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|p| p["fit"]["decision"] == "include");
    let mut parts: Vec<Part> = vec![];
    let mut count = 0;
    for (k, v) in parents.iter().chain(ornaments).enumerate() {
        let id = v["id"].as_str().unwrap_or_default();
        require(
            valid_id(id) && parts.iter().all(|p| p.id != id),
            "invalid binding part",
        )?;
        let root = if k < parents.len() { sculpt } else { fit };
        let path = if k + 1 == parents.len() {
            sculpt.join("surface.ply")
        } else {
            root.join("parts").join(format!("{id}.ply"))
        };
        let mesh = overlap::load(&path, v, cancel)?.mesh;
        count += mesh.t.len();
        require(count <= 6_000_000, "binding triangle budget")?;
        parts.push(Part {
            id: id.to_owned(),
            mesh,
        });
    }
    Ok(parts)
}

pub fn build(
    sculpt: &Path,
    fit: &Path,
    facets: &Path,
    cfg: &Binding,
    out: &Path,
    cancel: &AtomicBool,
) -> Result<Value> {
    cfg.validate()?;
    transaction(out, cancel, |dir| {
        let sc = rays::read(sculpt)?;
        let (f, details) = filigree::read(fit)?;
        let (d, plan) = records::read(facets)?;
        let key = digest(&sculpt.join("volume.json"))?;
        require(
            sc["history"][1]["operation"] == "sculpt.v1"
                && f["summary"]["operation"] == "fit.v1"
                && sc["summary"]["asset"] == cfg.asset
                && f["summary"]["asset"] == cfg.asset
                && plan.asset == cfg.asset
                && f["history"][0]["sculpt_sha256"] == key
                && d["history"][0]["sculpt_sha256"] == key
                && d["history"][0]["project_sha256"] == f["history"][0]["project_sha256"],
            "incompatible binding parents",
        )?;
        let parts = load_parts(sculpt, fit, &sc, &details, cancel)?;
        let names = parts.iter().map(|p| &p.id).collect::<Vec<_>>();
        let count = sc["summary"]["parts"].as_array().unwrap().len();
        require(
            f["summary"]["assembled_parts"] == parts.len() && d["owners"] == json!(&names[..count]),
            "incorrect assembly members",
        )?;
        let scale = d["inputs"][0]["camera"]["size"][1].as_u64().unwrap() as f32;
        require(
            d["inputs"]
                .as_array()
                .unwrap()
                .iter()
                .all(|v| v["camera"]["size"][1] == scale as usize),
            "inconsistent scale",
        )?;
        let mut lines = guides(facets, &d, &plan, &parts, cfg, cancel)?;
        let mut edits = BTreeMap::new();
        let mut reports = vec![];
        for (i, part) in parts.iter().enumerate().take(count) {
            if lines.iter().any(|q| q.owner == part.id) {
                let (changes, report) = solve::transfer(&parts, i, &mut lines, scale, cfg, cancel)?;
                if !changes.is_empty() {
                    edits.insert(part.id.clone(), changes);
                }
                reports.push(report);
            }
        }
        let mut decisions = BTreeMap::new();
        for q in &lines {
            *decisions.entry(q.decision).or_insert(0usize) += 1;
        }
        let points = lines.iter().flat_map(|q| &q.points);
        let summary = json!({"asset":cfg.asset,"operation":"bind.v1","height_px":scale as usize,"strands":lines.len(),
            "anchors":points.clone().count(),"drivers":points.filter(|p|p.driver).count(),"decisions":decisions,
            "edited_parts":edits.len(),"parts":reports,"warnings":["relative_scale","candidate_correspondences","shared_depth_prior","no_hidden_completion"]});
        let mut hashes = json!({});
        for (name, data) in [
            ("changes.json", serde_json::to_vec(&edits)?),
            ("anchors.json", serde_json::to_vec(&lines)?),
        ] {
            require(data.len() <= 64_000_000, "binding data budget")?;
            fs::write(dir.join(name), data)?;
            hashes[name] = json!(digest(&dir.join(name))?);
        }
        let doc = json!({"schema_version":1,"engine":env!("CARGO_PKG_VERSION"),"history":[{"id":"op-1","operation":"bind.v1",
            "plan":cfg,"sculpt_sha256":key,"facets_sha256":digest(&facets.join("facets.json"))?,
            "fit_sha256":digest(&fit.join("filigree.json"))?,"assembled_sha256":f["sha256"]["assembled.glb"]}],
            "nodes":names,"sha256":hashes,"summary":summary});
        fs::write(dir.join("binding.json"), serde_json::to_vec_pretty(&doc)?)?;
        Ok(summary)
    })
}

fn read(dir: &Path) -> Result<Value> {
    let path = dir.join("binding.json");
    require(path.metadata()?.len() < 1_000_000, "oversized binding")?;
    let doc: Value = serde_json::from_slice(&fs::read(path)?)?;
    let job: Binding = serde_json::from_value(doc["history"][0]["plan"].clone())?;
    job.validate()?;
    require(
        doc["schema_version"] == 1
            && doc["history"][0]["operation"] == "bind.v1"
            && doc["summary"]["operation"] == "bind.v1"
            && doc["summary"]["asset"] == job.asset,
        "invalid binding",
    )?;
    for name in ["anchors.json", "changes.json"] {
        let path = dir.join(name);
        require(
            path.metadata()?.len() <= 64_000_000 && doc["sha256"][name] == digest(&path)?,
            "invalid binding data",
        )?;
    }
    Ok(doc)
}

pub fn anchor(dir: &Path, id: &str) -> Result<Value> {
    let doc = read(dir)?;
    let lines: Vec<Value> = serde_json::from_slice(&fs::read(dir.join("anchors.json"))?)?;
    let q = lines
        .into_iter()
        .find(|q| q["id"] == id)
        .ok_or_else(|| Error::Invalid("unknown anchor".into()))?;
    Ok(json!({"asset":doc["summary"]["asset"],"guide":q}))
}

pub(crate) fn inspect(dir: &Path) -> Result<Value> {
    if dir.join("binding.json").is_file() {
        return Ok(read(dir)?["summary"].take());
    }
    let path = dir.join("morph.json");
    require(path.metadata()?.len() < 1_000_000, "oversized morph")?;
    let doc: Value = serde_json::from_slice(&fs::read(path)?)?;
    require(
        doc["schema_version"] == 1
            && doc["summary"]["operation"] == "morph.v1"
            && doc["history"][0]["operation"] == "morph.v1"
            && doc["sha256"]["model.glb"] == digest(&dir.join("model.glb"))?,
        "invalid morph",
    )?;
    Ok(doc["summary"].clone())
}

pub fn morph(fit: &Path, binding: &Path, out: &Path, cancel: &AtomicBool) -> Result<Value> {
    transaction(out, cancel, |dir| {
        let doc = read(binding)?;
        let h = &doc["history"][0];
        let model = fit.join("assembled.glb");
        require(
            h["fit_sha256"] == digest(&fit.join("filigree.json"))?
                && h["assembled_sha256"] == digest(&model)?,
            "incompatible fitted assembly",
        )?;
        let nodes: Vec<String> = serde_json::from_value(doc["nodes"].clone())?;
        let edits = serde_json::from_slice(&fs::read(binding.join("changes.json"))?)?;
        let path = dir.join("model.glb");
        let applied = export::morph(&path, &model, &nodes, &edits, cancel)?;
        let summary = json!({"asset":doc["summary"]["asset"],"operation":"morph.v1","nodes":nodes.len(),"morphs":applied});
        let result = json!({"schema_version":1,"engine":env!("CARGO_PKG_VERSION"),"history":[{"id":"op-1","operation":"morph.v1",
            "binding_sha256":digest(&binding.join("binding.json"))?,"assembled_sha256":h["assembled_sha256"]}],
            "sha256":{"model.glb":digest(&path)?},"summary":summary});
        fs::write(dir.join("morph.json"), serde_json::to_vec_pretty(&result)?)?;
        Ok(summary)
    })
}
