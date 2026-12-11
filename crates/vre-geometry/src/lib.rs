//! Validated mesh primitives and geometry utilities.

use std::fmt;

use vre_core::{Mat4, Transform, Vec3};

const AREA_EPSILON_SQUARED: f64 = 1.0e-20;
const MAX_EXTRUDED_POLYGON_POINTS: usize = 4096;
const MAX_SWEEP_PATH_POINTS: usize = 256;
const MAX_SWEEP_VERTEX_COUNT: usize = 262_144;
const MAX_REVOLUTION_PROFILE_POINTS: usize = 256;
const MAX_REVOLUTION_SEGMENTS: usize = 256;
const MAX_REVOLVED_VERTEX_COUNT: usize = 262_144;
const MAX_BEZIER_PATCH_SEGMENTS: usize = 128;
const MAX_BEZIER_PATCH_VERTICES: usize = 262_144;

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
    /// The sweep path contains invalid, repeated, or reversing stations.
    InvalidPath,
    /// A revolved profile has invalid radii or non-monotonic stations.
    InvalidRevolutionProfile,
    /// A bicubic Bézier patch has invalid control points.
    InvalidBezierPatch,
    /// A bicubic Bézier patch resolution is outside its supported range.
    InvalidBezierPatchResolution,
    /// The requested revolution segment count is outside its supported range.
    InvalidRevolutionSegments,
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
            Self::InvalidPath => formatter
                .write_str("sweep path must contain finite, distinct stations without reversals"),
            Self::InvalidRevolutionProfile => formatter.write_str(
                "revolution profile must have finite positive radii and strictly monotonic heights",
            ),
            Self::InvalidRevolutionSegments => {
                formatter.write_str("revolution segment count must be between 3 and 256")
            }
            Self::InvalidBezierPatch => formatter
                .write_str("bicubic Bézier patch requires exactly 16 finite control points"),
            Self::InvalidBezierPatchResolution => formatter
                .write_str("Bézier patch subdivisions must be between 2 and 128 on each axis"),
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
    /// Profiles are bounded to 4096 points to keep validation work predictable.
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

    /// Revolves a meridian profile around the local Z axis to create a capped mesh.
    ///
    /// Each profile station is `[radius, z]` in meters. Heights must be strictly
    /// monotonic (ascending or descending), radii must be positive, and the profile
    /// must stay away from the axis. The first and last rings receive planar caps.
    /// The segment count controls circumferential tessellation.
    pub fn revolved_profile(profile: &[[f64; 2]], segments: usize) -> Result<Self, GeometryError> {
        if !(2..=MAX_REVOLUTION_PROFILE_POINTS).contains(&profile.len()) {
            return Err(GeometryError::InvalidRevolutionProfile);
        }
        if !(3..=MAX_REVOLUTION_SEGMENTS).contains(&segments) {
            return Err(GeometryError::InvalidRevolutionSegments);
        }

        for point in profile {
            if !point[0].is_finite() || point[0] <= 0.0 || !point[1].is_finite() {
                return Err(GeometryError::InvalidRevolutionProfile);
            }
        }

        let ascending = profile[1][1] > profile[0][1];
        for pair in profile.windows(2) {
            let height_delta = pair[1][1] - pair[0][1];
            if !height_delta.is_finite()
                || height_delta.abs() <= 1.0e-10
                || (height_delta > 0.0) != ascending
            {
                return Err(GeometryError::InvalidRevolutionProfile);
            }
        }

        let ring_vertex_count = profile
            .len()
            .checked_mul(segments)
            .ok_or(GeometryError::TooManyVertices)?;
        let vertex_count = ring_vertex_count
            .checked_add(2)
            .ok_or(GeometryError::TooManyVertices)?;
        if vertex_count > MAX_REVOLVED_VERTEX_COUNT || vertex_count > u32::MAX as usize {
            return Err(GeometryError::TooManyVertices);
        }

        let side_triangle_count = (profile.len() - 1)
            .checked_mul(segments)
            .and_then(|value| value.checked_mul(2))
            .ok_or(GeometryError::TooManyVertices)?;
        let cap_triangle_count = segments
            .checked_mul(2)
            .ok_or(GeometryError::TooManyVertices)?;
        let triangle_count = side_triangle_count
            .checked_add(cap_triangle_count)
            .ok_or(GeometryError::TooManyVertices)?;

        let mut vertices = Vec::with_capacity(vertex_count);
        for station in profile {
            for segment in 0..segments {
                let angle = std::f64::consts::TAU * segment as f64 / segments as f64;
                vertices.push(Vec3::new(
                    station[0] * angle.cos(),
                    station[0] * angle.sin(),
                    station[1],
                ));
            }
        }
        let start_center = ring_vertex_count as u32;
        let end_center = start_center + 1;
        vertices.push(Vec3::new(0.0, 0.0, profile[0][1]));
        vertices.push(Vec3::new(0.0, 0.0, profile[profile.len() - 1][1]));

        let mut triangles = Vec::with_capacity(triangle_count);
        for station_index in 0..(profile.len() - 1) {
            let start = station_index * segments;
            let end = (station_index + 1) * segments;
            for segment in 0..segments {
                let next = (segment + 1) % segments;
                let a = (start + segment) as u32;
                let b = (start + next) as u32;
                let c = (end + next) as u32;
                let d = (end + segment) as u32;
                if ascending {
                    triangles.push([a, b, c]);
                    triangles.push([a, c, d]);
                } else {
                    triangles.push([a, c, b]);
                    triangles.push([a, d, c]);
                }
            }
        }

        let end_start = ((profile.len() - 1) * segments) as u32;
        for segment in 0..segments {
            let next = (segment + 1) % segments;
            if ascending {
                triangles.push([start_center, next as u32, segment as u32]);
                triangles.push([
                    end_center,
                    end_start + segment as u32,
                    end_start + next as u32,
                ]);
            } else {
                triangles.push([start_center, segment as u32, next as u32]);
                triangles.push([
                    end_center,
                    end_start + next as u32,
                    end_start + segment as u32,
                ]);
            }
        }

        Self::new(vertices, triangles)
    }

    /// Tessellates one bicubic Bézier surface patch into an open triangle mesh.
    ///
    /// Control points are supplied as four rows along V, each containing four
    /// columns along U (row-major order). Coordinates are in meters. Segment
    /// counts are the number of subdivisions on each parametric axis, not the
    /// number of vertices. Boundary corners interpolate the outer control net.
    /// The returned mesh is a single surface, not a closed solid.
    pub fn bezier_patch(
        control_points: &[Vec3],
        u_segments: usize,
        v_segments: usize,
    ) -> Result<Self, GeometryError> {
        if control_points.len() != 16 || control_points.iter().any(|point| !point.is_finite()) {
            return Err(GeometryError::InvalidBezierPatch);
        }
        if !(2..=MAX_BEZIER_PATCH_SEGMENTS).contains(&u_segments)
            || !(2..=MAX_BEZIER_PATCH_SEGMENTS).contains(&v_segments)
        {
            return Err(GeometryError::InvalidBezierPatchResolution);
        }

        let width = u_segments
            .checked_add(1)
            .ok_or(GeometryError::TooManyVertices)?;
        let height = v_segments
            .checked_add(1)
            .ok_or(GeometryError::TooManyVertices)?;
        let vertex_count = width
            .checked_mul(height)
            .ok_or(GeometryError::TooManyVertices)?;
        if vertex_count > MAX_BEZIER_PATCH_VERTICES || vertex_count > u32::MAX as usize {
            return Err(GeometryError::TooManyVertices);
        }
        let triangle_count = u_segments
            .checked_mul(v_segments)
            .and_then(|count| count.checked_mul(2))
            .ok_or(GeometryError::TooManyVertices)?;

        fn cubic_bernstein(t: f64) -> [f64; 4] {
            let inverse = 1.0 - t;
            [
                inverse * inverse * inverse,
                3.0 * t * inverse * inverse,
                3.0 * t * t * inverse,
                t * t * t,
            ]
        }

        let mut vertices = Vec::with_capacity(vertex_count);
        for v_index in 0..=v_segments {
            let v_weights = cubic_bernstein(v_index as f64 / v_segments as f64);
            for u_index in 0..=u_segments {
                let u_weights = cubic_bernstein(u_index as f64 / u_segments as f64);
                let mut point = Vec3::ZERO;
                for row in 0..4 {
                    for column in 0..4 {
                        let weight = v_weights[row] * u_weights[column];
                        point = point + control_points[row * 4 + column] * weight;
                    }
                }
                vertices.push(point);
            }
        }

        let mut triangles = Vec::with_capacity(triangle_count);
        for row in 0..v_segments {
            for column in 0..u_segments {
                let a = (row * width + column) as u32;
                let b = a + 1;
                let d = a + width as u32;
                let c = d + 1;
                triangles.push([a, b, c]);
                triangles.push([a, c, d]);
            }
        }

        Self::new(vertices, triangles)
    }

    /// Sweeps a convex 2D profile along an open 3D polyline.
    ///
    /// Profile X/Y coordinates are measured in meters in a cross-section frame.
    /// The frame is perpendicular to the local path tangent and is parallel-transported
    /// between stations to avoid arbitrary twist. Both ends are capped.
    pub fn swept_polygon_along_path(
        profile: &[[f64; 2]],
        path: &[Vec3],
    ) -> Result<Self, GeometryError> {
        if !(2..=MAX_SWEEP_PATH_POINTS).contains(&path.len()) {
            return Err(GeometryError::InvalidPath);
        }
        let _validated_profile = Self::extruded_polygon_xy(profile, 1.0)?;
        let mut normalized_profile = profile.to_vec();
        let twice_area = polygon_twice_signed_area(&normalized_profile);
        if !twice_area.is_finite() || twice_area.abs() <= 1.0e-10 {
            return Err(GeometryError::InvalidPolygon);
        }
        if twice_area < 0.0 {
            normalized_profile.reverse();
        }

        let profile_count = normalized_profile.len();
        let vertex_count = profile_count
            .checked_mul(path.len())
            .ok_or(GeometryError::TooManyVertices)?;
        if vertex_count > MAX_SWEEP_VERTEX_COUNT || vertex_count > u32::MAX as usize {
            return Err(GeometryError::TooManyVertices);
        }

        let mut segment_directions = Vec::with_capacity(path.len() - 1);
        for pair in path.windows(2) {
            if !pair[0].is_finite() || !pair[1].is_finite() {
                return Err(GeometryError::InvalidPath);
            }
            let delta = pair[1] - pair[0];
            let length_squared = delta.length_squared();
            if !length_squared.is_finite() || length_squared <= 1.0e-20 {
                return Err(GeometryError::InvalidPath);
            }
            segment_directions.push(delta * (1.0 / length_squared.sqrt()));
        }
        if !path[path.len() - 1].is_finite() {
            return Err(GeometryError::InvalidPath);
        }

        let mut tangents = Vec::with_capacity(path.len());
        tangents.push(segment_directions[0]);
        for index in 1..(path.len() - 1) {
            let bisector = segment_directions[index - 1] + segment_directions[index];
            let tangent = normalize_vector(bisector).ok_or(GeometryError::InvalidPath)?;
            tangents.push(tangent);
        }
        tangents.push(
            *segment_directions
                .last()
                .ok_or(GeometryError::InvalidPath)?,
        );

        let (first_normal, first_binormal) =
            initial_sweep_frame(tangents[0]).ok_or(GeometryError::InvalidPath)?;
        let mut frames = Vec::with_capacity(path.len());
        frames.push((first_normal, first_binormal));
        for index in 1..tangents.len() {
            let previous_tangent = tangents[index - 1];
            let tangent = tangents[index];
            let previous_normal = frames[index - 1].0;
            let normal = transport_sweep_normal(previous_normal, previous_tangent, tangent)
                .ok_or(GeometryError::InvalidPath)?;
            let binormal =
                normalize_vector(tangent.cross(normal)).ok_or(GeometryError::InvalidPath)?;
            frames.push((normal, binormal));
        }

        let mut vertices = Vec::with_capacity(vertex_count);
        for (station, (normal, binormal)) in path.iter().zip(frames.iter()) {
            for point in &normalized_profile {
                vertices.push(*station + *normal * point[0] + *binormal * point[1]);
            }
        }

        let side_triangle_count = (path.len() - 1)
            .checked_mul(profile_count)
            .and_then(|value| value.checked_mul(2))
            .ok_or(GeometryError::TooManyVertices)?;
        let cap_triangle_count = (profile_count - 2)
            .checked_mul(2)
            .ok_or(GeometryError::TooManyVertices)?;
        let triangle_count = side_triangle_count
            .checked_add(cap_triangle_count)
            .ok_or(GeometryError::TooManyVertices)?;
        let mut triangles = Vec::with_capacity(triangle_count);

        for index in 1..(profile_count - 1) {
            triangles.push([0, (index + 1) as u32, index as u32]);
        }
        for station_index in 0..(path.len() - 1) {
            let start = station_index * profile_count;
            let end = (station_index + 1) * profile_count;
            for profile_index in 0..profile_count {
                let next_profile_index = (profile_index + 1) % profile_count;
                let a = (start + profile_index) as u32;
                let b = (start + next_profile_index) as u32;
                let c = (end + next_profile_index) as u32;
                let d = (end + profile_index) as u32;
                triangles.push([a, b, c]);
                triangles.push([a, c, d]);
            }
        }
        let end = ((path.len() - 1) * profile_count) as u32;
        for index in 1..(profile_count - 1) {
            triangles.push([end, end + index as u32, end + (index + 1) as u32]);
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

fn polygon_twice_signed_area(points: &[[f64; 2]]) -> f64 {
    let mut twice_area = 0.0;
    for index in 0..points.len() {
        let current = points[index];
        let next = points[(index + 1) % points.len()];
        twice_area += current[0] * next[1] - next[0] * current[1];
    }
    twice_area
}

fn polygon_has_self_intersections(points: &[[f64; 2]]) -> bool {
    let count = points.len();
    for first in 0..count {
        let first_next = (first + 1) % count;
        for second in (first + 1)..count {
            let second_next = (second + 1) % count;
            if second == first_next || second_next == first {
                continue;
            }
            if segments_intersect(
                points[first],
                points[first_next],
                points[second],
                points[second_next],
            ) {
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

fn normalize_vector(vector: Vec3) -> Option<Vec3> {
    let length_squared = vector.length_squared();
    if !length_squared.is_finite() || length_squared <= 1.0e-20 {
        return None;
    }
    Some(vector * (1.0 / length_squared.sqrt()))
}

fn initial_sweep_frame(tangent: Vec3) -> Option<(Vec3, Vec3)> {
    let reference = if tangent.x.abs() <= tangent.y.abs() && tangent.x.abs() <= tangent.z.abs() {
        Vec3::new(1.0, 0.0, 0.0)
    } else if tangent.y.abs() <= tangent.z.abs() {
        Vec3::new(0.0, 1.0, 0.0)
    } else {
        Vec3::new(0.0, 0.0, 1.0)
    };
    let normal = normalize_vector(reference.cross(tangent))?;
    let binormal = normalize_vector(tangent.cross(normal))?;
    Some((normal, binormal))
}

fn transport_sweep_normal(normal: Vec3, from: Vec3, to: Vec3) -> Option<Vec3> {
    let cosine = from.dot(to).clamp(-1.0, 1.0);
    if cosine <= -1.0 + 1.0e-10 {
        return None;
    }
    let cross = from.cross(to);
    let rotated = if cross.length_squared() <= 1.0e-20 {
        normal
    } else {
        normal + cross.cross(normal) + cross.cross(cross.cross(normal)) * (1.0 / (1.0 + cosine))
    };
    normalize_vector(rotated - to * rotated.dot(to))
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
    fn bezier_patch_tessellates_a_curved_surface_with_consistent_winding() {
        let mut control_points = Vec::with_capacity(16);
        for row in 0..4 {
            for column in 0..4 {
                let z = if (1..=2).contains(&row) && (1..=2).contains(&column) {
                    0.25
                } else {
                    0.0
                };
                control_points.push(Vec3::new(column as f64 / 3.0, row as f64 / 3.0, z));
            }
        }

        let mesh = Mesh::bezier_patch(&control_points, 2, 2).expect("curved Bézier patch");
        assert_eq!(mesh.vertices().len(), 9);
        assert_eq!(mesh.triangles().len(), 8);
        mesh.validate().expect("valid patch mesh");
        assert_eq!(mesh.vertices()[0], control_points[0]);
        assert_eq!(mesh.vertices()[8], control_points[15]);
        let center = mesh.vertices()[4];
        assert!((center.x - 0.5).abs() < 1.0e-12);
        assert!((center.y - 0.5).abs() < 1.0e-12);
        assert!((center.z - 0.140625).abs() < 1.0e-12);

        let first = mesh.triangles()[0];
        let normal = (mesh.vertices()[first[1] as usize] - mesh.vertices()[first[0] as usize])
            .cross(mesh.vertices()[first[2] as usize] - mesh.vertices()[first[0] as usize]);
        assert!(normal.z > 0.0);
    }

    #[test]
    fn bezier_patch_rejects_invalid_control_points_and_resolution() {
        let controls = vec![Vec3::ZERO; 16];
        assert_eq!(
            Mesh::bezier_patch(&controls[..15], 8, 8),
            Err(GeometryError::InvalidBezierPatch)
        );
        assert_eq!(
            Mesh::bezier_patch(&controls, 1, 8),
            Err(GeometryError::InvalidBezierPatchResolution)
        );
        assert_eq!(
            Mesh::bezier_patch(&controls, 8, 129),
            Err(GeometryError::InvalidBezierPatchResolution)
        );
        let mut non_finite = controls;
        non_finite[7].x = f64::NAN;
        assert_eq!(
            Mesh::bezier_patch(&non_finite, 8, 8),
            Err(GeometryError::InvalidBezierPatch)
        );
    }

    #[test]
    fn revolved_profile_builds_a_closed_manifold_with_outward_winding() {
        let profile = [[0.5, 0.0], [0.5, 0.8], [0.32, 1.0], [0.32, 1.5]];
        let segments = 16;
        let mesh = Mesh::revolved_profile(&profile, segments).expect("revolved profile");

        assert_eq!(mesh.vertices().len(), profile.len() * segments + 2);
        let side_triangle_count = (profile.len() - 1) * segments * 2;
        assert_eq!(mesh.triangles().len(), side_triangle_count + segments * 2);
        mesh.validate().expect("valid revolution");

        let mut edge_incidence = std::collections::BTreeMap::new();
        for triangle in mesh.triangles() {
            for (a, b) in [
                (triangle[0], triangle[1]),
                (triangle[1], triangle[2]),
                (triangle[2], triangle[0]),
            ] {
                let edge = if a < b { (a, b) } else { (b, a) };
                *edge_incidence.entry(edge).or_insert(0_u32) += 1;
            }
        }
        assert!(edge_incidence.values().all(|count| *count == 2));

        let first = mesh.triangles()[0];
        let first_normal = (mesh.vertices()[first[1] as usize]
            - mesh.vertices()[first[0] as usize])
            .cross(mesh.vertices()[first[2] as usize] - mesh.vertices()[first[0] as usize]);
        assert!(first_normal.dot(Vec3::new(1.0, 0.0, 0.0)) > 0.0);

        let bottom = mesh.triangles()[side_triangle_count];
        let bottom_normal = (mesh.vertices()[bottom[1] as usize]
            - mesh.vertices()[bottom[0] as usize])
            .cross(mesh.vertices()[bottom[2] as usize] - mesh.vertices()[bottom[0] as usize]);
        assert!(bottom_normal.z < 0.0);

        let top = *mesh.triangles().last().expect("top cap");
        let top_normal = (mesh.vertices()[top[1] as usize] - mesh.vertices()[top[0] as usize])
            .cross(mesh.vertices()[top[2] as usize] - mesh.vertices()[top[0] as usize]);
        assert!(top_normal.z > 0.0);

        let bounds = mesh.bounds().expect("bounds");
        assert_eq!(bounds.min.z, 0.0);
        assert_eq!(bounds.max.z, 1.5);
    }

    #[test]
    fn revolved_profile_accepts_descending_heights() {
        let mesh =
            Mesh::revolved_profile(&[[0.4, 1.0], [0.4, 0.0]], 12).expect("descending profile");
        assert_eq!(mesh.vertices().len(), 26);
        assert_eq!(mesh.triangles().len(), 48);
        mesh.validate().expect("valid descending revolution");

        let first = mesh.triangles()[0];
        let first_normal = (mesh.vertices()[first[1] as usize]
            - mesh.vertices()[first[0] as usize])
            .cross(mesh.vertices()[first[2] as usize] - mesh.vertices()[first[0] as usize]);
        assert!(first_normal.dot(Vec3::new(1.0, 0.0, 0.0)) > 0.0);
    }

    #[test]
    fn revolved_profile_rejects_invalid_stations_and_segments() {
        assert_eq!(
            Mesh::revolved_profile(&[[0.0, 0.0], [0.5, 1.0]], 12),
            Err(GeometryError::InvalidRevolutionProfile)
        );
        assert_eq!(
            Mesh::revolved_profile(&[[0.5, 0.0], [0.5, 1.0], [0.4, 0.5]], 12),
            Err(GeometryError::InvalidRevolutionProfile)
        );
        assert_eq!(
            Mesh::revolved_profile(&[[0.5, 0.0], [0.5, 1.0]], 2),
            Err(GeometryError::InvalidRevolutionSegments)
        );
    }

    #[test]
    fn swept_profile_builds_a_capped_closed_mesh_along_a_curved_path() {
        let profile = [[-0.05, -0.03], [0.05, -0.03], [0.05, 0.03], [-0.05, 0.03]];
        let path = [
            Vec3::new(0.0, 0.0, 0.0),
            Vec3::new(0.0, 0.0, 0.5),
            Vec3::new(0.2, 0.0, 1.0),
            Vec3::new(0.5, 0.2, 1.3),
        ];
        let mesh = Mesh::swept_polygon_along_path(&profile, &path).expect("sweep");
        assert_eq!(mesh.vertices().len(), 16);
        assert_eq!(mesh.triangles().len(), 28);
        mesh.validate().expect("valid swept mesh");
        let mut edge_incidence = std::collections::BTreeMap::new();
        for triangle in mesh.triangles() {
            for (a, b) in [
                (triangle[0], triangle[1]),
                (triangle[1], triangle[2]),
                (triangle[2], triangle[0]),
            ] {
                let edge = if a < b { (a, b) } else { (b, a) };
                *edge_incidence.entry(edge).or_insert(0_u32) += 1;
            }
        }
        assert!(edge_incidence.values().all(|count| *count == 2));
        let first = mesh.triangles()[0];
        let first_normal = (mesh.vertices()[first[1] as usize]
            - mesh.vertices()[first[0] as usize])
            .cross(mesh.vertices()[first[2] as usize] - mesh.vertices()[first[0] as usize]);
        assert!(first_normal.dot(path[1] - path[0]) < 0.0);
        let last = *mesh.triangles().last().expect("end cap");
        let last_normal = (mesh.vertices()[last[1] as usize] - mesh.vertices()[last[0] as usize])
            .cross(mesh.vertices()[last[2] as usize] - mesh.vertices()[last[0] as usize]);
        assert!(last_normal.dot(path[3] - path[2]) > 0.0);
        let bounds = mesh.bounds().expect("bounds");
        assert!(bounds.min.x < 0.0);
        assert!(bounds.max.x > 0.0);
        assert!(bounds.max.z > 1.0);
    }

    #[test]
    fn swept_profile_accepts_clockwise_cross_sections() {
        let profile = [[-0.05, -0.03], [-0.05, 0.03], [0.05, 0.03], [0.05, -0.03]];
        let path = [Vec3::ZERO, Vec3::new(0.0, 0.0, 1.0)];
        let mesh = Mesh::swept_polygon_along_path(&profile, &path).expect("clockwise sweep");
        assert_eq!(mesh.vertices().len(), 8);
        assert_eq!(mesh.triangles().len(), 12);
    }

    #[test]
    fn swept_profile_rejects_repeated_or_reversing_path_stations() {
        let profile = [[-0.1, -0.1], [0.1, -0.1], [0.0, 0.1]];
        let repeated = [
            Vec3::ZERO,
            Vec3::new(0.0, 0.0, 1.0),
            Vec3::new(0.0, 0.0, 1.0),
        ];
        assert_eq!(
            Mesh::swept_polygon_along_path(&profile, &repeated),
            Err(GeometryError::InvalidPath)
        );
        let reversing = [
            Vec3::ZERO,
            Vec3::new(0.0, 0.0, 1.0),
            Vec3::new(0.0, 0.0, 0.1),
        ];
        assert_eq!(
            Mesh::swept_polygon_along_path(&profile, &reversing),
            Err(GeometryError::InvalidPath)
        );
    }

    #[test]
    fn sweep_path_station_count_is_bounded() {
        let profile = [[-0.1, -0.1], [0.1, -0.1], [0.0, 0.1]];
        let path = (0..=MAX_SWEEP_PATH_POINTS)
            .map(|index| Vec3::new(0.0, 0.0, index as f64))
            .collect::<Vec<_>>();
        assert_eq!(
            Mesh::swept_polygon_along_path(&profile, &path),
            Err(GeometryError::InvalidPath)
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
