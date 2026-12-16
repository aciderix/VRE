//! Continuous axial separation on projected triangles. No depth-map resampling.
use super::*;
use glam::{DVec2, DVec3};
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug)]
pub(super) struct Hit {
    pub gap: f64,
    pub xy: DVec2,
    pub z: f64,
}
impl Hit {
    fn new(gap: f64) -> Self {
        Self {
            gap,
            xy: DVec2::ZERO,
            z: 0.,
        }
    }
}

#[derive(Clone, Copy)]
pub(super) struct Face {
    pub p: [DVec3; 3],
    lo: DVec2,
    hi: DVec2,
    pub sections: [usize; 2],
    pub part: usize,
    pub tri: usize,
}
impl Face {
    fn new(p: [DVec3; 3], part: usize, tri: usize, sections: [usize; 2]) -> Self {
        let [a, b, c] = p.map(DVec3::truncate);
        Self {
            p,
            part,
            tri,
            sections,
            lo: a.min(b).min(c),
            hi: a.max(b).max(c),
        }
    }
    fn at(&self, q: DVec2) -> Option<f64> {
        let [a, b, c] = self.p;
        let u = b - a;
        let v = c - a;
        let d = q - a.truncate();
        let det = u.truncate().perp_dot(v.truncate());
        if det.abs() < 1e-14 {
            return None;
        }
        let s = d.perp_dot(v.truncate()) / det;
        let t = u.truncate().perp_dot(d) / det;
        (s >= -1e-10 && t >= -1e-10 && s + t <= 1. + 1e-10).then_some(a.z + s * u.z + t * v.z)
    }
    // A linear depth difference reaches its extrema at vertices of the
    // intersection polygon: contained corners and edge/edge intersections.
    pub fn range(&self, other: &Self) -> Option<[Hit; 2]> {
        if self.hi.cmplt(other.lo).any() || other.hi.cmplt(self.lo).any() {
            return None;
        }
        let mut min = Hit::new(f64::INFINITY);
        let mut max = Hit::new(f64::NEG_INFINITY);
        let mut sample = |p: DVec3, z: f64| {
            let h = Hit {
                gap: p.z - z,
                xy: p.truncate(),
                z: p.z,
            };
            if h.gap < min.gap {
                min = h;
            }
            if h.gap > max.gap {
                max = h;
            }
        };
        for p in self.p {
            if let Some(z) = other.at(p.truncate()) {
                sample(p, z);
            }
        }
        for p in other.p {
            if let Some(z) = self.at(p.truncate()) {
                sample(p.with_z(z), p.z);
            }
        }
        for i in 0..3 {
            let a = self.p[i];
            let u = self.p[(i + 1) % 3] - a;
            for j in 0..3 {
                let b = other.p[j];
                let v = other.p[(j + 1) % 3] - b;
                let det = u.truncate().perp_dot(v.truncate());
                if det.abs() < 1e-14 {
                    continue;
                }
                let d = (b - a).truncate();
                let t = d.perp_dot(v.truncate()) / det;
                let s = d.perp_dot(u.truncate()) / det;
                if (-1e-10..=1.0000000001).contains(&t) && (-1e-10..=1.0000000001).contains(&s) {
                    sample(a + t * u, b.z + s * v.z);
                }
            }
        }
        (min.gap <= max.gap).then_some([min, max])
    }
    fn bounds(&self) -> ([i32; 2], [i32; 2]) {
        let cell = |p: DVec2| (p * 0.5).floor().as_ivec2().to_array();
        (cell(self.lo), cell(self.hi))
    }
}
pub(super) fn project(cam: Camera, p: Vec3) -> DVec3 {
    let p = p.as_dvec3();
    DVec3::new(
        p.dot(cam.right.as_dvec3()),
        -p.dot(cam.up.as_dvec3()),
        p.dot(cam.eye.as_dvec3()),
    ) * cam.scale as f64
}

