//! Validated mesh primitives and geometry utilities.

use std::fmt;

use vre_core::{Mat4, Transform, Vec3};

const AREA_EPSILON_SQUARED: f64 = 1.0e-20;
const MAX_EXTRUDED_POLYGON_POINTS: usize = 4096;

/// A triangle mesh using zero-based vertex indices.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Mesh {
    vertices: Vec<Vec3>,
    triangles: Vec<[u32; 3]>,
}

/// Axis-aligned bounds for a mesh.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bounds3 {
    /// Minimum point.
    pub min: Vec3,
    /// Maximum point.
    pub max: Vec3,
}

/// Mesh validation or construction error.
#[derive(Clone, Debug, PartialEq)]
pub enum GeometryError {
    /// A mesh requires at least three vertices.
    TooFewVertices,
    /// A mesh requires at least one triangle.
    NoTriangles,
    /// A vertex contains NaN or infinity.
    NonFiniteVertex { index: usize },
    /// A triangle references a missing vertex.
    IndexOutOfBounds { triangle: usize, vertex: u32 },
    /// A triangle has zero or near-zero area.
    DegenerateTriangle { triangle: usize },
    /// The requested dimensions are invalid.
    InvalidDimensions,
    /// The polygon is not a simple convex polygon with nonzero area.
    InvalidPolygon,
    /// A mesh is too large for 32-bit triangle indices.
    TooManyVertices,
    /// The transform is invalid.
    InvalidTransform(String),
}

impl fmt::Display for GeometryError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TooFewVertices => formatter.write_str("a mesh needs at least three vertices"),
            Self::NoTriangles => formatter.write_str("a mesh needs at least one triangle"),
            Self::NonFiniteVertex { index } => write!(formatter, "vertex {index} is not finite"),
            Self::IndexOutOfBounds { triangle, vertex } => {
                write!(
                    formatter,
                    "triangle {triangle} references missing vertex {vertex}"
                )
            }
            Self::DegenerateTriangle { triangle } => {
                write!(formatter, "triangle {triangle} is degenerate")
            }
            Self::InvalidDimensions => {
                formatter.write_str("dimensions must be finite and positive")
            }
            Self::InvalidPolygon => {
                formatter.write_str("polygon must be simple, convex, and have nonzero area")
            }
            Self::TooManyVertices => {
                formatter.write_str("mesh exceeds the supported vertex index range")
            }
            Self::InvalidTransform(message) => write!(formatter, "invalid transform: {message}"),
        }
    }
}

impl std::error::Error for GeometryError {}

impl Mesh {
    /// Creates a mesh and validates all vertices and triangle indices.
    pub fn new(vertices: Vec<Vec3>, triangles: Vec<[u32; 3]>) -> Result<Self, GeometryError> {
        let mesh = Self {
            vertices,
            triangles,
        };
        mesh.validate()?;
        Ok(mesh)
    }

    /// Creates a centered cuboid with outward-facing triangle winding.
    pub fn cuboid(size: Vec3) -> Result<Self, GeometryError> {
        if !size.is_finite() || size.x <= 0.0 || size.y <= 0.0 || size.z <= 0.0 {
            return Err(GeometryError::InvalidDimensions);
        }
        let half = size * 0.5;
        let vertices = vec![
            Vec3::new(-half.x, -half.y, -half.z),
            Vec3::new(half.x, -half.y, -half.z),
            Vec3::new(half.x, half.y, -half.z),
            Vec3::new(-half.x, half.y, -half.z),
            Vec3::new(-half.x, -half.y, half.z),
            Vec3::new(half.x, -half.y, half.z),
            Vec3::new(half.x, half.y, half.z),
            Vec3::new(-half.x, half.y, half.z),
        ];
        let triangles = vec![
            [0, 2, 1],
            [0, 3, 2],
            [4, 5, 6],
            [4, 6, 7],
            [0, 1, 5],
            [0, 5, 4],
            [1, 2, 6],
            [1, 6, 5],
            [2, 3, 7],
            [2, 7, 6],
            [3, 0, 4],
            [3, 4, 7],
        ];
        Self::new(vertices, triangles)
    }

