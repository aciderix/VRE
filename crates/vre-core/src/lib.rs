//! Shared identifiers, spatial primitives, and transform contracts.

use std::fmt;
use std::ops::{Add, AddAssign, Sub};

/// Stable identifier shared by project, scene, node, task, and operation domains.
///
/// Zero is reserved as an invalid/sentinel value. IDs are allocated monotonically by
/// [IdAllocator]; persistence and distributed ID generation will be introduced with
/// the project storage layer.
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct EntityId(u64);

impl EntityId {
    /// Creates an identifier, returning None for the reserved zero value.
    #[must_use]
    pub const fn new(value: u64) -> Option<Self> {
        if value == 0 { None } else { Some(Self(value)) }
    }

    /// Returns the raw numeric value.
    #[must_use]
    pub const fn get(self) -> u64 {
        self.0
    }
}

impl fmt::Display for EntityId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}", self.0)
    }
}

/// Error returned when the monotonic identifier space is exhausted.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct IdExhausted;

impl fmt::Display for IdExhausted {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("the entity identifier space is exhausted")
    }
}

impl std::error::Error for IdExhausted {}

/// Simple deterministic allocator. A project loader can later reserve IDs beyond
/// the largest identifier already present in a persisted project.
#[derive(Clone, Debug)]
pub struct IdAllocator {
    next: u64,
}

impl IdAllocator {
    /// Creates an allocator whose first identifier is 1.
    #[must_use]
    pub const fn new() -> Self {
        Self { next: 1 }
    }

    /// Allocates the next identifier.
    pub fn allocate(&mut self) -> Result<EntityId, IdExhausted> {
        let value = self.next;
        self.next = self.next.checked_add(1).ok_or(IdExhausted)?;
        EntityId::new(value).ok_or(IdExhausted)
    }

    /// Reserves all identifiers up to and including value.
    pub fn reserve_through(&mut self, value: EntityId) {
        self.next = self.next.max(value.get().saturating_add(1));
    }
}

impl Default for IdAllocator {
    fn default() -> Self {
        Self::new()
    }
}

/// Three-dimensional vector using meters for positions and unitless values for directions.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Vec3 {
    /// X component.
    pub x: f64,
    /// Y component.
    pub y: f64,
    /// Z component.
    pub z: f64,
}

impl Vec3 {
    /// Creates a vector.
    #[must_use]
    pub const fn new(x: f64, y: f64, z: f64) -> Self {
        Self { x, y, z }
    }

    /// Zero vector.
    pub const ZERO: Self = Self::new(0.0, 0.0, 0.0);
    /// Unit vector.
    pub const ONE: Self = Self::new(1.0, 1.0, 1.0);

    /// Returns true when every component is finite.
    #[must_use]
    pub fn is_finite(self) -> bool {
        self.x.is_finite() && self.y.is_finite() && self.z.is_finite()
    }

    /// Component-wise multiplication.
    #[must_use]
    pub const fn component_mul(self, rhs: Self) -> Self {
        Self::new(self.x * rhs.x, self.y * rhs.y, self.z * rhs.z)
    }

    /// Dot product.
    #[must_use]
    pub const fn dot(self, rhs: Self) -> f64 {
        self.x * rhs.x + self.y * rhs.y + self.z * rhs.z
    }

    /// Cross product.
    #[must_use]
    pub const fn cross(self, rhs: Self) -> Self {
        Self::new(
            self.y * rhs.z - self.z * rhs.y,
            self.z * rhs.x - self.x * rhs.z,
            self.x * rhs.y - self.y * rhs.x,
        )
    }

    /// Squared vector length.
    #[must_use]
    pub const fn length_squared(self) -> f64 {
        self.dot(self)
    }
}

impl Add for Vec3 {
    type Output = Self;
    fn add(self, rhs: Self) -> Self::Output {
        Self::new(self.x + rhs.x, self.y + rhs.y, self.z + rhs.z)
    }
}

impl AddAssign for Vec3 {
    fn add_assign(&mut self, rhs: Self) {
        *self = *self + rhs;
    }
}

impl Sub for Vec3 {
    type Output = Self;
    fn sub(self, rhs: Self) -> Self::Output {
        Self::new(self.x - rhs.x, self.y - rhs.y, self.z - rhs.z)
    }
}

impl std::ops::Mul<f64> for Vec3 {
    type Output = Self;
    fn mul(self, rhs: f64) -> Self::Output {
        Self::new(self.x * rhs, self.y * rhs, self.z * rhs)
    }
}

