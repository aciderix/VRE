//! Unsigned distance between two named triangle surfaces in the compiled scene.
//! A witness is local evidence. Closed-shell containment needs a separate test.
use glam::DVec3;
use serde_json::{Value, json};
use std::ops::{ControlFlow, Range};
use vre_core::{Mesh, Result, Scene, err};

#[derive(Debug, Clone, serde::Deserialize, serde::Serialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Clearance {
    /// Stable ID of the first mesh part.
    pub a: String,
    /// Stable ID of a different mesh part.
    pub b: String,
    /// Distances at or below this nonnegative threshold in metres count as near.
    #[schemars(range(min = 0.0))]
    pub tolerance_m: f64,
}

const MAX_TRIANGLES: usize = 150_000;
const MAX_BOX_PAIRS: usize = 2_000_000;
const MAX_FACE_PAIRS: usize = 500_000;
const BUDGET_ERROR: &str =
    "clearance traversal limit exceeded, isolate smaller parts or inspect a lower level of detail";

struct Face {
    index: usize,
    p: [DVec3; 3],
    normal: DVec3,
}

impl Face {
    fn edge(&self, i: usize) -> (DVec3, DVec3) {
        (self.p[i], self.p[(i + 1) % 3])
    }

    // Half-space signs are unchanged by projecting along the face normal.
    fn signs(&self, point: DVec3) -> [f64; 3] {
        std::array::from_fn(|i| {
            let (a, b) = self.edge(i);
            (b - a).cross(point - a).dot(self.normal)
        })
    }

    fn closest(&self, point: DVec3) -> DVec3 {
        if self.signs(point).iter().all(|&d| d >= 0.) {
            let height = (point - self.p[0]).dot(self.normal);
            return point - self.normal * (height / self.normal.length_squared());
        }
        let mut nearest = self.p[0];
        for i in 0..3 {
            let (a, b) = self.edge(i);
            let u = b - a;
            let t = (point - a).dot(u) / u.length_squared();
            let q = if t >= 1. { b } else { a + u * t.max(0.) };
            if point.distance_squared(q) < point.distance_squared(nearest) {
                nearest = q;
            }
        }
        nearest
    }

    // Check both sides of the plane. An edge crossing the boundary of the
    // triangle gives distance zero but cannot establish a strict piercing.
    fn intersection(&self, (a, b): (DVec3, DVec3)) -> Option<(DVec3, bool)> {
        let da = (a - self.p[0]).dot(self.normal);
        let db = (b - self.p[0]).dot(self.normal);
        if (da >= 0. && db >= 0.) || (da <= 0. && db <= 0.) {
            return None;
        }
        let point = a + (b - a) * (da / (da - db));
        let margin = self.signs(point).into_iter().fold(f64::INFINITY, f64::min);
        if margin < 0. {
            return None;
        }
        // Suppress crossing evidence near a face edge or segment endpoint.
        // The user's reporting tolerance never changes the intersection test.
        let strict = margin > 1e-10 * self.normal.length_squared()
            && da.abs().min(db.abs()) > 1e-10 * (da - db).abs();
        Some((point, strict))
    }
}

fn faces(scene: &Scene, id: &str) -> Result<Vec<Face>> {
    let mut matched = scene.parts.iter().filter(|p| p.id == id);
    let mesh = matched
        .next()
        .and_then(|part| part.mesh.as_ref())
        .ok_or_else(|| {
            vre_core::Error::not_found("mesh part", id)
                .with_hint("clearance compares two named mesh parts")
        })?;
    if id.is_empty() || matched.next().is_some() {
        return Err(err!("ambiguous clearance target '{id}'"));
    }
    if !(1..=MAX_TRIANGLES).contains(&mesh.indices.len()) {
        return Err(vre_core::Error::limit(format!(
            "{id}: clearance needs 1..={MAX_TRIANGLES} triangles"
        ))
        .with_target(id));
    }
    mesh.indices
        .iter()
        .enumerate()
        .map(|(index, ids)| {
            let mut p = [DVec3::ZERO; 3];
            for (v, &i) in p.iter_mut().zip(ids) {
                let xyz = mesh
                    .positions
                    .get(i as usize)
                    .ok_or_else(|| format!("{id}: invalid vertex index on triangle {index}"))?;
                *v = DVec3::from_array(xyz.map(f64::from));
            }
            let normal = (p[1] - p[0]).cross(p[2] - p[0]);
            if !normal.is_finite() || normal.length_squared() == 0. {
                return Err(err!("{id}: degenerate or nonfinite triangle {index}"));
            }
            Ok(Face { index, p, normal })
        })
        .collect()
}