    /// Extrudes a convex 2D polygon in the XY plane along Z.
    ///
    /// The polygon may be supplied in either winding direction. Convexity is required
    /// because the deterministic fan triangulator is intentionally small at this stage.
    /// Profiles are bounded to 4096 points to keep intersection validation predictable.
    pub fn extruded_polygon_xy(points: &[[f64; 2]], depth: f64) -> Result<Self, GeometryError> {
        if !(3..=MAX_EXTRUDED_POLYGON_POINTS).contains(&points.len())
            || !depth.is_finite()
            || depth <= 0.0
        {
            return Err(GeometryError::InvalidPolygon);
        }
        let mut polygon = points.to_vec();
        if polygon
            .iter()
            .any(|point| !point[0].is_finite() || !point[1].is_finite())
        {
            return Err(GeometryError::InvalidPolygon);
        }

        let mut twice_area = 0.0;
        for index in 0..polygon.len() {
            let current = polygon[index];
            let next = polygon[(index + 1) % polygon.len()];
            twice_area += current[0] * next[1] - next[0] * current[1];
        }
        if !twice_area.is_finite() || twice_area.abs() <= 1.0e-10 {
            return Err(GeometryError::InvalidPolygon);
        }

        let mut turn_sign = 0_i8;
        for index in 0..polygon.len() {
            let a = polygon[index];
            let b = polygon[(index + 1) % polygon.len()];
            let c = polygon[(index + 2) % polygon.len()];
            let cross = (b[0] - a[0]) * (c[1] - b[1]) - (b[1] - a[1]) * (c[0] - b[0]);
            if !cross.is_finite() {
                return Err(GeometryError::InvalidPolygon);
            }
            if cross.abs() <= 1.0e-10 {
                continue;
            }
            let sign = if cross > 0.0 { 1 } else { -1 };
            if turn_sign != 0 && turn_sign != sign {
                return Err(GeometryError::InvalidPolygon);
            }
            turn_sign = sign;
        }
        if turn_sign == 0 || polygon_has_self_intersections(&polygon) {
            return Err(GeometryError::InvalidPolygon);
        }
        if twice_area < 0.0 {
            polygon.reverse();
        }

        let count = polygon.len();
        if count.checked_mul(2).is_none() || count * 2 > u32::MAX as usize {
            return Err(GeometryError::TooManyVertices);
        }
        let half_depth = depth * 0.5;
        let mut vertices = Vec::with_capacity(count * 2);
        for point in &polygon {
            vertices.push(Vec3::new(point[0], point[1], half_depth));
        }
        for point in &polygon {
            vertices.push(Vec3::new(point[0], point[1], -half_depth));
        }

        let mut triangles = Vec::with_capacity(count * 4 - 4);
        for index in 1..(count - 1) {
            triangles.push([0, index as u32, (index + 1) as u32]);
            triangles.push([
                count as u32,
                (count + index + 1) as u32,
                (count + index) as u32,
            ]);
        }
        for index in 0..count {
            let next = (index + 1) % count;
            let front_a = index as u32;
            let front_b = next as u32;
            let back_a = (count + index) as u32;
            let back_b = (count + next) as u32;
            triangles.push([front_a, back_a, back_b]);
            triangles.push([front_a, back_b, front_b]);
        }
        Self::new(vertices, triangles)
    }

    /// Returns the vertex array.
    #[must_use]
    pub fn vertices(&self) -> &[Vec3] {
        &self.vertices
    }

    /// Returns the triangle index array.
    #[must_use]
    pub fn triangles(&self) -> &[[u32; 3]] {
        &self.triangles
    }

    /// Returns the axis-aligned bounds.
    #[must_use]
    pub fn bounds(&self) -> Option<Bounds3> {
        let first = *self.vertices.first()?;
        let mut bounds = Bounds3 {
            min: first,
            max: first,
        };
        for vertex in self.vertices.iter().skip(1) {
            bounds.min.x = bounds.min.x.min(vertex.x);
            bounds.min.y = bounds.min.y.min(vertex.y);
            bounds.min.z = bounds.min.z.min(vertex.z);
            bounds.max.x = bounds.max.x.max(vertex.x);
            bounds.max.y = bounds.max.y.max(vertex.y);
            bounds.max.z = bounds.max.z.max(vertex.z);
        }
        Some(bounds)
    }