/// Unit quaternion stored in XYZW order.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Quat {
    /// X component.
    pub x: f64,
    /// Y component.
    pub y: f64,
    /// Z component.
    pub z: f64,
    /// Scalar component.
    pub w: f64,
}

impl Quat {
    /// Identity rotation.
    pub const IDENTITY: Self = Self {
        x: 0.0,
        y: 0.0,
        z: 0.0,
        w: 1.0,
    };

    /// Creates a quaternion without normalizing it.
    #[must_use]
    pub const fn new(x: f64, y: f64, z: f64, w: f64) -> Self {
        Self { x, y, z, w }
    }

    /// Creates a normalized axis-angle rotation.
    pub fn from_axis_angle(axis: Vec3, radians: f64) -> Option<Self> {
        if !axis.is_finite() || !radians.is_finite() {
            return None;
        }
        let length = axis.length_squared().sqrt();
        if length <= f64::EPSILON {
            return None;
        }
        let half = radians * 0.5;
        let scale = half.sin() / length;
        Some(Self::new(
            axis.x * scale,
            axis.y * scale,
            axis.z * scale,
            half.cos(),
        ))
    }

    /// Returns true when this quaternion is finite and approximately unit length.
    #[must_use]
    pub fn is_normalized(self) -> bool {
        let norm = self.x * self.x + self.y * self.y + self.z * self.z + self.w * self.w;
        norm.is_finite() && (norm - 1.0).abs() <= 1.0e-6
    }

    /// Multiplies two rotations and normalizes the result.
    #[must_use]
    pub fn multiply(self, rhs: Self) -> Self {
        let result = Self::new(
            self.w * rhs.x + self.x * rhs.w + self.y * rhs.z - self.z * rhs.y,
            self.w * rhs.y - self.x * rhs.z + self.y * rhs.w + self.z * rhs.x,
            self.w * rhs.z + self.x * rhs.y - self.y * rhs.x + self.z * rhs.w,
            self.w * rhs.w - self.x * rhs.x - self.y * rhs.y - self.z * rhs.z,
        );
        let norm =
            (result.x * result.x + result.y * result.y + result.z * result.z + result.w * result.w)
                .sqrt();
        if norm <= f64::EPSILON || !norm.is_finite() {
            Self::IDENTITY
        } else {
            Self::new(
                result.x / norm,
                result.y / norm,
                result.z / norm,
                result.w / norm,
            )
        }
    }

    /// Rotates a vector without changing its length.
    #[must_use]
    pub fn rotate(self, vector: Vec3) -> Vec3 {
        let axis = Vec3::new(self.x, self.y, self.z);
        let twice_cross = axis.cross(vector) * 2.0;
        vector + twice_cross * self.w + axis.cross(twice_cross)
    }
}

impl Default for Quat {
    fn default() -> Self {
        Self::IDENTITY
    }
}

/// Local transform. Linear units are meters and scale must be positive on all axes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Transform {
    /// Translation in meters.
    pub translation: Vec3,
    /// Rotation as a unit quaternion.
    pub rotation: Quat,
    /// Positive, unitless scale.
    pub scale: Vec3,
}

impl Transform {
    /// Identity transform.
    pub const IDENTITY: Self = Self {
        translation: Vec3::ZERO,
        rotation: Quat::IDENTITY,
        scale: Vec3::ONE,
    };

    /// Checks finiteness, positive scale, and quaternion normalization.
    pub fn validate(self) -> Result<(), TransformError> {
        if !self.translation.is_finite() || !self.scale.is_finite() {
            return Err(TransformError::NonFinite);
        }
        if self.scale.x <= 0.0 || self.scale.y <= 0.0 || self.scale.z <= 0.0 {
            return Err(TransformError::NonPositiveScale);
        }
        if !self.rotation.is_normalized() {
            return Err(TransformError::InvalidRotation);
        }
        Ok(())
    }

