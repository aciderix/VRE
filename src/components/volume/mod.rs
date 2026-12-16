//! A separate, non-destructive multi-interval reconstruction of one named component.
use super::*;
mod art;
pub mod facets;
mod filigree;
pub use filigree::fit;
pub(crate) use filigree::inspect_layer;
pub use filigree::{Filigree, Rim, Wire, detail, filigree};
mod overlap;
mod rays;
mod trace;
pub use art::{Stroke, Study};
pub use overlap::{overlap, piece};
pub(crate) use rays::{inspect, query};
pub use trace::{feature, interpret, trace};

#[derive(Serialize, Deserialize, Clone)]
#[serde(deny_unknown_fields)]
pub struct Job {
    pub part: String,
    pub step_px: usize,
    pub votes: usize,
    pub margin_px: f32,
}
impl Job {
    fn validate(&self) -> Result<()> {
        require(
            valid_id(&self.part)
                && (1..=8).contains(&self.step_px)
                && (2..=5).contains(&self.votes)
                && (0.0..=20.).contains(&self.margin_px),
            "invalid part, step_px (1..8), votes (2..5) or margin_px (0..20)",
        )
    }
}

struct Layers {
    front: Vec<f32>,
    rear: Vec<f32>,

    size: [usize; 2],
}

impl Layers {
    fn load(dir: &Path, recipe: &Recipe, size: [usize; 2], part: &str) -> Result<Self> {
        let ids = image(&dir.join("part.png"), size, 1)?;
        let read = |name: &str| -> Result<Vec<f32>> {
            Ok(image(&dir.join(name), size, 2)?
                .as_chunks::<2>()
                .0
                .iter()
                .map(|&s| u16::from_be_bytes(s) as f32 / 20000.)
                .collect())
        };
        let mut front = read("depth.png")?;
        let mut rear = read("rear.png")?;

        for (i, &id) in ids.iter().enumerate() {
            require(
                id as usize <= recipe.pieces.len() + 1,
                "invalid component index",
            )?;
            let p = recipe.pieces.get((id as usize).wrapping_sub(1));
            let inset = p.and_then(|p| p.inset);
            let owner = p
                .filter(|_| inset.is_none())
                .map_or("body", |p| p.id.as_str());
            if id == 0 || owner != part {
                front[i] = 0.;
                rear[i] = 0.;
                continue;
            }
            front[i] += inset.unwrap_or(0.);

            require(front[i] > 0. && rear[i] > front[i], "invalid volume bounds")?;
        }
        Ok(Self { front, rear, size })
    }
}

// One sample per distinct camera direction. Outside the image is unknown.
// The kth smallest signed silhouette distance tolerates k-1 conflicting masks.
fn clearance(p: Vec3, masks: &[&View], job: &Job, band: f32) -> f32 {
    let mut least = [band; 5];
    for v in masks {
        let q = v.cam.project(p);
        if q.x < 0. || q.y < 0. || q.x >= (v.w - 1) as f32 || q.y >= (v.h - 1) as f32 {
            continue;
        }
        let mut d = v.distance(q) + job.margin_px;
        if d < least[job.votes - 1] {
            for s in &mut least[..job.votes] {
                if d < *s {
                    std::mem::swap(&mut d, s);
                }
            }
            if least[job.votes - 1] <= -band {
                return -band;
            }
        }
    }
    least[job.votes - 1]
}