    /// Validates vertices, indices, and non-degenerate triangles.
    pub fn validate(&self) -> Result<(), GeometryError> {
        if self.vertices.len() < 3 {
            return Err(GeometryError::TooFewVertices);
        }
        if self.triangles.is_empty() {
            return Err(GeometryError::NoTriangles);
        }
        for (index, vertex) in self.vertices.iter().enumerate() {
            if !vertex.is_finite() {
                return Err(GeometryError::NonFiniteVertex { index });
            }
        }
        for (triangle_index, triangle) in self.triangles.iter().enumerate() {
            for vertex_index in triangle {
                if *vertex_index as usize >= self.vertices.len() {
                    return Err(GeometryError::IndexOutOfBounds {
                        triangle: triangle_index,
                        vertex: *vertex_index,
                    });
                }
            }
            let a = self.vertices[triangle[0] as usize];
            let b = self.vertices[triangle[1] as usize];
            let c = self.vertices[triangle[2] as usize];
            if (b - a).cross(c - a).length_squared() <= AREA_EPSILON_SQUARED {
                return Err(GeometryError::DegenerateTriangle {
                    triangle: triangle_index,
                });
            }
        }
        Ok(())
    }

    /// Returns a transformed copy of this mesh using a local TRS transform.
    pub fn transformed(&self, transform: Transform) -> Result<Self, GeometryError> {
        let matrix = transform
            .to_matrix()
            .map_err(|error| GeometryError::InvalidTransform(error.to_string()))?;
        self.transformed_by(matrix)
    }

    /// Returns a transformed copy of this mesh using an affine matrix.
    ///
    /// Matrix transforms are required for scene hierarchies because parent non-uniform
    /// scales combined with child rotations can produce shear.
    pub fn transformed_by(&self, matrix: Mat4) -> Result<Self, GeometryError> {
        if !matrix.is_valid() {
            return Err(GeometryError::InvalidTransform(
                "matrix must be finite and affine".to_owned(),
            ));
        }
        let vertices = self
            .vertices
            .iter()
            .map(|vertex| matrix.transform_point(*vertex))
            .collect();
        Self::new(vertices, self.triangles.clone())
    }

    /// Merges two meshes without changing either source mesh.
    pub fn merged(&self, other: &Self) -> Result<Self, GeometryError> {
        let offset =
            u32::try_from(self.vertices.len()).map_err(|_| GeometryError::TooManyVertices)?;
        let total = self
            .vertices
            .len()
            .checked_add(other.vertices.len())
            .ok_or(GeometryError::TooManyVertices)?;
        if total > u32::MAX as usize {
            return Err(GeometryError::TooManyVertices);
        }
        let mut vertices = Vec::with_capacity(total);
        vertices.extend_from_slice(&self.vertices);
        vertices.extend_from_slice(&other.vertices);
        let mut triangles = Vec::with_capacity(self.triangles.len() + other.triangles.len());
        triangles.extend_from_slice(&self.triangles);
        triangles.extend(other.triangles.iter().map(|triangle| {
            [
                triangle[0] + offset,
                triangle[1] + offset,
                triangle[2] + offset,
            ]
        }));
        Self::new(vertices, triangles)
    }
}

fn polygon_has_self_intersections(points: &[[f64; 2]]) -> bool {
    let count = points.len();
    for first in 0..count {
        let first_next = (first + 1) % count;
        let a = points[first];
        let b = points[first_next];
        for second in (first + 1)..count {
            let second_next = (second + 1) % count;
            if second == first_next || second_next == first {
                continue;
            }
            if segments_intersect(a, b, points[second], points[second_next]) {
                return true;
            }
        }
    }
    false
}