    /// Converts this TRS transform to an affine matrix.
    ///
    /// Matrix storage is row-major and points are treated as column vectors. The
    /// resulting matrix applies scale, then rotation, then translation.
    pub fn to_matrix(self) -> Result<Mat4, TransformError> {
        self.validate()?;
        let x = self.rotation.x;
        let y = self.rotation.y;
        let z = self.rotation.z;
        let w = self.rotation.w;

        let xx = x * x;
        let yy = y * y;
        let zz = z * z;
        let xy = x * y;
        let xz = x * z;
        let yz = y * z;
        let wx = w * x;
        let wy = w * y;
        let wz = w * z;

        let sx = self.scale.x;
        let sy = self.scale.y;
        let sz = self.scale.z;

        let matrix = Mat4::from_rows([
            [
                (1.0 - 2.0 * (yy + zz)) * sx,
                (2.0 * (xy - wz)) * sy,
                (2.0 * (xz + wy)) * sz,
                self.translation.x,
            ],
            [
                (2.0 * (xy + wz)) * sx,
                (1.0 - 2.0 * (xx + zz)) * sy,
                (2.0 * (yz - wx)) * sz,
                self.translation.y,
            ],
            [
                (2.0 * (xz - wy)) * sx,
                (2.0 * (yz + wx)) * sy,
                (1.0 - 2.0 * (xx + yy)) * sz,
                self.translation.z,
            ],
            [0.0, 0.0, 0.0, 1.0],
        ]);

        if matrix.is_valid() {
            Ok(matrix)
        } else {
            Err(TransformError::NonFinite)
        }
    }

    /// Applies this local transform to a point.
    #[must_use]
    pub fn transform_point(self, point: Vec3) -> Vec3 {
        self.translation + self.rotation.rotate(point.component_mul(self.scale))
    }
}

impl Default for Transform {
    fn default() -> Self {
        Self::IDENTITY
    }
}

/// A row-major 4x4 affine matrix.
///
/// VRE uses column-vector multiplication. Translation occupies the fourth column.
/// Keeping world transforms as matrices is important: composing non-uniform scale
/// with child rotations can introduce shear that cannot be represented by a TRS tuple.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mat4 {
    rows: [[f64; 4]; 4],
}

impl Mat4 {
    /// Identity matrix.
    pub const IDENTITY: Self = Self::from_rows([
        [1.0, 0.0, 0.0, 0.0],
        [0.0, 1.0, 0.0, 0.0],
        [0.0, 0.0, 1.0, 0.0],
        [0.0, 0.0, 0.0, 1.0],
    ]);

    /// Creates a matrix from row-major values.
    #[must_use]
    pub const fn from_rows(rows: [[f64; 4]; 4]) -> Self {
        Self { rows }
    }

    /// Returns the row-major matrix values.
    #[must_use]
    pub const fn rows(self) -> [[f64; 4]; 4] {
        self.rows
    }

    /// Returns true for finite affine matrices with the expected homogeneous row.
    #[must_use]
    pub fn is_valid(self) -> bool {
        self.rows.iter().flatten().all(|value| value.is_finite())
            && self.rows[3] == [0.0, 0.0, 0.0, 1.0]
    }

    /// Multiplies two matrices (self multiplied by rhs).
    #[must_use]
    pub fn multiply(self, rhs: Self) -> Self {
        let mut rows = [[0.0; 4]; 4];
        for (row_index, row) in rows.iter_mut().enumerate() {
            for (column_index, value) in row.iter_mut().enumerate() {
                *value = (0..4)
                    .map(|inner| self.rows[row_index][inner] * rhs.rows[inner][column_index])
                    .sum();
            }
        }
        Self::from_rows(rows)
    }