// Median splits bound tree depth even for coincident faces. The range is
// into the reordered buffer, while Face::index retains source numbering.
struct Tree {
    lo: DVec3,
    hi: DVec3,
    range: Range<usize>,
    children: Option<Box<[Tree; 2]>>,
}

impl Tree {
    fn build(faces: &mut [Face], start: usize) -> Self {
        let mut lo = DVec3::splat(f64::INFINITY);
        let mut hi = -lo;
        for face in faces.iter() {
            for p in face.p {
                lo = lo.min(p);
                hi = hi.max(p);
            }
        }
        let children = (faces.len() > 4).then(|| {
            let axis = (hi - lo).max_position();
            let center = |f: &Face| f.p[0][axis] + f.p[1][axis] + f.p[2][axis];
            let mid = faces.len() / 2;
            faces.select_nth_unstable_by(mid, |a, b| {
                center(a).total_cmp(&center(b)).then(a.index.cmp(&b.index))
            });
            let (l, r) = faces.split_at_mut(mid);
            Box::new([Self::build(l, start), Self::build(r, start + mid)])
        });
        Self {
            lo,
            hi,
            range: start..start + faces.len(),
            children,
        }
    }

    fn lower_bound_squared(&self, other: &Self) -> f64 {
        (self.lo - other.hi)
            .max(other.lo - self.hi)
            .max(DVec3::ZERO)
            .length_squared()
    }
}

struct Witness {
    squared: f64,
    points: [DVec3; 2],
    triangles: [usize; 2],
    piercing: Option<(usize, usize)>,
}

impl Witness {
    fn new() -> Self {
        Self {
            squared: f64::INFINITY,
            points: [DVec3::ZERO; 2],
            triangles: [0; 2],
            piercing: None,
        }
    }

    fn compare(&mut self, a: &Face, b: &Face) {
        let mut update = |p: DVec3, q: DVec3, piercing| {
            let squared = p.distance_squared(q);
            if squared < self.squared {
                *self = Self {
                    squared,
                    points: [p, q],
                    triangles: [a.index, b.index],
                    piercing,
                };
            }
        };
        for (owner, (edges, plane)) in [(a, b), (b, a)].into_iter().enumerate() {
            for i in 0..3 {
                if let Some((point, strict)) = plane.intersection(edges.edge(i)) {
                    update(point, point, strict.then_some((owner, i)));
                    return;
                }
            }
        }
        // For disjoint triangles a minimum occurs at a vertex against the
        // opposite triangle, or between two edge interiors. Parallel edges
        // always admit an equivalent endpoint minimum.
        for p in a.p {
            update(p, b.closest(p), None);
        }
        for q in b.p {
            update(a.closest(q), q, None);
        }
        for i in 0..3 {
            let (p, r) = a.edge(i);
            let u = r - p;
            for j in 0..3 {
                let (q, s) = b.edge(j);
                let v = s - q;
                // Cross products avoid subtracting almost equal squared
                // lengths for nearly parallel lines.
                let n = u.cross(v);
                let denom = n.length_squared();
                if denom == 0. {
                    continue;
                }
                let d = q - p;
                let x = d.cross(v).dot(n) / denom;
                let y = d.cross(u).dot(n) / denom;
                if (0.0..=1.0).contains(&x) && (0.0..=1.0).contains(&y) {
                    let left = p + u * x;
                    let right = if d.dot(n) == 0. { left } else { q + v * y };
                    update(left, right, None);
                }
            }
        }
    }
}

#[derive(Default)]
struct Tests {
    boxes: usize,
    triangles: usize,
}

