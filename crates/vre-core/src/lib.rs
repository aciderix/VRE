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

    /// Applies this transform to a point.
    #[must_use]
    pub fn transform_point(self, point: Vec3) -> Vec3 {
        self.translation + self.rotation.rotate(point.component_mul(self.scale))
    }

    /// Composes this parent transform with a child-local transform.
    #[must_use]
    pub fn compose(self, child: Self) -> Self {
        Self {
            translation: self.transform_point(child.translation),
            rotation: self.rotation.multiply(child.rotation),
            scale: self.scale.component_mul(child.scale),
        }
    }
}

impl Default for Transform {
    fn default() -> Self {
        Self::IDENTITY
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