    /// Applies this affine matrix to a point.
    #[must_use]
    pub fn transform_point(self, point: Vec3) -> Vec3 {
        Vec3::new(
            self.rows[0][0] * point.x
                + self.rows[0][1] * point.y
                + self.rows[0][2] * point.z
                + self.rows[0][3],
            self.rows[1][0] * point.x
                + self.rows[1][1] * point.y
                + self.rows[1][2] * point.z
                + self.rows[1][3],
            self.rows[2][0] * point.x
                + self.rows[2][1] * point.y
                + self.rows[2][2] * point.z
                + self.rows[2][3],
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_start_at_one_and_are_monotonic() {
        let mut ids = IdAllocator::new();
        assert_eq!(ids.allocate().expect("first id").get(), 1);
        assert_eq!(ids.allocate().expect("second id").get(), 2);
    }

    #[test]
    fn zero_is_not_a_valid_entity_id() {
        assert!(EntityId::new(0).is_none());
        assert_eq!(EntityId::new(7).map(EntityId::get), Some(7));
    }

    #[test]
    fn reserve_through_skips_existing_ids() {
        let mut ids = IdAllocator::new();
        ids.reserve_through(EntityId::new(40).expect("nonzero id"));
        assert_eq!(ids.allocate().expect("reserved id").get(), 41);
    }

    #[test]
    fn transform_applies_scale_then_translation() {
        let transform = Transform {
            translation: Vec3::new(2.0, 0.0, 0.0),
            rotation: Quat::IDENTITY,
            scale: Vec3::new(2.0, 1.0, 1.0),
        };
        assert_eq!(
            transform.transform_point(Vec3::new(1.0, 0.0, 0.0)),
            Vec3::new(4.0, 0.0, 0.0)
        );
        assert_eq!(
            transform.to_matrix().expect("valid transform").transform_point(Vec3::new(1.0, 0.0, 0.0)),
            Vec3::new(4.0, 0.0, 0.0)
        );
    }

    #[test]
    fn transform_rejects_zero_scale() {
        let transform = Transform {
            scale: Vec3::new(1.0, 0.0, 1.0),
            ..Transform::IDENTITY
        };
        assert_eq!(transform.validate(), Err(TransformError::NonPositiveScale));
    }

    #[test]
    fn quaternion_rotates_vector() {
        let rotation = Quat::from_axis_angle(
            Vec3::new(0.0, 0.0, 1.0),
            std::f64::consts::FRAC_PI_2,
        )
        .expect("valid axis-angle");
        let rotated = rotation.rotate(Vec3::new(1.0, 0.0, 0.0));
        assert!(rotated.x.abs() < 1.0e-10);
        assert!((rotated.y - 1.0).abs() < 1.0e-10);
    }

    #[test]
    fn affine_matrix_composition_preserves_hierarchical_shear() {
        let parent = Transform {
            scale: Vec3::new(2.0, 1.0, 1.0),
            ..Transform::IDENTITY
        };
        let child = Transform {
            rotation: Quat::from_axis_angle(
                Vec3::new(0.0, 0.0, 1.0),
                std::f64::consts::FRAC_PI_2,
            )
            .expect("valid rotation"),
            ..Transform::IDENTITY
        };
        let world = parent
            .to_matrix()
            .expect("parent matrix")
            .multiply(child.to_matrix().expect("child matrix"));

        let result = world.transform_point(Vec3::new(1.0, 0.0, 0.0));
        assert!(result.x.abs() < 1.0e-10);
        assert!((result.y - 1.0).abs() < 1.0e-10);
    }
}

/// Transform validation failure.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TransformError {
    /// A translation or scale component is NaN or infinite.
    NonFinite,
    /// Scale contains zero or a negative component.
    NonPositiveScale,
    /// Rotation is not a finite unit quaternion.
    InvalidRotation,
}

impl fmt::Display for TransformError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NonFinite => formatter.write_str("transform contains a non-finite value"),
            Self::NonPositiveScale => formatter.write_str("transform scale must be positive"),
            Self::InvalidRotation => {
                formatter.write_str("rotation must be a normalized quaternion")
            }
        }
    }
}

impl std::error::Error for TransformError {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_start_at_one_and_are_monotonic() {
        let mut ids = IdAllocator::new();
        assert_eq!(ids.allocate().expect("first id").get(), 1);
        assert_eq!(ids.allocate().expect("second id").get(), 2);
    }

    #[test]
    fn zero_is_not_a_valid_entity_id() {
        assert!(EntityId::new(0).is_none());
        assert_eq!(EntityId::new(7).map(EntityId::get), Some(7));
    }

    #[test]
    fn reserve_through_skips_existing_ids() {
        let mut ids = IdAllocator::new();
        ids.reserve_through(EntityId::new(40).expect("nonzero id"));
        assert_eq!(ids.allocate().expect("reserved id").get(), 41);
    }

    #[test]
    fn transform_applies_scale_then_translation() {
        let transform = Transform {
            translation: Vec3::new(2.0, 0.0, 0.0),
            rotation: Quat::IDENTITY,
            scale: Vec3::new(2.0, 1.0, 1.0),
        };
        assert_eq!(
            transform.transform_point(Vec3::new(1.0, 0.0, 0.0)),
            Vec3::new(4.0, 0.0, 0.0)
        );
    }

    #[test]
    fn transform_rejects_zero_scale() {
        let transform = Transform {
            scale: Vec3::new(1.0, 0.0, 1.0),
            ..Transform::IDENTITY
        };
        assert_eq!(transform.validate(), Err(TransformError::NonPositiveScale));
    }

    #[test]
    fn quaternion_rotates_vector() {
        let rotation = Quat::from_axis_angle(Vec3::new(0.0, 0.0, 1.0), std::f64::consts::FRAC_PI_2)
            .expect("valid axis-angle");
        let rotated = rotation.rotate(Vec3::new(1.0, 0.0, 0.0));
        assert!(rotated.x.abs() < 1.0e-10);
        assert!((rotated.y - 1.0).abs() < 1.0e-10);
    }
}