// Keep the anchor relief when a rotating feature contradicts the other
// silhouettes. Do not turn a rejected front into a detached, thin sheet.
// A cut starts only after reaching a compatible solid band. Without such
// a band, keep a short backing explicitly classified as completion.
fn anchor_front(
    d: &mut [f32],
    dims: [usize; 3],
    layer: &Layers,
    origin: Vec3,
    step: usize,
    cancel: &AtomicBool,
) -> Result<([usize; 2], Vec<u8>)> {
    let [nx, ny, nz] = dims;
    let [w, h] = layer.size;
    let mut counts = [0; 2];
    let mut flags = vec![0; w * h];
    let size = step as f32;
    for y in 2..ny - 2 {
        checkpoint(cancel)?;
        for x in 2..nx - 2 {
            let u = (origin.x + x as f32 * size) as usize;
            let v = (origin.y + y as f32 * size) as usize;
            if u >= w || v >= h {
                continue;
            }
            let i = v * w + u;
            if layer.front[i] == 0. {
                continue;
            }
            let front = layer.front[i] * h as f32;
            let rear = layer.rear[i] * h as f32;
            let begin = ((front - origin.z) / size).floor() as usize;
            let k = |z: usize| (z * ny + y) * nx + x;
            let end = (begin + 1..nz - 1).find(|&j| d[k(j)] > 0. && d[k(j + 1)] > 0.);
            let mut state = 85;
            let limit = match end {
                Some(z) => {
                    if z > begin + 1 {
                        state = 170;
                        counts[0] += 1;
                    }
                    z + 1
                }
                None => {
                    state = 255;
                    counts[1] += 1;
                    (begin + 4).min(nz - 2)
                }
            };
            for py in v.saturating_sub((step - 1) / 2)..=(v + step / 2).min(h - 1) {
                for px in u.saturating_sub((step - 1) / 2)..=(u + step / 2).min(w - 1) {
                    flags[py * w + px] = state;
                }
            }
            for z in begin..=limit {
                let depth = origin.z + z as f32 * size;
                let bound = (depth - front).min(rear - depth).clamp(-size, size);
                d[k(z)] = bound;
            }
        }
    }
    Ok((counts, flags))
}

// A dual cell may contain disconnected boundary loops, even after the
// checkerboard edge fix. Walk each oriented vertex link exactly once and
// give additional cycles independent vertices before relaxing their positions.
fn split_fans(mesh: &mut Mesh, cancel: &AtomicBool) -> Result<usize> {
    let n = mesh.p.len();
    let mut links = vec![Vec::<u32>::new(); n];
    for (f, t) in mesh.t.iter().enumerate() {
        for (corner, &i) in t.iter().enumerate() {
            links[i].push((3 * f + corner) as u32);
        }
    }
    for (i, mut fan) in links.into_iter().enumerate() {
        if i % 16384 == 0 {
            checkpoint(cancel)?;
        }
        let mut first = true;
        while let Some(k) = fan.pop() {
            let index = if first {
                i
            } else {
                mesh.p.push(mesh.p[i]);
                mesh.p.len() - 1
            };
            first = false;
            let mut k = k as usize;
            let start = mesh.t[k / 3][(k + 1) % 3];
            loop {
                mesh.t[k / 3][k % 3] = index;
                let end = mesh.t[k / 3][(k + 2) % 3];
                if end == start {
                    break;
                }
                let pos = fan
                    .iter()
                    .position(|&q| mesh.t[q as usize / 3][(q as usize + 1) % 3] == end)
                    .ok_or_else(|| Error::Invalid("open or misoriented vertex link".into()))?;
                k = fan.swap_remove(pos) as usize;
            }
        }
    }
    Ok(mesh.p.len() - n)
}

// A background silhouette gives no evidence for a completely sealed void.
// Suppress such shells and small isolated fragments created by disagreement.
fn filter_shells(mesh: &mut Mesh, cancel: &AtomicBool) -> Result<Value> {
    let adj = mesh.neighbors();
    let mut group = vec![usize::MAX; mesh.p.len()];
    let mut sizes = vec![];
    for seed in 0..mesh.p.len() {
        if group[seed] != usize::MAX {
            continue;
        }
        checkpoint(cancel)?;
        let mut stack = vec![seed];
        let id = sizes.len();
        group[seed] = id;
        let mut size = 0;
        while let Some(k) = stack.pop() {
            size += 1;
            for &j in &adj[k] {
                if group[j] == usize::MAX {
                    group[j] = id;
                    stack.push(j);
                }
            }
        }
        sizes.push(size);
    }
    let mut volumes = vec![0f64; sizes.len()];
    for &f in &mesh.t {
        let [a, b, c] = f.map(|j| mesh.p[j].as_dvec3());
        volumes[group[f[0]]] += a.dot(b.cross(c)) / 6.;
    }
    let limit = (mesh.p.len() / 250).max(32);
    let valid: Vec<_> = sizes
        .iter()
        .zip(&volumes)
        .map(|(&n, &v)| n >= limit && v > 0.)
        .collect();
    let kept = valid.iter().filter(|&&b| b).count();
    require(kept > 0, "no solid component after filtering")?;
    let mut points = vec![];
    let mut ids = vec![usize::MAX; mesh.p.len()];
    for (i, &p) in mesh.p.iter().enumerate() {
        if valid[group[i]] {
            ids[i] = points.len();
            points.push(p);
        }
    }
    mesh.t.retain_mut(|f| {
        *f = f.map(|i| ids[i]);
        f[0] != usize::MAX
    });
    mesh.p = points;
    mesh.matched = vec![false; mesh.p.len()];
    Ok(json!({"kept":kept,"discarded":sizes.len()-kept,"min_vertices":limit}))
}