fn segments_intersect(a: [f64; 2], b: [f64; 2], c: [f64; 2], d: [f64; 2]) -> bool {
    const EPSILON: f64 = 1.0e-10;
    let orient = |p: [f64; 2], q: [f64; 2], r: [f64; 2]| {
        (q[0] - p[0]) * (r[1] - p[1]) - (q[1] - p[1]) * (r[0] - p[0])
    };
    let on_segment = |p: [f64; 2], q: [f64; 2], r: [f64; 2]| {
        r[0] >= p[0].min(q[0]) - EPSILON
            && r[0] <= p[0].max(q[0]) + EPSILON
            && r[1] >= p[1].min(q[1]) - EPSILON
            && r[1] <= p[1].max(q[1]) + EPSILON
    };

    let o1 = orient(a, b, c);
    let o2 = orient(a, b, d);
    let o3 = orient(c, d, a);
    let o4 = orient(c, d, b);
    if !o1.is_finite() || !o2.is_finite() || !o3.is_finite() || !o4.is_finite() {
        return true;
    }

    let proper_crossing = ((o1 > EPSILON && o2 < -EPSILON) || (o1 < -EPSILON && o2 > EPSILON))
        && ((o3 > EPSILON && o4 < -EPSILON) || (o3 < -EPSILON && o4 > EPSILON));
    proper_crossing
        || (o1.abs() <= EPSILON && on_segment(a, b, c))
        || (o2.abs() <= EPSILON && on_segment(a, b, d))
        || (o3.abs() <= EPSILON && on_segment(c, d, a))
        || (o4.abs() <= EPSILON && on_segment(c, d, b))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cuboid_has_eight_vertices_and_twelve_triangles() {
        let mesh = Mesh::cuboid(Vec3::new(2.0, 4.0, 6.0)).expect("valid cuboid");
        assert_eq!(mesh.vertices().len(), 8);
        assert_eq!(mesh.triangles().len(), 12);
        assert_eq!(
            mesh.bounds(),
            Some(Bounds3 {
                min: Vec3::new(-1.0, -2.0, -3.0),
                max: Vec3::new(1.0, 2.0, 3.0),
            })
        );
    }

    #[test]
    fn extruded_polygon_builds_a_closed_prism() {
        let mesh = Mesh::extruded_polygon_xy(
            &[[-1.0, 0.0], [1.0, 0.0], [0.8, 2.0], [0.0, 3.0], [-0.8, 2.0]],
            0.2,
        )
        .expect("convex profile");
        assert_eq!(mesh.vertices().len(), 10);
        assert_eq!(mesh.triangles().len(), 16);
        mesh.validate().expect("valid mesh");
    }

    #[test]
    fn clockwise_polygon_is_accepted() {
        let mesh =
            Mesh::extruded_polygon_xy(&[[-1.0, 0.0], [-0.8, 2.0], [0.8, 2.0], [1.0, 0.0]], 0.1)
                .expect("clockwise profile");
        mesh.validate().expect("valid mesh");
    }

    #[test]
    fn concave_polygon_is_rejected() {
        let result = Mesh::extruded_polygon_xy(
            &[[0.0, 0.0], [2.0, 0.0], [1.0, 1.0], [2.0, 2.0], [0.0, 2.0]],
            0.1,
        );
        assert_eq!(result, Err(GeometryError::InvalidPolygon));
    }

    #[test]
    fn oversized_extrusion_profile_is_rejected_before_quadratic_validation() {
        let points = vec![[0.0, 0.0]; MAX_EXTRUDED_POLYGON_POINTS + 1];
        assert_eq!(
            Mesh::extruded_polygon_xy(&points, 0.1),
            Err(GeometryError::InvalidPolygon)
        );
    }

    #[test]
    fn self_intersecting_star_profile_is_rejected() {
        let star = [
            [0.0, 1.0],
            [0.588, -0.809],
            [-0.951, 0.309],
            [0.951, 0.309],
            [-0.588, -0.809],
        ];
        assert_eq!(
            Mesh::extruded_polygon_xy(&star, 0.1),
            Err(GeometryError::InvalidPolygon)
        );
    }

    #[test]
    fn invalid_triangle_index_is_rejected() {
        let result = Mesh::new(
            vec![
                Vec3::ZERO,
                Vec3::new(1.0, 0.0, 0.0),
                Vec3::new(0.0, 1.0, 0.0),
            ],
            vec![[0, 1, 3]],
        );
        assert!(matches!(
            result,
            Err(GeometryError::IndexOutOfBounds { .. })
        ));
    }

    #[test]
    fn merge_offsets_triangle_indices() {
        let cube = Mesh::cuboid(Vec3::ONE).expect("cube");
        let merged = cube.merged(&cube).expect("merged");
        assert_eq!(merged.vertices().len(), 16);
        assert_eq!(merged.triangles()[12], [8, 10, 9]);
    }
}
