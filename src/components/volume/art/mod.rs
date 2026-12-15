use super::*;
mod contact;
pub(super) mod lines;
mod seat;
mod shape;
pub use lines::Stroke;
pub(super) const FILES: [&str; 5] = [
    "contact.png",
    "guides.png",
    "edits.png",
    "curves.json",
    "delta.png",
];

#[derive(Serialize, Deserialize, Clone)]
#[serde(deny_unknown_fields)]
pub struct Study {
    pub asset: String,
    pub source_sha256: String,
    pub volume: Job,
    pub passes: usize,
    pub fit_px: f32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seat_px: Option<f32>,
    #[serde(default)]
    pub rim_px: f32,
    pub strokes: Vec<Stroke>,
}
impl Study {
    pub(super) fn validate(&self, recipe: &Recipe, size: [usize; 2]) -> Result<()> {
        require(
            self.asset == recipe.asset
                && self.source_sha256 == recipe.source_sha256
                && self.volume.part == "body"
                && self.passes <= 8
                && (0.0..=4.0).contains(&self.fit_px)
                && self
                    .seat_px
                    .is_none_or(|d| d > 0. && d <= 2. && d <= self.fit_px)
                && (0.0..=0.36).contains(&self.rim_px)
                && self.strokes.len() <= 96,
            "invalid sculpt recipe or source identity",
        )?;
        for (i, s) in self.strokes.iter().enumerate() {
            s.validate(size[0], size[1])?;
            require(
                !self.strokes[..i].iter().any(|q| q.id == s.id),
                "duplicate stroke id",
            )?;
        }
        Ok(())
    }
}

fn depth(v: &View, m: &Mesh, offset: Vec2) -> Vec<f32> {
    let mut z = vec![f32::INFINITY; v.w * v.h];
    render::raster_offset(v, m, offset, |i, d, _, _| z[i] = z[i].min(d));
    z
}
fn composite(v: &View, m: &Mesh, rest: &Mesh) -> Vec<f32> {
    let mut z = depth(v, m, Vec2::ZERO);
    render::raster(v, rest, |i, d, _, _| z[i] = z[i].min(d));
    z
}

pub(super) struct Pass<'a> {
    study: &'a Study,
    view: &'a View,
    check_z: Vec<f32>,
    seats: Vec<f32>,
    test: Vec<f32>,
    pub original: Mesh,
    locked: Vec<bool>,
    seats_by_face: Vec<Option<usize>>,
    contacts: Vec<Value>,
}
impl<'a> Pass<'a> {
    pub fn new(study: &'a Study, v: &'a View, support: &Mesh) -> Self {
        Self {
            study,
            view: v,
            check_z: depth(v, support, Vec2::new(-0.31, 0.17)),
            seats: depth(v, support, Vec2::ZERO),
            test: depth(v, support, contact::CHECK),
            original: Mesh::default(),
            locked: vec![],
            seats_by_face: vec![],
            contacts: vec![],
        }
    }

    pub fn component(&mut self, part: &Value, shell: &mut Mesh, tags: &[[u8; 2]]) -> Result<()> {
        let start = self.original.p.len();
        self.original.p.extend_from_slice(&shell.p);
        self.original
            .t
            .extend(shell.t.iter().map(|f| f.map(|k| k + start)));
        self.locked.resize(start + shell.p.len(), false);
        for (f, t) in shell.t.iter().zip(tags) {
            if self.study.seat_px.is_some() && part["kind"] == "inset" && t[0] <= 1 {
                require(
                    f.iter().all(|i| i % 2 == t[0] as usize),
                    "invalid insert face pairing",
                )?;
            }
            self.seats_by_face
                .push((t[0] == 1 && part["kind"] == "inset").then_some(self.contacts.len()));
            if t[0] != 0 {
                for &k in f {
                    self.locked[k + start] = true;
                }
            }
        }
        if part["kind"] == "inset" {
            let mut stats = contact::fit(
                self.view,
                shell,
                tags,
                &self.seats,
                &self.test,
                self.study.fit_px,
            )?;
            stats["id"] = part["id"].clone();
            stats["rim_vertices"] = json!(contact::rim(self.view, shell, tags, self.study.rim_px)?);
            self.contacts.push(stats);
        }
        Ok(())
    }

