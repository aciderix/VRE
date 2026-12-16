//! Independent, textured side and rear surface studies in the sculpture's frame.
pub mod bind;
use super::*;
mod matching;
mod records;
mod surface;
pub use records::strand;
pub(crate) use records::{inspect, query};

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Facets {
    pub asset: String,
    pub source_sha256: String,
    pub step_px: usize,
    pub views: Vec<Facet>,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Facet {
    pub id: String,
    pub frame: usize,
}
impl Facets {
    fn validate(&self) -> Result<()> {
        require(
            valid_id(&self.asset)
                && (1..=4).contains(&self.step_px)
                && (1..=6).contains(&self.views.len()),
            "invalid asset, step_px (1..4) or views (1..6)",
        )?;
        for (i, v) in self.views.iter().enumerate() {
            require(
                valid_id(&v.id)
                    && v.id != "body"
                    && v.id != self.asset
                    && self.views[..i]
                        .iter()
                        .all(|other| v.id != other.id && v.frame != other.frame),
                "invalid or duplicate facet",
            )?;
        }
        Ok(())
    }
}

fn input(project: &Path, r: &Report, doc: &Value) -> Result<(View, Value)> {
    let mut v = load(project, r)?;
    let dir = project.join(&r.id);
    let hash = digest(&dir.join("mask.png"))?;
    require(
        doc["inputs"]
            .as_array()
            .unwrap()
            .iter()
            .any(|q| q["frame"] == r.frame && q["mask_sha256"] == hash),
        "facet mask mismatch",
    )?;
    let mask = image(&dir.join("mask.png"), r.size, 1)?;
    for (z, m) in v.z.iter_mut().zip(mask) {
        if m == 0 {
            *z = f32::INFINITY;
        }
    }
    v.grey = v
        .rgb
        .as_chunks::<3>()
        .0
        .iter()
        .map(|&[r, g, b]| ((77 * r as u32 + 150 * g as u32 + 29 * b as u32 + 128) >> 8) as u8)
        .collect();
    Ok((
        v,
        json!({"frame":r.frame,"mask_sha256":hash,"source_sha256":digest(&dir.join("source.png"))?,
        "depth_sha256":digest(&dir.join("depth.png"))?}),
    ))
}

pub fn build(
    project: &Path,
    sculpt: &Path,
    plan: &Facets,
    out: &Path,
    cancel: &AtomicBool,
) -> Result<Value> {
    plan.validate()?;
    transaction(out, cancel, |dir| {
        let p = open_project(project)?;
        let doc = rays::read(sculpt)?;
        require(
            doc["history"][1]["operation"] == "sculpt.v1"
                && p["history"][1]["operation"] == "tsdf.v1"
                && doc["history"][0]["project_sha256"] == digest(&project.join("project.json"))?
                && p["source"]["sha256"] == plan.source_sha256
                && doc["summary"]["asset"] == plan.asset,
            "incompatible facet parents",
        )?;
        let views: Vec<Report> = serde_json::from_value(p["views"].clone())?;
        let cameras = views
            .iter()
            .map(Report::camera)
            .collect::<Result<Vec<_>>>()?;
        let size = views[0].size;
        let step = plan.step_px;
        require(
            views
                .iter()
                .enumerate()
                .all(|(i, r)| r.size == size && views[..i].iter().all(|q| q.frame != r.frame))
                && size[0].div_ceil(step) * size[1].div_ceil(step) * plan.views.len() <= 6_500_000,
            "duplicate cameras, inconsistent size or excessive grid",
        )?;
        let mut meshes = vec![];
        let mut owners = vec![];
        let parts = doc["summary"]["parts"].as_array().unwrap();
        let mut total = 0;
        for (i, part) in parts.iter().enumerate() {
            let id = part["id"].as_str().unwrap_or_default();
            require(
                valid_id(id) && part["node"] == i + 1 && owners.iter().all(|q| q != id),
                "invalid sculpt part",
            )?;
            let path = if i + 1 == parts.len() {
                sculpt.join("surface.ply")
            } else {
                sculpt.join("parts").join(format!("{id}.ply"))
            };
            let mesh = overlap::load(&path, part, cancel)?.mesh;
            total += mesh.t.len();
            require(total <= 5_000_000, "oversized sculpt")?;
            meshes.push(mesh);
            owners.push(id.to_owned());
        }
        let mut anchors = vec![];
        let mut mesh = Mesh::default();
        let mut labels = vec![];
        let mut reports = vec![];
        let mut sources = vec![];
        let mut curves = vec![];
        let mut hashes = json!({});
        for (i, spec) in plan.views.iter().enumerate() {
            checkpoint(cancel)?;
            let index = views
                .iter()
                .position(|v| v.frame == spec.frame)
                .ok_or_else(|| Error::Invalid("unknown facet frame".into()))?;
            let (mut anchor, source) = input(project, &views[index], &doc)?;
            let selected = matching::select(anchor.cam, &cameras)?;
            let mut neighbors = vec![];
            let mut inputs = vec![];
            for row in &selected {
                let (mut neighbor, info) = input(project, &views[row.index], &doc)?;
                neighbor.rgb = vec![];
                neighbors.push(neighbor);
                inputs.push(
                    json!({"camera":p["views"][row.index],"relative_deg":row.angle,"hashes":info}),
                );
            }
            let fields = neighbors
                .iter()
                .map(|q| matching::Field::estimate(&anchor, q, cancel))
                .collect::<Result<Vec<_>>>()?;
            let mut cells = matching::grid(&anchor, &neighbors, &fields, step, cancel)?;
            drop(neighbors);
            let decision = matching::review(&mut cells);
            surface::associate(&anchor, step, &mut cells, &meshes, cancel)?;
            let strands = surface::strands(&anchor, step, &cells, &owners, cancel)?;
            let count = surface::tessellate(&anchor, step, &cells, &mut mesh)?;
            labels.resize(
                mesh.t.len(),
                Label {
                    view: Some(i),
                    part: i,
                },
            );
            let target = dir.join(&views[index].id);
            fs::create_dir(&target)?;
            let mut stats = records::save(&target, &anchor, step, &cells)?;
            stats["decision"] = json!(decision);
            stats["id"] = json!(spec.id);
            stats["frame"] = json!(spec.frame);
            stats["triangles"] = json!(count);
            stats["strands"] = json!(strands.len());
            stats["bracketed"] = json!(selected[0].angle * selected[1].angle < 0.);
            reports.push(stats);
            curves.extend(strands);
            for name in records::FILES {
                hashes[format!("{}/{name}", views[index].id)] = json!(digest(&target.join(name))?);
            }
            sources.push(json!({"camera":p["views"][index],"hashes":source,"neighbors":inputs}));
            anchor.z = vec![];
            anchor.grey = vec![];
            anchors.push(anchor);
        }
        drop(meshes);
        checkpoint(cancel)?;
        mesh.normals();
        let settings = Settings {
            name: plan.asset.clone(),
            parts: plan
                .views
                .iter()
                .map(|v| Region {
                    id: v.id.clone(),
                    min: [-4.; 3],
                    max: [4.; 3],
                    outline_xy: vec![],
                })
                .collect(),
            ..Settings::default()
        };
        export::glb(dir, &mesh, &anchors, &labels, &settings, cancel)?;
        export::ply(dir, &mesh, &labels)?;
        fs::write(dir.join("strands.json"), serde_json::to_vec(&curves)?)?;
        for name in records::COMMON {
            hashes[name] = json!(digest(&dir.join(name))?);
        }
        let summary = json!({"operation":"facets.v1","asset":plan.asset,"views":reports,
            "vertices":mesh.p.len(),"triangles":mesh.t.len(),"strands":curves.len(),
            "warnings":["relative_scale","open_overlapping_patches","depth_prior_shared_by_views","tentative_parent_links"]});
        let manifest = json!({"schema_version":1,"engine":env!("CARGO_PKG_VERSION"),"summary":summary,
           "owners":owners,"inputs":sources,"sha256":hashes,"history":[{"id":"op-1","operation":"facets.v1",
           "plan":plan,"sculpt_sha256":digest(&sculpt.join("volume.json"))?,"project_sha256":doc["history"][0]["project_sha256"]}]});
        let bytes = serde_json::to_vec_pretty(&manifest)?;
        fs::write(dir.join("facets.json"), &bytes)?;
        Ok(serde_json::from_slice::<Value>(&bytes)?["summary"].take())
    })
}