fn reconstruct_part(
    layer: &Layers,
    cam: Camera,
    masks: &[&View],
    job: &Job,
    cancel: &AtomicBool,
) -> Result<(Mesh, Value, Vec<u8>)> {
    let [w, h] = layer.size;
    let step = job.step_px as f32;
    let mut lo = Vec3::splat(f32::INFINITY);
    let mut hi = -lo;
    for (i, &a) in layer.front.iter().enumerate() {
        if a > 0. {
            let pt = Vec3::new((i % w) as f32, (i / w) as f32, a * cam.scale);
            lo = lo.min(pt);
            hi = hi.max(pt.with_z(layer.rear[i] * cam.scale));
        }
    }
    require(lo.is_finite(), "empty target")?;
    let origin = lo - Vec3::splat(2. * step);
    let dims = ((hi - lo) / step)
        .ceil()
        .as_uvec3()
        .to_array()
        .map(|x| x as usize + 5);
    let [nx, ny, nz] = dims;
    let len = nx * ny * nz;
    require(len <= 55_000_000, "volume >55M samples, increase step_px")?;
    let mut field = vec![-step; len];
    // XYZ here is right, down, away in the anchor camera. The two sign flips
    // preserve winding in the project's right-handed world coordinates.
    field
        .par_chunks_mut(nx * ny)
        .enumerate()
        .try_for_each(|(iz, slab)| -> Result<()> {
            checkpoint(cancel)?;
            let z = origin.z + iz as f32 * step;
            for iy in 2..ny - 2 {
                let y = (origin.y + iy as f32 * step) as usize;
                if y >= h {
                    continue;
                }
                for ix in 2..nx - 2 {
                    let x = (origin.x + ix as f32 * step) as usize;
                    if x >= w {
                        continue;
                    }
                    let i = y * w + x;
                    if layer.front[i] == 0. {
                        continue;
                    }
                    let dz = z - layer.front[i] * cam.scale;
                    let bound = dz.min(layer.rear[i] * cam.scale - z);
                    if bound <= -step {
                        continue;
                    }
                    let p = unproject(cam, Vec2::new(x as f32, y as f32), z / cam.scale);
                    let d = clearance(p, masks, job, step);
                    slab[iy * nx + ix] = bound.min(d).clamp(-step, step);
                }
            }
            Ok(())
        })?;
    let (anchors, flags) = anchor_front(&mut field, dims, layer, origin, job.step_px, cancel)?;
    surface::disambiguate(&mut field, dims, cancel)?;
    let mut mesh = surface::nets(&field, dims, step, cancel)?;
    drop(field);

    for p in &mut mesh.p {
        let q = *p + Vec3::splat(surface::SIDE * 0.5) + origin;
        *p = unproject(cam, q.truncate(), q.z / cam.scale);
    }
    let split = split_fans(&mut mesh, cancel)?;
    let shells = filter_shells(&mut mesh, cancel)?;
    mesh.relax();
    let topology = mesh.topology();
    require(
        topology["irregular_edges"] == 0 && topology["degenerate"] == 0,
        "invalid volume topology, adjust resolution",
    )?;
    Ok((
        mesh,
        json!({"split_vertices":split,"shells":shells,"filled_to_first_solid":anchors[0],"short_backing":anchors[1],"dimensions":dims,"origin_px":origin.to_array(),"samples":len,"topology":topology}),
        flags,
    ))
}

fn silhouette(view: &View, mesh: &Mesh, rest: &Mesh) -> f64 {
    let mut hit = vec![false; view.w * view.h];
    for m in [mesh, rest] {
        render::raster(view, m, |i, _, _, _| hit[i] = true);
    }
    let (mut both, mut any) = (0, 0);
    for (seen, &d) in hit.into_iter().zip(&view.sdf) {
        both += usize::from(seen && d > 0.);
        any += usize::from(seen || d > 0.);
    }
    both as f64 / any.max(1) as f64
}

fn append(dst: &mut Mesh, src: Mesh) {
    let offset = dst.p.len();
    dst.t
        .extend(src.t.into_iter().map(|f| f.map(|k| k + offset)));
    dst.p.extend(src.p);
    dst.n.extend(src.n);
}