// Only the new layer is indexed. A pair belongs to the first cell shared
// by its bounding boxes, even at a cell boundary.
#[derive(Default)]
pub(super) struct Index {
    faces: Vec<Face>,
    cells: BTreeMap<[i32; 2], Vec<usize>>,
    work: usize,
}
impl Index {
    pub fn visit(
        &mut self,
        query: &Face,
        limit: usize,
        mut pair: impl FnMut(&Face, [Hit; 2]) -> Result<()>,
    ) -> Result<()> {
        let ([x, y], [r, b]) = query.bounds();
        for j in y..=b {
            for i in x..=r {
                self.work += 1;
                require(self.work <= 200_000_000, "contact query budget exceeded")?;
                let Some(ids) = self.cells.get(&[i, j]) else {
                    continue;
                };
                self.work += ids.len();
                for &k in ids {
                    let f = &self.faces[k];
                    if f.part >= limit {
                        continue;
                    }
                    let ([a, c], _) = f.bounds();
                    if i == x.max(a)
                        && j == y.max(c)
                        && let Some(range) = f.range(query)
                    {
                        pair(f, range)?;
                    }
                }
            }
        }
        Ok(())
    }
    pub fn add(&mut self, f: Face) -> Result<()> {
        let ([x, y], [r, b]) = f.bounds();
        self.work += ((r - x + 1) * (b - y + 1)) as usize;
        require(self.work <= 10_000_000, "oversized layer index")?;
        for j in y..=b {
            for i in x..=r {
                self.cells.entry([i, j]).or_default().push(self.faces.len());
            }
        }
        self.faces.push(f);
        Ok(())
    }
    pub fn layer(pieces: &[Piece], cam: Camera, cancel: &AtomicBool) -> Result<Self> {
        let mut index = Self::default();
        for (part, q) in pieces.iter().enumerate() {
            let vertices: Vec<_> = q.mesh.p.iter().map(|&p| project(cam, p)).collect();
            for (tri, &face) in q.mesh.t.iter().enumerate() {
                if tri % 4096 == 0 {
                    checkpoint(cancel)?;
                }
                let [a, b, c] = face.map(|k| q.section(k));
                require(
                    a == b || b == c || a == c,
                    "unexpected filigree section topology",
                )?;
                index.add(Face::new(
                    face.map(|k| vertices[k]),
                    part,
                    tri,
                    [a.min(b).min(c), a.max(b).max(c)],
                ))?;
            }
        }
        Ok(index)
    }
    pub fn compare(
        &mut self,
        cancel: &AtomicBool,
        mut compare: impl FnMut(&Face, &Face, [Hit; 2]) -> Result<()>,
    ) -> Result<()> {
        for j in 0..self.faces.len() {
            if j % 4096 == 0 {
                checkpoint(cancel)?;
            }
            let query = self.faces[j];
            self.visit(&query, query.part, |f, range| {
                if f.part < query.part {
                    compare(f, &query, range)?;
                }
                Ok(())
            })?;
        }
        Ok(())
    }
    pub fn scan(
        &mut self,
        dir: &Path,
        parts: &[Value],
        cam: Camera,
        cancel: &AtomicBool,
        mut pair: impl FnMut(&Face, &Face, Hit),
    ) -> Result<()> {
        let mut count = 0;
        for (part, q) in parts.iter().enumerate() {
            checkpoint(cancel)?;
            let id = q["id"].as_str().unwrap_or_default();
            require(valid_id(id) && q["node"] == part + 1, "invalid sculpt part")?;
            let path = if part + 1 == parts.len() {
                dir.join("surface.ply")
            } else {
                dir.join("parts").join(format!("{id}.ply"))
            };
            let mesh = overlap::load(&path, q, cancel)?.mesh;
            count += mesh.t.len();
            require(count <= 5_000_000, "parent triangle budget exceeded")?;
            let vertices: Vec<_> = mesh.p.iter().map(|&p| project(cam, p)).collect();
            for (tri, &face) in mesh.t.iter().enumerate() {
                if tri % 8192 == 0 {
                    checkpoint(cancel)?;
                }
                let query = Face::new(face.map(|i| vertices[i]), part, tri, [0; 2]);
                self.visit(&query, usize::MAX, |f, [hit, _]| {
                    pair(f, &query, hit);
                    Ok(())
                })?;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn face(xyz: [[f64; 3]; 3]) -> Face {
        Face::new(xyz.map(DVec3::from_array), 0, 0, [0, 1])
    }
    #[test]
    fn crossing_edges_can_be_the_only_witnesses() {
        let a = face([[-4., -1., -1.], [4., -1., 7.], [0., 3., 3.]]);
        let b = face([[-4., 1., 3.], [4., 1., 3.], [0., -3., 3.]]);
        let [lo, hi] = a.range(&b).unwrap();
        assert_eq!((lo.gap, hi.gap), (-3., 3.));
        assert_eq!(hi.xy, DVec2::new(3., 0.));
        let mut grid = Index::default();
        grid.add(a).unwrap();
        let mut hits = 0;
        grid.visit(&b, usize::MAX, |_, _| {
            hits += 1;
            Ok(())
        })
        .unwrap();
        assert_eq!(hits, 1);
    }
    #[test]
    fn containment_and_disjoint_triangles() {
        let a = face([[0., 0., 1.], [4., 0., 1.], [0., 4., 1.]]);
        let b = face([[0.5, 0.5, 2.], [1., 0.5, 3.], [0.5, 1., 7.]]);
        assert_eq!(a.range(&b).unwrap()[0].gap, -6.);
        assert_eq!(b.range(&a).unwrap()[0].gap, 1.);
        let c = face([[3., 3., 1.], [4., 3., 1.], [3., 4., 1.]]);
        assert!(a.range(&c).is_none());
    }
}