impl Tests {
    fn visit(&mut self, faces: [&[Face]; 2], nodes: [&Tree; 2], best: &mut Witness) -> Result<()> {
        self.boxes += 1;
        if self.boxes > MAX_BOX_PAIRS {
            return Err(vre_core::Error::limit(BUDGET_ERROR));
        }
        let [a, b] = nodes;
        if a.lower_bound_squared(b) >= best.squared {
            return Ok(());
        }
        let larger = usize::from(a.range.len() < b.range.len());
        if let Some(children) = &nodes[larger].children {
            let other = nodes[1 - larger];
            let first = usize::from(
                children[0].lower_bound_squared(other) > children[1].lower_bound_squared(other),
            );
            for i in [first, 1 - first] {
                let mut next = nodes;
                next[larger] = &children[i];
                self.visit(faces, next, best)?;
                if best.squared == 0. {
                    break;
                }
            }
        } else {
            for left in &faces[0][a.range.clone()] {
                for right in &faces[1][b.range.clone()] {
                    self.triangles += 1;
                    if self.triangles > MAX_FACE_PAIRS {
                        return Err(vre_core::Error::limit(BUDGET_ERROR));
                    }
                    best.compare(left, right);
                    if best.squared == 0. {
                        return Ok(());
                    }
                }
            }
        }
        Ok(())
    }
}

/// Measure the nearest two points on distinct evaluated mesh parts, in metres.
/// The measurement never changes the project. Its triangle IDs belong to this
/// evaluation and can change after a geometry edit or tessellation change.
pub fn measure(scene: &Scene, spec: &Clearance) -> Result<Value> {
    if spec.a == spec.b || !spec.tolerance_m.is_finite() || spec.tolerance_m < 0. {
        return Err(
            "clearance needs distinct mesh IDs and a nonnegative finite tolerance_m".into(),
        );
    }
    let ids = [&spec.a, &spec.b];
    let mut left = faces(scene, &spec.a)?;
    let mut right = faces(scene, &spec.b)?;
    let a = Tree::build(&mut left, 0);
    let b = Tree::build(&mut right, 0);
    let mut best = Witness::new();
    let mut tests = Tests::default();
    tests.visit([&left, &right], [&a, &b], &mut best)?;
    let distance = best.squared.sqrt();
    let witness = |i: usize| json!({"part_id":ids[i],"triangle":best.triangles[i],"point_m":best.points[i].to_array()});
    let crossing = best.piercing.map(|(owner, i)| {
        json!({
            "edge_part_id":ids[owner],"edge_corners":[i,(i+1)%3],"face_part_id":ids[1-owner]
        })
    });
    Ok(json!({
        "a":witness(0), "b":witness(1),
        "distance_m": distance, "tolerance_m":spec.tolerance_m,
        "relation":if distance <= spec.tolerance_m {"near"} else {"clear"},
        "crossing":crossing,
        "tests":{"box_pairs":tests.boxes,"triangle_pairs":tests.triangles},
        "scope":"Unsigned triangle-surface distance. A null crossing does not exclude other intersections. Containment and penetration depth are untested."
    }))
}

/// A mesh part's faces under a bounding-volume tree, built once and reused
/// across many pairs. Degenerate, nonfinite and out-of-range triangles are
/// skipped and counted: one bad face must not hide a whole assembly.
pub(crate) struct Surface {
    faces: Vec<Face>,
    tree: Tree,
    pub(crate) skipped: usize,
}

impl Surface {
    pub(crate) fn new(mesh: &Mesh) -> Self {
        let mut skipped = 0;
        let mut faces = Vec::with_capacity(mesh.indices.len());
        for (index, ids) in mesh.indices.iter().enumerate() {
            let mut p = [DVec3::ZERO; 3];
            let mut valid = true;
            for (v, &i) in p.iter_mut().zip(ids) {
                match mesh.positions.get(i as usize) {
                    Some(xyz) => *v = DVec3::from_array(xyz.map(f64::from)),
                    None => valid = false,
                }
            }
            let normal = (p[1] - p[0]).cross(p[2] - p[0]);
            if !valid || !normal.is_finite() || normal.length_squared() == 0. {
                skipped += 1;
                continue;
            }
            faces.push(Face { index, p, normal });
        }
        let tree = Tree::build(&mut faces, 0);
        Self {
            faces,
            tree,
            skipped,
        }
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.faces.is_empty()
    }

    /// Lowest and highest corners of the axis-aligned bounds.
    pub(crate) fn bounds(&self) -> (DVec3, DVec3) {
        (self.tree.lo, self.tree.hi)
    }
}