    pub fn apply(
        mut self,
        dir: &Path,
        assembly: &Path,
        body: (&mut Mesh, &mut Vec<Label>),
        others: (&mut Mesh, &mut Vec<Label>),
        cancel: &AtomicBool,
    ) -> Result<Value> {
        let v = self.view;
        let (m, paint) = body;
        let (rest, labels) = others;
        let before = composite(v, m, &self.original);
        let guides = lines::Guides::new(v, self.study, cancel)?;
        let brush = shape::Brush {
            v,
            study: self.study,
            front: &before,
            guides: &guides,
            cancel,
        };
        let size = [v.w, v.h];
        let layers = image(&dir.join("layers.png"), size, 3)?;
        let parts = image(&assembly.join("part.png"), size, 1)?;
        let doc: Value = serde_json::from_slice(&fs::read(assembly.join("assembly.json"))?)?;
        let support = doc["summary"]["parts"]
            .as_array()
            .ok_or_else(|| Error::Invalid("missing parts".into()))?
            .len();
        let mut locked = vec![false; m.p.len()];
        // Freeze all vertices of triangles crossed by a multi-hit ray,
        // including the occluded side, and protect the sockets.
        render::raster_offset(v, m, rays::OFFSET, |i, _, f, _| {
            if layers[3 * i] != 82 || parts[i] as usize != support {
                for &j in &m.t[f] {
                    locked[j] = true;
                }
            }
        });
        let body_stats = brush.apply(m, paint, locked, true)?;
        let mut piece_stats = brush.apply(rest, labels, self.locked, false)?;
        if let Some(limit) = self.study.seat_px {
            let seats = seat::Seats {
                v,
                original: &self.original,
                owners: &self.seats_by_face,
                fit: self.study.fit_px,
                limit,
                cancel,
            };
            seats.adjust(m, rest, &mut self.contacts)?;
            let topo = rest.topology();
            require(
                topo["degenerate"] == 0 && topo["irregular_edges"] == 0,
                "invalid seat topology",
            )?;
            piece_stats["topology"] = topo;
        }
        let after = composite(v, m, rest);
        let strokes = guides.save(v, dir, self.study, &before, &after)?;
        let mut contacts = self.contacts;
        // Final check on independent, shifted rays through the exported seat
        // geometry. Back faces remain locked during the artistic pass.
        let offset = Vec2::new(-0.31, 0.17);
        let z0 = self.check_z;
        let z1 = depth(v, m, offset);
        let mut stats = vec![[0f64; 4]; contacts.len()];
        let mut map = vec![0u8; v.w * v.h * 3];
        render::raster_offset(v, &self.original, offset, |i, d, f, w| {
            let Some(id) = self.seats_by_face[f] else {
                return;
            };
            if !z0[i].is_finite() || !z1[i].is_finite() {
                stats[id][3] += 1.;
                return;
            }
            let end = w.dot(Vec3::from(
                self.original.t[f].map(|j| v.cam.depth(rest.p[j])),
            ));
            let a = (z0[i] - d).abs() * v.cam.scale;
            let b = (z1[i] - end).abs() * v.cam.scale;
            stats[id][0] += a as f64;
            stats[id][1] += b as f64;
            stats[id][2] += 1.;
            map[3 * i..3 * i + 3].copy_from_slice(&[
                (b * 120.).round() as u8,
                (a * 120.).round() as u8,
                30,
            ]);
        });
        fs::write(
            dir.join("contact.png"),
            render::png_bytes(v.w, v.h, 3, &map)?,
        )?;
        let mut samples = 0;
        let mut err = [0.; 2];
        for (part, [a, b, n, missing]) in contacts.iter_mut().zip(stats) {
            part["final_check"] = json!({"paired":n as u64,"missing":missing as u64,"before_px":a/n.max(1.),"after_px":b/n.max(1.)});
            samples += n as u64;
            err[0] += a;
            err[1] += b;
        }
        Ok(
            json!({"support":body_stats,"ornaments":piece_stats,"strokes":strokes,"contact":{"samples":samples,"before_px":err[0]/samples.max(1) as f64,"after_px":err[1]/samples.max(1) as f64,"parts":contacts}}),
        )
    }
}

/// Keep shared vertices at texture boundaries in the individual working PLYs.
pub(super) fn save_parts(
    dir: &Path,
    recipe: &Recipe,
    m: &Mesh,
    labels: &[Label],
    cancel: &AtomicBool,
) -> Result<Vec<Value>> {
    let mut files = vec![];
    let root = dir.join("parts");
    fs::create_dir(&root)?;
    let mut remap = vec![usize::MAX; m.p.len()];
    for (j, p) in recipe.pieces.iter().enumerate() {
        checkpoint(cancel)?;
        let mut local = Mesh::default();
        let mut tags = vec![];
        remap.fill(usize::MAX);
        for (f, l) in m.t.iter().zip(labels) {
            if l.part != j {
                continue;
            }
            let tri = f.map(|i| {
                if remap[i] == usize::MAX {
                    remap[i] = local.p.len();
                    local.p.push(m.p[i]);
                    local.n.push(m.n[i]);
                    local.matched.push(false);
                }
                remap[i]
            });
            local.t.push(tri);
            tags.push(*l);
        }
        let path = root.join(format!("{}.ply", p.id));
        export::ply_file(&path, &local, &tags)?;
        files.push(json!({"id":p.id,"sha256":digest(&path)?,"triangles":local.t.len()}));
    }
    Ok(files)
}
