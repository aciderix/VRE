//! Editable openwork proposals in the coordinate system of a sculpted parent.
use super::*;
mod aperture;
pub mod fit;
mod weave;
mod wire;

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Filigree {
    pub asset: String,
    pub source_sha256: String,
    pub wires: Vec<Wire>,
    #[serde(default)]
    pub weave: bool,
    pub rims: Vec<Rim>,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Wire {
    pub guide: String,
    pub closed: bool,
    pub radius_px: f32,
    pub lift_px: f32,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Rim {
    pub opening: String,
    pub width_px: f32,
    pub thickness_px: f32,
}
impl Filigree {
    fn validate(&self) -> Result<()> {
        require(
            valid_id(&self.asset) && self.wires.len() <= 64 && self.rims.len() <= 8,
            "invalid filigree plan",
        )?;
        for (i, w) in self.wires.iter().enumerate() {
            require(
                valid_id(&w.guide)
                    && w.guide.len() <= 59
                    && (0.5..=6.).contains(&w.radius_px)
                    && (-8.0..=12.).contains(&w.lift_px)
                    && self.wires[..i].iter().all(|q| q.guide != w.guide),
                "invalid or duplicate guide",
            )?;
        }
        for (i, r) in self.rims.iter().enumerate() {
            require(
                valid_id(&r.opening)
                    && r.opening.len() <= 60
                    && (2.0..=32.).contains(&r.width_px)
                    && (1.0..=32.).contains(&r.thickness_px)
                    && self.rims[..i].iter().all(|q| q.opening != r.opening),
                "invalid or duplicate rim",
            )?;
        }
        Ok(())
    }
}

const SIDES: usize = 16;
fn phase(j: usize) -> f32 {
    std::f32::consts::TAU * j as f32 / SIDES as f32
}
fn bridge(m: &mut Mesh, n: usize, closed: bool) {
    for i in 0..n - usize::from(!closed) {
        for j in 0..SIDES {
            let k = (j + 1) % SIDES;
            let a = i * SIDES;
            let b = (i + 1) % n * SIDES;
            m.t.extend([[a + j, a + k, b + j], [a + k, b + k, b + j]]);
        }
    }
}

#[derive(Default)]
struct Layer {
    solids: Vec<(String, Mesh)>,
    parts: Vec<Value>,
    triangles: usize,
}
impl Layer {
    fn add(&mut self, dir: &Path, id: String, (mut m, mut data): (Mesh, Value)) -> Result<()> {
        self.triangles += m.t.len();
        require(self.triangles <= 1_000_000, "filigree budget exceeded")?;
        let topology = m.topology();
        require(
            topology["irregular_edges"] == 0
                && topology["degenerate"] == 0
                && m.p.iter().all(|p| p.is_finite()),
            "invalid openwork solid",
        )?;
        m.normals();
        m.matched.resize(m.p.len(), false);
        let path = dir.join("parts").join(format!("{id}.ply"));
        let index = self.solids.len();
        export::ply_file(
            &path,
            &m,
            &vec![
                Label {
                    part: index,
                    view: None
                };
                m.t.len()
            ],
        )?;
        data["id"] = json!(id);
        data["node"] = json!(index);
        data["triangles"] = json!(m.t.len());
        data["topology"] = topology;
        data["sha256"] = json!(digest(&path)?);
        self.parts.push(data);
        self.solids.push((id, m));
        Ok(())
    }
}

pub fn filigree(
    parent: &Path,
    sculpt: &Path,
    job: &Filigree,
    out: &Path,
    cancel: &AtomicBool,
) -> Result<Value> {
    job.validate()?;
    transaction(out, cancel, |dir| {
        let project = open_project(parent)?;
        let doc = rays::read(sculpt)?;
        let views = project["views"].as_array().unwrap();
        let inputs = doc["inputs"].as_array().unwrap();
        require(
            doc["history"][1]["operation"] == "sculpt.v1"
                && doc["history"][0]["project_sha256"] == digest(&parent.join("project.json"))?
                && doc["summary"]["asset"] == job.asset
                && project["source"]["sha256"] == job.source_sha256
                && inputs.len() == views.len()
                && inputs
                    .first()
                    .is_some_and(|s| s["camera"] == doc["reference"])
                && views
                    .iter()
                    .all(|v| inputs.iter().any(|q| q["camera"] == *v)),
            "incompatible filigree parents",
        )?;
        let r: Report = serde_json::from_value(doc["reference"].clone())?;
        let v = load(parent, &r)?;
        let anchor = parent.join(&r.id);
        let mask = image(&anchor.join("mask.png"), r.size, 1)?;
        let holes = aperture::analyze(parent, &doc, &v, &mask, cancel)?;
        let mut preview = v.rgb.clone();
        let mut gaps = vec![];
        for h in &holes {
            for &i in &h.cells {
                preview[i * 3..i * 3 + 3].copy_from_slice(if h.supported() {
                    &[14, 195, 171]
                } else {
                    &[242, 136, 50]
                });
            }
            gaps.push(h.record(v.w));
        }
        let path = sculpt.join("curves.json");
        require(path.metadata()?.len() <= 32_000_000, "oversized curves")?;
        let curves: Vec<wire::Curve> = serde_json::from_slice(&fs::read(path)?)?;
        let mut layer = Layer::default();
        fs::create_dir(dir.join("parts"))?;
        let mut weaving = weave::Weave::default();
        for w in &job.wires {
            checkpoint(cancel)?;
            let line = curves
                .iter()
                .find(|c| c.id == w.guide)
                .ok_or_else(|| Error::Invalid(format!("missing guide {}", w.guide)))?;
            let solid = wire::sweep(&v, line, w, job.weave.then_some(&mut weaving), cancel)
                .map_err(|e| Error::Invalid(format!("{}: {e}", w.guide)))?;
            layer.add(dir, format!("wire-{}", w.guide), solid)?;
        }
        for rim in &job.rims {
            checkpoint(cancel)?;
            let h = holes
                .iter()
                .find(|h| h.id == rim.opening)
                .ok_or_else(|| Error::Invalid("unknown opening".into()))?;
            layer.add(
                dir,
                format!("rim-{}", rim.opening),
                aperture::rim(&v, h, &mask, rim)?,
            )?;
        }
        let mut hashes = json!({});
        if !layer.solids.is_empty() {
            export::filigree_glb(dir, &layer.solids, cancel)?;
            hashes["model.glb"] = json!(digest(&dir.join("model.glb"))?);
        }
        fs::write(
            dir.join("preview.png"),
            render::png_bytes(v.w, v.h, 3, &preview)?,
        )?;
        fs::write(
            dir.join("details.json"),
            serde_json::to_vec(&json!({"openings":gaps,"parts":layer.parts}))?,
        )?;
        for name in ["details.json", "preview.png"] {
            hashes[name] = json!(digest(&dir.join(name))?);
        }
        let ids = layer.solids.iter().map(|p| &p.0).collect::<Vec<_>>();
        let summary = json!({
            "operation":"filigree.v1", "asset":job.asset,
            "candidates":holes.len(),
            "supported":holes.iter().filter(|h|h.supported()).count(),
            "openings":holes.iter().map(|h|json!({"id":h.id,"class":h.class()})).collect::<Vec<_>>(),
            "wires":job.wires.len(), "rims":job.rims.len(),
            "parts":ids, "triangles":layer.triangles,
            "warnings":["relative_scale","mask_agreement_only","designed_sections","contacts_unverified"]
        });
        let manifest = json!({
            "schema_version":1, "engine":env!("CARGO_PKG_VERSION"), "summary":summary,
            "reference":doc["reference"], "inputs":inputs, "sha256":hashes,
            "history":[{
                "id":"op-1","operation":"filigree.v1","plan":job,
                "sculpt_sha256":digest(&sculpt.join("volume.json"))?,
                "project_sha256":doc["history"][0]["project_sha256"],
                "source_png_sha256":digest(&anchor.join("source.png"))?,
                "depth_sha256":digest(&anchor.join("depth.png"))?
            }]
        });
        fs::write(
            dir.join("filigree.json"),
            serde_json::to_vec_pretty(&manifest)?,
        )?;
        Ok(summary)
    })
}

pub(super) fn read(dir: &Path) -> Result<(Value, Value)> {
    let read_json = |name: &str, limit| -> Result<Value> {
        let path = dir.join(name);
        require(path.metadata()?.len() <= limit, "oversized filigree data")?;
        Ok(serde_json::from_slice(&fs::read(path)?)?)
    };
    let doc = read_json("filigree.json", 1_000_000)?;
    let op = &doc["history"][0];
    require(
        doc["schema_version"] == 1 && op["operation"] == "filigree.v1",
        "unknown filigree schema",
    )?;
    let plan: Filigree = serde_json::from_value(op["plan"].clone())?;
    plan.validate()?;
    for name in ["details.json", "preview.png", "model.glb"] {
        if name == "model.glb" && plan.wires.is_empty() && plan.rims.is_empty() {
            continue;
        }
        require(
            doc["sha256"][name] == digest(&dir.join(name))?,
            "invalid filigree hash",
        )?;
    }
    let details = read_json("details.json", 64_000_000)?;
    let summary = &doc["summary"];
    let operation = if doc["history"][1]["operation"] == "fit.v1" {
        let settings: fit::Fit = serde_json::from_value(doc["history"][1]["settings"].clone())?;
        settings.validate()?;
        require(
            doc["sha256"]["assembled.glb"] == digest(&dir.join("assembled.glb"))?,
            "assembled GLB hash mismatch",
        )?;
        require(
            settings.asset == plan.asset
                && doc["history"].as_array().is_some_and(|ops| ops.len() == 2),
            "invalid fit history",
        )?;
        "fit.v1"
    } else {
        require(
            doc["history"].as_array().is_some_and(|ops| ops.len() == 1),
            "unrecognized filigree history",
        )?;
        "filigree.v1"
    };
    require(
        summary["operation"] == operation
            && summary["asset"] == plan.asset
            && summary["wires"] == plan.wires.len()
            && summary["rims"] == plan.rims.len(),
        "inconsistent filigree summary",
    )?;
    let parts = details["parts"]
        .as_array()
        .ok_or_else(|| Error::Invalid("missing parts".into()))?;
    require(
        parts.len() == plan.wires.len() + plan.rims.len()
            && summary["parts"]
                .as_array()
                .is_some_and(|ids| ids.len() == parts.len())
            && details["openings"]
                .as_array()
                .is_some_and(|gaps| summary["candidates"] == gaps.len() && gaps.len() <= 512),
        "inconsistent filigree",
    )?;
    for (i, q) in parts.iter().enumerate() {
        let id = q["id"].as_str().unwrap_or_default();
        let expected = if let Some(w) = plan.wires.get(i) {
            format!("wire-{}", w.guide)
        } else {
            format!("rim-{}", plan.rims[i - plan.wires.len()].opening)
        };
        require(
            expected == id
                && q["node"] == i
                && summary["parts"][i] == id
                && q["sha256"] == digest(&dir.join("parts").join(format!("{id}.ply")))?,
            "invalid part hash or id",
        )?;
    }
    Ok((doc, details))
}

pub(crate) fn inspect_layer(dir: &Path) -> Result<Value> {
    Ok(read(dir)?.0["summary"].take())
}

pub fn detail(dir: &Path, id: &str) -> Result<Value> {
    let (doc, details) = read(dir)?;
    for group in ["openings", "parts"] {
        if let Some(item) = details[group]
            .as_array()
            .unwrap()
            .iter()
            .find(|q| q["id"] == id)
        {
            return Ok(
                json!({"asset":doc["summary"]["asset"],"reference":doc["reference"],"detail":item}),
            );
        }
    }
    Err(Error::Invalid("unknown detail".into()))
}