/// How two surfaces meet within a tolerance.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Contact {
    /// No two points are within the tolerance.
    Clear,
    /// Points within the tolerance, and no edge strictly pierces a face.
    Touch(DVec3),
    /// An edge of one surface strictly pierces a face of the other.
    Crossing(DVec3),
    /// The work limit ran out first. A point within the tolerance, if found.
    Undetermined(Option<DVec3>),
}

const CONTACT_BOXES: usize = 200_000;
const CONTACT_TRIANGLES: usize = 100_000;

enum Stop {
    Support(DVec3),
    Crossing(DVec3),
    Exhausted,
}

struct Search<'s> {
    faces: [&'s [Face]; 2],
    tolerance_squared: f64,
    support: bool,
    budget: usize,
    near: Option<DVec3>,
    boxes: usize,
    triangles: usize,
}

impl Search<'_> {
    // Unlike the nearest-pair search, every box pair within the tolerance is
    // visited, because a touch elsewhere does not exclude a crossing.
    fn visit(&mut self, nodes: [&Tree; 2]) -> ControlFlow<Stop> {
        let [a, b] = nodes;
        if a.lower_bound_squared(b) > self.tolerance_squared {
            return ControlFlow::Continue(());
        }
        self.boxes += 1;
        if self.boxes > CONTACT_BOXES {
            return ControlFlow::Break(Stop::Exhausted);
        }
        let larger = usize::from(a.range.len() < b.range.len());
        if let Some(children) = &nodes[larger].children {
            for child in children.iter() {
                let mut next = nodes;
                next[larger] = child;
                self.visit(next)?;
            }
            return ControlFlow::Continue(());
        }
        for f in &self.faces[0][a.range.clone()] {
            for g in &self.faces[1][b.range.clone()] {
                if self.triangles >= self.budget {
                    return ControlFlow::Break(Stop::Exhausted);
                }
                self.triangles += 1;
                if self.support {
                    // Evaluate the vertical separation at a common XZ point.
                    // A small horizontal gap alone cannot carry the part.
                    if let Some((least, point, _)) = crate::vertical::gaps(&f.p, &g.p)
                        && least * least <= self.tolerance_squared
                    {
                        return ControlFlow::Break(Stop::Support(point));
                    }
                    continue;
                }
                for (edges, plane) in [(f, g), (g, f)] {
                    for i in 0..3 {
                        if let Some((point, true)) = plane.intersection(edges.edge(i)) {
                            return ControlFlow::Break(Stop::Crossing(point));
                        }
                    }
                }
                if self.near.is_none() {
                    let mut witness = Witness::new();
                    witness.compare(f, g);
                    if witness.squared <= self.tolerance_squared {
                        self.near = Some(witness.points[0]);
                    }
                }
            }
        }
        ControlFlow::Continue(())
    }
}

/// Classify how two surfaces meet within `tolerance` metres, and count the
/// triangle pairs tested. Each pair is limited to 200,000 box pairs and
/// 100,000 triangle pairs.
pub(crate) fn contact(
    a: &Surface,
    b: &Surface,
    tolerance: f64,
    support: bool,
    remaining: usize,
) -> (Contact, usize) {
    // A seat allows at most tolerance metres of vertical mismatch, even
    // when an edge just pierces a face due to f32 rounding.
    if support && (a.tree.lo.y - b.tree.hi.y).abs() > tolerance {
        return (Contact::Clear, 0);
    }
    let mut search = Search {
        faces: [&a.faces, &b.faces],
        tolerance_squared: tolerance * tolerance,
        support,
        budget: remaining.min(CONTACT_TRIANGLES),
        near: None,
        boxes: 0,
        triangles: 0,
    };
    let contact = match search.visit([&a.tree, &b.tree]) {
        ControlFlow::Break(Stop::Support(point)) => Contact::Touch(point),
        ControlFlow::Break(Stop::Crossing(point)) => Contact::Crossing(point),
        ControlFlow::Break(Stop::Exhausted) => Contact::Undetermined(search.near),
        ControlFlow::Continue(()) => match search.near {
            Some(point) => Contact::Touch(point),
            None => Contact::Clear,
        },
    };
    (contact, search.triangles)
}

/// Minimum distance between two surfaces in metres, or `None` when the
/// limits of `measure` run out.
pub(crate) fn distance(a: &Surface, b: &Surface) -> Option<f64> {
    if a.is_empty() || b.is_empty() {
        return None;
    }
    let mut best = Witness::new();
    let mut tests = Tests::default();
    tests
        .visit([&a.faces, &b.faces], [&a.tree, &b.tree], &mut best)
        .ok()?;
    Some(best.squared.sqrt())
}

