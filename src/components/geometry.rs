use super::*;
use relief::Field;
use std::io::Write;

pub(super) fn header(vertices: usize, triangles: usize) -> String {
    format!(
        "ply\nformat binary_little_endian 1.0\ncomment VRE component, Y up. face role 0 front 1 seat 2 rear 3 wall\nelement vertex {}\nproperty float x\nproperty float y\nproperty float z\nelement face {}\nproperty list uchar int vertex_indices\nproperty uchar role\nproperty uchar texture_view\nend_header\n",
        vertices, triangles
    )
}

struct Shell {
    mesh: Mesh,
    labels: Vec<Label>,
    // 0 front, 1 inferred seat, 2 rear, 3 side
    roles: Vec<u8>,
}
impl Shell {
    fn quad(&mut self, face: [usize; 4], part: usize, view: Option<usize>, role: u8) {
        let [a, b, c, d] = face;
        for tri in [[a, b, c], [a, c, d]] {
            self.mesh.t.push(tri);
            self.labels.push(Label { part, view });
            self.roles.push(role);
        }
    }
    fn save(&self, path: &Path) -> Result<()> {
        let mut f = io::BufWriter::new(fs::File::create(path)?);
        f.write_all(header(self.mesh.p.len(), self.mesh.t.len()).as_bytes())?;
        for p in &self.mesh.p {
            for x in p.to_array() {
                f.write_all(&x.to_le_bytes())?;
            }
        }
        for (i, t) in self.mesh.t.iter().enumerate() {
            f.write_all(&[3])?;
            for &k in t {
                f.write_all(&(k as u32).to_le_bytes())?;
            }
            f.write_all(&[
                self.roles[i],
                self.labels[i].view.map_or(0, |v| v as u8 + 1),
            ])?;
        }
        f.flush()?;
        Ok(())
    }
}
struct Grid<'a> {
    views: &'a [View],
    ids: &'a [u8],
    owners: Vec<u8>,
    field: &'a Field,
    job: &'a Recipe,
}
impl Grid<'_> {
    fn shell(&self, part: usize, cancel: &AtomicBool) -> Result<Shell> {
        let v = &self.views[0];
        let (w, h) = (v.w, v.h);
        let id = (part + 1) as u8;
        let insert = self.job.pieces.get(part).is_some_and(|p| p.inset.is_some());
        let cells = if insert { self.ids } else { &self.owners };
        let mut result = Shell {
            mesh: Mesh::default(),
            labels: vec![],
            roles: vec![],
        };
        let mut indices = vec![usize::MAX; (w + 1) * (h + 1)];
        let cell = |x: usize, y: usize| {
            if x < w && y < h {
                Some(y * w + x)
            } else {
                None
            }
        };
        for y in 0..h {
            checkpoint(cancel)?;
            for x in 0..w {
                let i = y * w + x;
                if cells[i] != id {
                    continue;
                }
                let mut top = [0; 4];
                for (j, (u, t)) in [(x, y), (x, y + 1), (x + 1, y + 1), (x + 1, y)]
                    .into_iter()
                    .enumerate()
                {
                    let k = t * (w + 1) + u;
                    let a = u.wrapping_sub(1);
                    let b = t.wrapping_sub(1);
                    let neighbors = [cell(a, b), cell(a, t), cell(u, t), cell(u, b)];
                    let own = neighbors.map(|s| s.is_some_and(|l| cells[l] == id));
                    // Two squares touching at one corner need independent vertical edges.
                    let pinch = own[0] == own[2] && own[1] == own[3] && own[0] != own[1];
                    if indices[k] != usize::MAX && !pinch {
                        top[j] = indices[k];
                        continue;
                    }
                    let mut z = Vec3::ZERO;
                    let mut n = 0.;
                    let mut plate = 0.;
                    for l in neighbors.into_iter().flatten() {
                        if self.ids[l] == 0 {
                            continue;
                        }
                        z += Vec3::new(self.field.front[l], self.field.seat[l], self.field.rear[l]);
                        n += 1.;
                        if self.ids[l] != self.owners[l] {
                            plate += 1.;
                        }
                    }
                    z /= n;
                    // Identical corner coordinates and diagonal on both sides of each socket.
                    let (front, rear) = if insert {
                        (z.x, z.y)
                    } else {
                        (if plate > 0. { z.y } else { z.x }, z.z)
                    };
                    require(
                        front.is_finite() && rear.is_finite() && rear > front,
                        "inverted layer",
                    )?;
                    // Relax corners along shared feature lines, at most 0.2 px per axis.
                    let tags = neighbors.map(|s| s.map_or(0, |l| self.ids[l]));
                    let mut p = Vec2::new(u as f32 - 0.5, t as f32 - 0.5);
                    for (l, d) in [Vec2::NEG_X, Vec2::Y, Vec2::X, Vec2::NEG_Y]
                        .iter()
                        .enumerate()
                    {
                        if tags[l] != tags[(l + 1) % 4] {
                            p += 0.19 * *d;
                        }
                    }
                    top[j] = result.mesh.p.len();
                    indices[k] = top[j];
                    result.mesh.p.push(unproject(v.cam, p, front));
                    result.mesh.p.push(unproject(v.cam, p, rear));
                }
                let seat = !insert && self.ids[i] != self.owners[i];
                result.quad(top, part, (!seat).then_some(0), u8::from(seat));
                let [a, b, c, d] = top.map(|k| k + 1);
                let rear_view = self.field.reverse.filter(|&j| {
                    let q = &self.views[j];
                    let p = (result.mesh.p[a] + result.mesh.p[c]) * 0.5;
                    q.index(q.cam.project(p))
                        .is_some_and(|k| (q.cam.depth(p) - q.z[k]).abs() < 0.012)
                });
                result.quad(
                    [a, d, c, b],
                    part,
                    if insert { None } else { rear_view },
                    if insert { 1 } else { 2 },
                );
                let ns = [
                    cell(x.wrapping_sub(1), y),
                    cell(x, y + 1),
                    cell(x + 1, y),
                    cell(x, y.wrapping_sub(1)),
                ];
                for j in 0..4 {
                    if ns[j].is_some_and(|l| cells[l] == id) {
                        continue;
                    }
                    let a = top[j];
                    let b = top[(j + 1) % 4];
                    let exterior = !insert && ns[j].is_none_or(|l| self.owners[l] == 0);
                    let mut side = None;
                    if exterior {
                        let normal = [-v.cam.right, -v.cam.up, v.cam.right, v.cam.up][j];
                        let start = (result.mesh.p[a] + result.mesh.p[b]) * 0.5;
                        let end = (result.mesh.p[a + 1] + result.mesh.p[b + 1]) * 0.5;
                        for (k, q) in self.views.iter().enumerate() {
                            if q.cam.eye.dot(normal) < 0.88 {
                                continue;
                            }
                            if [0.2, 0.5, 0.8].iter().all(|&f| {
                                let p = start.lerp(end, f);
                                q.index(q.cam.project(p))
                                    .is_some_and(|l| (q.z[l] - q.cam.depth(p)).abs() < 0.045)
                            }) {
                                side = Some(k);
                                break;
                            }
                        }
                    }
                    result.quad([a, a + 1, b + 1, b], part, side, 3);
                }
            }
        }
        result.mesh.normals();
        Ok(result)
    }
}
pub(super) fn assemble(
    views: &[View],
    ids: &[u8],
    field: &Field,
    job: &Recipe,
    dir: &Path,
    cancel: &AtomicBool,
) -> Result<Vec<Value>> {
    let body = (job.pieces.len() + 1) as u8;
    let owners = ids
        .iter()
        .map(|&id| {
            if id > 0 && id < body && job.pieces[id as usize - 1].inset.is_some() {
                body
            } else {
                id
            }
        })
        .collect();
    let grid = Grid {
        views,
        ids,
        owners,
        field,
        job,
    };
    let mut all = Mesh::default();
    let mut labels = vec![];
    let mut stats = vec![];
    let mut cfg = Settings {
        name: job.asset.clone(),
        ..Settings::default()
    };
    let mut shifts = vec![];
    for (i, p) in job.pieces.iter().enumerate() {
        cfg.parts.push(Region {
            id: p.id.clone(),
            min: [-1.; 3],
            max: [1.; 3],
            outline_xy: vec![],
        });
        shifts.push(p.explode);
        require(ids.contains(&((i + 1) as u8)), "empty piece")?;
    }
    for i in 0..body as usize {
        let name = job.pieces.get(i).map_or("body", |p| p.id.as_str());
        let shell = grid.shell(i, cancel)?;
        let t = shell.mesh.topology();
        require(
            !shell.mesh.t.is_empty() && t["irregular_edges"] == 0 && t["degenerate"] == 0,
            "invalid shell topology",
        )?;
        let path = format!("{name}.ply");
        shell.save(&dir.join(&path))?;
        let mut counts = [0usize; 4];
        for &r in &shell.roles {
            counts[r as usize] += 1;
        }
        let adj = shell.mesh.neighbors();
        let mut seen = vec![false; adj.len()];
        let mut islands = 0;
        for k in 0..adj.len() {
            if seen[k] {
                continue;
            }
            islands += 1;
            let mut queue = vec![k];
            seen[k] = true;
            while let Some(u) = queue.pop() {
                for &l in &adj[u] {
                    if !seen[l] {
                        queue.push(l);
                        seen[l] = true;
                    }
                }
            }
        }
        let base = all.p.len();
        let kind = if i == body as usize - 1 {
            "support"
        } else if job.pieces[i].inset.is_some() {
            "inset"
        } else {
            "through"
        };
        stats.push(json!({"id":name,"node":i+1,"kind":kind,"path":path,"sha256":digest(&dir.join(&path))?,"vertices":shell.mesh.p.len(),"triangles":shell.mesh.t.len(),"topology":t,"connected_shells":islands,"faces":{"front":counts[0],"designed_seat":counts[1],"rear":counts[2],"designed_wall":counts[3]}}));
        all.p.extend(shell.mesh.p);
        all.n.extend(shell.mesh.n);
        all.t
            .extend(shell.mesh.t.iter().map(|f| f.map(|j| j + base)));
        labels.extend(shell.labels);
    }
    export::glb_layout(dir, &all, views, &labels, &cfg, cancel, Some(&shifts))?;
    super::preview::save(&all, &labels, views, dir, &[], cancel)?;
    let mut k = 0;
    for (p, s) in stats.iter().zip(shifts.iter().copied()) {
        let n = p["vertices"].as_u64().unwrap() as usize;
        for v in &mut all.p[k..k + n] {
            *v += Vec3::from(s);
        }
        k += n;
    }
    super::preview::save(&all, &labels, views, dir, &shifts, cancel)?;
    Ok(stats)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn exact_socket_and_through_hole() {
        let ids = [
            2, 2, 2, 2, 2, 2, 1, 1, 1, 2, 2, 1, 0, 1, 2, 2, 1, 1, 1, 2, 2, 2, 2, 2, 2,
        ];
        let owners = ids.iter().map(|&x| if x == 0 { 0 } else { 2 }).collect();
        let mut seat = vec![1.2; 25];
        for (i, &id) in ids.iter().enumerate() {
            if id == 1 {
                seat[i] += 0.02;
            }
        }
        let field = Field {
            front: vec![1.2; 25],
            rear: vec![1.8; 25],
            seat,
            reverse: None,
            stats: Value::Null,
        };
        let views = [View {
            frame: 0,
            time: 0.,
            yaw: 0.,
            w: 5,
            h: 5,
            cam: Camera::new(5, 5, 0., &Settings::default()),
            rgb: vec![],
            grey: vec![],
            sdf: vec![],
            z: vec![],
        }];
        let job = Recipe {
            asset: "test".into(),
            source_sha256: "".into(),
            frame: 0,
            rounding: 0.,
            clip: vec![],
            fill_clip: false,
            pieces: vec![Piece {
                id: "ring".into(),
                outline: vec![],
                holes: vec![],
                inset: Some(0.02),
                max_thickness: None,
                detail: 0.,
                explode: [0.; 3],
            }],
        };
        let grid = Grid {
            views: &views,
            ids: &ids,
            owners,
            field: &field,
            job: &job,
        };
        let cancel = AtomicBool::new(false);
        let ring = grid.shell(0, &cancel).unwrap();
        let base = grid.shell(1, &cancel).unwrap();
        let seat_tris = |s: &Shell| {
            let mut keys = vec![];
            for (i, &t) in s.mesh.t.iter().enumerate() {
                if s.roles[i] == 1 {
                    let mut tri = t.map(|k| s.mesh.p[k].to_array().map(f32::to_bits));
                    tri.sort_unstable();
                    keys.push(tri);
                }
            }
            keys.sort_unstable();
            keys
        };
        assert_eq!(seat_tris(&ring).len(), 16);
        assert_eq!(seat_tris(&ring), seat_tris(&base));
        for s in [&ring, &base] {
            assert_eq!(s.mesh.topology()["irregular_edges"], 0);
            let euler = s.mesh.p.len() as i32 - s.mesh.t.len() as i32 / 2;
            assert_eq!(euler, 0);
            let volume = s
                .mesh
                .t
                .iter()
                .map(|&[a, b, c]| s.mesh.p[a].dot(s.mesh.p[b].cross(s.mesh.p[c])))
                .sum::<f32>();
            assert!(volume > 0.);
        }
    }
}
