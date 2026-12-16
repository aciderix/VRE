use super::*;
use matching::Cell;

pub(super) fn associate(
    v: &View,
    step: usize,
    cells: &mut [Cell],
    meshes: &[Mesh],
    cancel: &AtomicBool,
) -> Result<()> {
    let w = v.w.div_ceil(step);
    let mut front = vec![f32::INFINITY; cells.len()];
    let mut next = front.clone();
    for (part, m) in meshes.iter().enumerate() {
        checkpoint(cancel)?;
        render::raster(v, m, |pixel, z, tri, _| {
            let (x, y) = (pixel % v.w, pixel / v.w);
            if x % step != 0 || y % step != 0 {
                return;
            }
            let i = y / step * w + x / step;
            let c = &mut cells[i];
            if c.state == 0 {
                return;
            }
            let id = part as u8 + 1;
            if z < front[i] {
                if c.part != id {
                    next[i] = front[i];
                }
                c.part = id;
                c.tri = tri as u32;
                front[i] = z;
            } else if c.part != id {
                next[i] = next[i].min(z);
            }
        });
    }
    for (i, c) in cells.iter_mut().enumerate() {
        if (front[i] - c.z(v.cam.scale)).abs() * v.cam.scale > 4.
            || (next[i] - front[i]) * v.cam.scale < 1.
        {
            c.part = 0;
            c.tri = 0;
        }
    }
    Ok(())
}

pub(super) fn strands(
    v: &View,
    step: usize,
    cells: &[Cell],
    owners: &[String],
    cancel: &AtomicBool,
) -> Result<Vec<Value>> {
    let w = v.w.div_ceil(step);
    let h = v.h.div_ceil(step);
    let index = |x: usize, y: usize| {
        ((y + step / 2) / step).min(h - 1) * w + ((x + step / 2) / step).min(w - 1)
    };
    let mask = (0..v.w * v.h)
        .map(|p| {
            let c = cells[index(p % v.w, p / v.w)];
            if v.z[p].is_finite() { c.part } else { 0 }
        })
        .collect::<Vec<_>>();
    let mut result = vec![];
    for (j, chain) in trace::detect::chains(v, &mask, cancel)?.iter().enumerate() {
        let mut ids = chain
            .points
            .iter()
            .map(|q| index(q.x.round() as usize, q.y.round() as usize))
            .collect::<Vec<_>>();
        ids.dedup();
        let valid = |c: Cell| c.state == 4 && c.part == chain.part;
        let runs = ids.chunk_by(|&a, &b| {
            valid(cells[a])
                && valid(cells[b])
                && (cells[a].z(v.cam.scale) - cells[b].z(v.cam.scale)).abs() * v.cam.scale <= 8.
        });
        for (start, run) in runs.enumerate() {
            if run.len() < 4 {
                continue;
            }
            let points=run.iter().map(|&i|{
                let uv=Vec2::new((i%w*step)as f32,(i/w*step)as f32);
                let p=unproject(v.cam,uv,cells[i].z(v.cam.scale));
                json!({"pixel":uv.to_array(),"position":p.to_array(),"parent_triangle":cells[i].tri})
            }).collect::<Vec<_>>();
            result.push(json!({"id":format!("s-{}-{j}-{start}",v.frame),"frame":v.frame,
              "owner":owners[chain.part as usize-1],"polarity":if chain.sign>0.{"light"}else{"dark"},
              "points":points,"radius_px":chain.radius}));
        }
    }
    Ok(result)
}

pub(super) fn tessellate(v: &View, step: usize, cells: &[Cell], mesh: &mut Mesh) -> Result<usize> {
    let w = v.w.div_ceil(step);
    let h = v.h.div_ceil(step);
    let mut ids = vec![usize::MAX; cells.len()];
    let base = mesh.t.len();
    let mut emit = |tri: [usize; 3]| {
        if tri.iter().any(|&i| cells[i].state == 0) {
            return;
        }
        let z = tri.map(|i| cells[i].z(v.cam.scale));
        let span = z.into_iter().fold(f32::NEG_INFINITY, f32::max)
            - z.into_iter().fold(f32::INFINITY, f32::min);
        if span * v.cam.scale > step as f32 * 3.5 {
            return;
        }
        let face = tri.map(|i| {
            if ids[i] == usize::MAX {
                let uv = Vec2::new((i % w * step) as f32, (i / w * step) as f32);
                ids[i] = mesh.p.len();
                mesh.p.push(unproject(v.cam, uv, cells[i].z(v.cam.scale)));
                mesh.matched.push(cells[i].state == 4);
            }
            ids[i]
        });
        mesh.t.push(face);
    };
    let cost = |a: usize, b: usize| {
        if cells[a].state == 0 || cells[b].state == 0 {
            f32::INFINITY
        } else {
            (cells[a].z(v.cam.scale) - cells[b].z(v.cam.scale)).abs()
        }
    };
    for y in 0..h - 1 {
        for x in 0..w - 1 {
            let a = y * w + x;
            let (b, c, d) = (a + 1, a + w, a + w + 1);
            if cost(a, d) <= cost(b, c) {
                emit([a, c, d]);
                emit([a, d, b]);
            } else {
                emit([a, c, b]);
                emit([b, c, d]);
            }
        }
    }
    let count = mesh.t.len() - base;
    require(count > 0, "empty facet")?;
    Ok(count)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn view() -> View {
        View {
            frame: 0,
            time: 0.,
            yaw: 0.,
            cam: Camera::new(4, 4, 0., &Settings::default()),
            w: 4,
            h: 4,
            grey: vec![],
            z: vec![1.5; 16],
            rgb: vec![],
            sdf: vec![],
        }
    }
    fn square() -> [Cell; 4] {
        [Cell {
            raw: 1.5,
            state: 1,
            ..Cell::default()
        }; 4]
    }
    #[test]
    fn front_winding_and_no_bridges_at_gaps() {
        let v = view();
        let mut cells = square();
        let mut mesh = Mesh::default();
        assert_eq!(tessellate(&v, 2, &cells, &mut mesh).unwrap(), 2);
        mesh.normals();
        assert!(mesh.n.iter().all(|n| n.dot(v.cam.eye) > 0.99));
        cells[1].state = 0;
        assert_eq!(tessellate(&v, 2, &cells, &mut mesh).unwrap(), 1);
        cells[2].raw = 3.4;
        assert!(tessellate(&v, 2, &cells, &mut mesh).is_err());
    }
    #[test]
    fn reject_ambiguous_owner() {
        let v = view();
        let mut cells = square();
        let plane = || {
            let mut m = Mesh::default();
            tessellate(&v, 2, &cells, &mut m).unwrap();
            m
        };
        let (a, b) = (plane(), plane());
        let cancel = AtomicBool::new(false);
        associate(&v, 2, &mut cells, std::slice::from_ref(&a), &cancel).unwrap();
        assert_eq!(cells[0].part, 1);
        let mut cells = square();
        associate(&v, 2, &mut cells, &[a, b], &cancel).unwrap();
        assert!(cells.iter().all(|c| c.part == 0));
    }
}