/// Create an independent scene keeping original triangles for non-target parts.
pub fn build(
    parent: &Path,
    assembly: &Path,
    job: &Job,
    out: &Path,
    cancel: &AtomicBool,
) -> Result<Value> {
    run(parent, assembly, job, None, out, cancel)
}

pub fn sculpt(
    parent: &Path,
    assembly: &Path,
    study: &Study,
    out: &Path,
    cancel: &AtomicBool,
) -> Result<Value> {
    run(parent, assembly, &study.volume, Some(study), out, cancel)
}

fn run(
    parent: &Path,
    assembly: &Path,
    job: &Job,
    study: Option<&Study>,
    out: &Path,
    cancel: &AtomicBool,
) -> Result<Value> {
    checkpoint(cancel)?;
    job.validate()?;
    let project = open_project(parent)?;
    let doc = open(assembly)?;
    let parent_hash = digest(&parent.join("project.json"))?;
    require(
        doc["history"][0]["parent_project_sha256"] == parent_hash
            && project["history"][1]["operation"] == "tsdf.v1",
        "expected matching tsdf.v1 parent",
    )?;
    let recipe: Recipe = serde_json::from_value(doc["history"][0]["settings"].clone())?;
    let parts = doc["summary"]["parts"].as_array().unwrap();
    let target = parts
        .iter()
        .position(|p| p["id"] == job.part)
        .ok_or_else(|| Error::Invalid("unknown volume target".into()))?;
    require(
        recipe.pieces.get(target).is_none_or(|p| p.inset.is_none()),
        "target must be support or through piece",
    )?;
    let reports: Vec<Report> = serde_json::from_value(project["views"].clone())?;
    let inputs = doc["inputs"]
        .as_array()
        .ok_or_else(|| Error::Invalid("missing texture views".into()))?;
    require(
        (1..=10).contains(&inputs.len())
            && inputs[0]["id"] == doc["reference"]["id"]
            && project["views"]
                .as_array()
                .unwrap()
                .contains(&doc["reference"]),
        "inconsistent anchor",
    )?;
    let mut ordered = vec![];
    for q in inputs {
        let r = reports
            .iter()
            .find(|r| q["id"] == r.id)
            .ok_or_else(|| Error::Invalid("unknown texture view".into()))?;
        require(
            !ordered.iter().any(|a: &&Report| a.frame == r.frame),
            "duplicate input",
        )?;
        ordered.push(r);
    }
    for r in &reports {
        if !ordered.iter().any(|a| a.frame == r.frame) {
            ordered.push(r);
        }
    }
    let size = ordered[0].size;
    let cam = ordered[0].camera()?;
    if let Some(s) = study {
        s.validate(&recipe, size)?;
    }
    require(
        ordered.len() == reports.len() && size[0] * size[1] * ordered.len() <= 65_000_000,
        "invalid or oversized volume inputs",
    )?;
    transaction(out, cancel, |dir| {
        let mut views = vec![];
        let mut sources = vec![];
        for (j, r) in ordered.iter().enumerate() {
            checkpoint(cancel)?;
            require(r.size == size, "mixed camera sizes")?;
            let d = parent.join(&r.id);
            let mut view = load(parent, r)?;
            if let Some(texture) = inputs.get(j) {
                require(
                    texture["source"] == digest(&d.join("source.png"))?
                        && texture["depth"] == digest(&d.join("depth.png"))?,
                    "texture input changed",
                )?;
            } else {
                view.rgb = vec![];
                view.z = vec![];
            }
            let mask = image(&d.join("mask.png"), size, 1)?;
            let hash = digest(&d.join("mask.png"))?;
            if j == 0 {
                require(doc["mask_sha256"] == hash, "anchor mask changed")?;
            }
            view.sdf = video::signed_distance(
                &mask.iter().map(|&s| s != 0).collect::<Vec<_>>(),
                size[0],
                size[1],
            );
            sources.push(json!({"frame":r.frame,"mask_sha256":hash,"camera":project["views"][reports.iter().position(|q|q.frame==r.frame).unwrap()]}));
            views.push(view);
        }
        // Reserve two oblique views when available. They are unused at both
        // assembly stages but were involved in the shared parent estimation.
        let mut checks = vec![];
        for cosine in [0.35, -0.5] {
            let distance = |j: usize| (cam.eye.dot(views[j].cam.eye) - cosine).abs();
            if let Some(j) = (inputs.len()..views.len())
                .filter(|j| !checks.contains(j))
                .min_by(|&a, &b| distance(a).total_cmp(&distance(b)))
            {
                checks.push(j);
            }
        }
        let mut masks: Vec<&View> = vec![];
        for (j, v) in views.iter().enumerate() {
            if !checks.contains(&j)
                && cam.eye.dot(v.cam.eye).abs() < 0.985
                && masks.iter().all(|q| q.cam.eye.dot(v.cam.eye) < 0.99255)
            {
                masks.push(v);
                sources[j]["carving"] = json!(true);
            }
        }
        require(masks.len() >= job.votes, "insufficient angular coverage")?;
        let layer = Layers::load(assembly, &recipe, size, &job.part)?;
        let (mut mesh, grid, flags) = reconstruct_part(&layer, cam, &masks, job, cancel)?;
        fs::write(
            dir.join("anchor.png"),
            render::png_bytes(size[0], size[1], 1, &flags)?,
        )?;
        let mut pass = study.map(|s| art::Pass::new(s, &views[0], &mesh));
        let mut scene = Mesh::default();
        let mut labels = vec![];
        let mut old = Mesh::default();
        let mut settings = Settings {
            name: recipe.asset.clone(),
            grid: (size[1] / job.step_px).clamp(64, 352),
            ..Default::default()
        };
        for piece in &recipe.pieces {
            settings.parts.push(Region {
                id: piece.id.clone(),
                min: [-1.; 3],
                max: [1.; 3],
                outline_xy: vec![],
            });
        }
        for (j, part) in parts.iter().enumerate() {
            require(
                part["triangles"].as_u64().unwrap_or(u64::MAX) <= 4_000_000
                    && scene.t.len() <= 5_000_000,
                "scene budget exceeded",
            )?;
            let (mut shell, tags) = audit::load_shell(assembly, part, cancel)?;
            require(
                shell.p.iter().all(|p| p.abs().max_element() < 4.),
                "invalid scene bounds",
            )?;
            if j == target {
                old = shell;
                continue;
            }
            if let Some(p) = pass.as_mut() {
                p.component(part, &mut shell, &tags)?;
            }
            shell.normals();
            for [_, k] in tags {
                require(k as usize <= inputs.len(), "invalid texture index")?;
                labels.push(Label {
                    part: j,
                    view: (k as usize).checked_sub(1),
                });
            }
            append(&mut scene, shell);
        }
        let mut comparison = vec![];
        let baseline = pass.as_ref().map(|p| &p.original).unwrap_or(&scene);
        for &j in &checks {
            checkpoint(cancel)?;
            let v = &views[j];
            comparison.push(json!({"frame":v.frame,"iou_before":silhouette(v,&old,baseline),"iou_after":silhouette(v,&mesh,baseline)}));
        }
        let textures = &views[..inputs.len()];
        let mut paint = export::assign(&mesh, textures, &settings, cancel)?;
        for label in &mut paint {
            label.part = target;
        }
        let mut artistic = None;
        if let Some(pass) = pass {
            let initial = rays::write(dir, &views[0], &mesh, &masks, job, cancel)?;
            let previous = image(&dir.join("layers.png"), size, 3)?;
            let mut metrics = pass.apply(
                dir,
                assembly,
                (&mut mesh, &mut paint),
                (&mut scene, &mut labels),
                cancel,
            )?;
            for (&j, row) in checks.iter().zip(&mut comparison) {
                row["iou_volume"] = row["iou_after"].take();
                row["iou_after"] = json!(silhouette(&views[j], &mesh, &scene));
            }
            metrics["initial_profile"] = initial;
            metrics["pieces"] = json!(art::save_parts(dir, &recipe, &scene, &labels, cancel)?);
            artistic = Some((metrics, previous));
        }
        let profile = rays::write(dir, &views[0], &mesh, &masks, job, cancel)?;
        export::ply(dir, &mesh, &paint)?;
        labels.extend(paint);
        append(&mut scene, mesh);
        let nodes = export::glb(dir, &scene, textures, &labels, &settings, cancel)?;
        preview::save(&scene, &labels, textures, dir, &[], cancel)?;
        let summary = json!({"operation":"volume.v1","asset":recipe.asset,"target":job.part,"grid":grid,"parts":nodes,"profile":profile,"checks":comparison,"carving_views":masks.len(),"warnings":["relative_scale","inferred_voids","remeshed_target_contacts_unverified","shared_parent_used_check_views"]});
        let mut manifest = json!({"schema_version":1,"engine":env!("CARGO_PKG_VERSION"),"summary":summary,"reference":doc["reference"],"history":[{"id":"op-1","operation":"volume.v1","assembly_sha256":digest(&assembly.join("assembly.json"))?,"project_sha256":parent_hash,"settings":job}],"inputs":sources});
        if let Some((mut metrics, previous)) = artistic {
            let now = image(&dir.join("layers.png"), size, 3)?;
            let confirmed = |v: &[u8]| v[1] == 215 || v[1] == 249;
            let lost = previous
                .as_chunks::<3>()
                .0
                .iter()
                .zip(now.as_chunks::<3>().0)
                .filter(|(a, b)| confirmed(*a) && !confirmed(*b))
                .count();
            metrics["lost_supported_rays"] = json!(lost);
            manifest["summary"]["art"] = metrics;
            manifest["summary"]["operation"] = json!("sculpt.v1");
            manifest["history"]
                .as_array_mut()
                .unwrap()
                .push(json!({"id":"op-2","operation":"sculpt.v1","study":study}));
            for name in art::FILES {
                manifest["sha256"][name] = json!(digest(&dir.join(name))?);
            }
        }
        let summary = manifest["summary"].clone();
        for name in rays::FILES {
            manifest["sha256"][name] = json!(digest(&dir.join(name))?);
        }
        fs::write(
            dir.join("volume.json"),
            serde_json::to_vec_pretty(&manifest)?,
        )?;
        Ok(summary)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    fn view(yaw: f32) -> View {
        let cam = Camera::new(160, 160, yaw, &Settings::default());
        let mask: Vec<_> = (0..25600).map(|i| !(64..96).contains(&(i % 160))).collect();
        View {
            cam,
            frame: 0,
            yaw,
            w: 160,
            h: 160,
            sdf: video::signed_distance(&mask, 160, 160),
            rgb: vec![],
            z: vec![],
            grey: vec![],
            time: 0.,
        }
    }
    #[test]
    fn separate_two_solids_touching_at_one_vertex() {
        let mut mesh = Mesh {
            p: vec![Vec3::ZERO; 7],
            t: vec![
                [0, 1, 2],
                [0, 2, 3],
                [0, 3, 1],
                [1, 3, 2],
                [0, 4, 5],
                [0, 5, 6],
                [0, 6, 4],
                [4, 6, 5],
            ],
            ..Mesh::default()
        };
        assert_eq!(split_fans(&mut mesh, &AtomicBool::new(false)).unwrap(), 1);
        assert_eq!(mesh.p.len(), 8);
        assert_eq!(mesh.neighbors()[0].len(), 3);
        assert_eq!(mesh.neighbors()[7].len(), 3);
        assert_eq!(mesh.topology()["irregular_edges"], 0);
    }
    #[test]
    fn separate_slabs_require_corroboration() {
        let a = view(90.);
        let b = view(-90.);
        let ref_view = view(0.);
        let mut layer = Layers {
            front: vec![0.; 25600],
            rear: vec![0.; 25600],

            size: [160, 160],
        };
        for y in 40..120 {
            for x in 50..110 {
                layer.front[y * 160 + x] = 1.20;
                layer.rear[y * 160 + x] = 1.80;
            }
        }
        let job = Job {
            part: "body".into(),
            step_px: 2,
            votes: 2,
            margin_px: 0.,
        };
        let cancel = AtomicBool::new(false);
        for (masks, want) in [
            (vec![&a], vec![1.2, 1.8]),
            (vec![&a, &b], vec![1.2, 1.4, 1.6, 1.8]),
        ] {
            let (m, _, _) = reconstruct_part(&layer, ref_view.cam, &masks, &job, &cancel).unwrap();
            let mut z = vec![];
            render::raster_offset(&ref_view, &m, Vec2::new(0.13, 0.29), |i, d, _, _| {
                if i == 80 * 160 + 80 {
                    z.push(d);
                }
            });
            z.sort_unstable_by(f32::total_cmp);
            assert_eq!(z.len(), want.len());
            for (hit, expected) in z.iter().zip(want) {
                assert!((hit - expected).abs() < 0.001, "{z:?}");
            }
        }
        assert!(clearance(Vec3::splat(100.), &[&a, &b], &job, 2.) > 0.);
    }
}