#[cfg(test)]
mod tests {
    use super::*;
    use vre_core::{Material, Mesh, Part};

    fn sample(b: [[f32; 3]; 3]) -> Scene {
        let part = |id: &str, positions: [[f32; 3]; 3]| Part {
            relations: Vec::new(),
            role: None,
            provenance: None,
            id: id.into(),
            name: id.into(),
            parent: None,
            material: Material::default(),
            mesh: Some(Mesh {
                positions: positions.to_vec(),
                indices: vec![[0, 1, 2]],
            }),
        };
        Scene {
            id: "test".into(),
            name: "Clearance".into(),
            brief: String::new(),
            parts: vec![
                part("a", [[0., 0., 0.], [2., 0., 0.], [0., 2., 0.]]),
                part("b", b),
            ],
        }
    }
    fn pair() -> Clearance {
        Clearance {
            a: "a".into(),
            b: "b".into(),
            tolerance_m: 0.1,
        }
    }

    #[test]
    fn distinguishes_gaps_touches_crossings_and_overlapping_boxes() {
        for (points, expected, crossing) in [
            ([[0.2, 0.2, 1.], [1., 0.2, 2.], [0.2, 1., 2.]], 1., false),
            ([[0.2, 0.2, -1.], [0.2, 0.2, 1.], [1., 0.2, 1.]], 0., true),
            ([[1., 0., 0.], [2., -1., 0.], [1., -1., 0.]], 0., false),
            (
                [[1.5, 1.5, 0.], [2., 1.5, 0.], [1.5, 2., 0.]],
                0.5f64.sqrt(),
                false,
            ),
            ([[0., 1., 0.], [-1., 0., 0.], [1., 1., 0.]], 0., false),
            // Two edge interiors are closest, no endpoint realizes the minimum.
            ([[1., -1., 0.5], [1., 1., 0.5], [1., -1., 2.]], 0.5, false),
        ] {
            let scene = sample(points);
            let result = measure(&scene, &pair()).unwrap();
            assert!((result["distance_m"].as_f64().unwrap() - expected).abs() < 1e-8);
            assert_eq!(
                result["relation"],
                if expected == 0. { "near" } else { "clear" }
            );
            assert_eq!(!result["crossing"].is_null(), crossing);
            let mut other = pair();
            std::mem::swap(&mut other.a, &mut other.b);
            assert_eq!(
                measure(&scene, &other).unwrap()["distance_m"],
                result["distance_m"]
            );
        }
    }

    #[test]
    fn rejects_invalid_mesh_or_request() {
        let mut scene = sample([[1., 0., 1.], [1., 1., 1.], [2., 1., 1.]]);
        assert!(
            measure(
                &scene,
                &Clearance {
                    a: "b".into(),
                    ..pair()
                }
            )
            .is_err()
        );
        assert!(
            measure(
                &scene,
                &Clearance {
                    tolerance_m: f64::NAN,
                    ..pair()
                }
            )
            .is_err()
        );
        assert!(
            measure(
                &scene,
                &Clearance {
                    b: "missing".into(),
                    ..pair()
                }
            )
            .is_err()
        );
        scene.parts[0].mesh.as_mut().unwrap().indices[0][0] = 42;
        assert!(measure(&scene, &pair()).is_err());
    }

    #[test]
    fn profile_assembly_exposes_the_nearest_measured_points() {
        let source: vre_core::Document =
            serde_json::from_str(include_str!("../examples/plume.json")).unwrap();
        let spec: Clearance =
            serde_json::from_str(include_str!("../examples/plume.contact.json")).unwrap();
        let scene = source.compile().unwrap();
        let answer = measure(&scene, &spec).unwrap();
        let d = answer["distance_m"].as_f64().unwrap();
        assert!(d > 0. && d < spec.tolerance_m);
        assert!(answer["crossing"].is_null());
        let mut oversized = source;
        oversized.parameters.get_mut("jewel").unwrap().value = 0.011;
        let hit = measure(&oversized.compile().unwrap(), &spec).unwrap();
        assert_eq!(hit["distance_m"], 0.);
        assert!(!hit["crossing"].is_null());
    }
}
