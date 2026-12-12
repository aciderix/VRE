//! Ordered sculpt strokes. The project keeps the analytic field, so rebuilding
//! at a different resolution never resamples a previously tessellated mesh.
use crate::Result;

use super::{MAX_COORDINATE, Mesh, reserve};
use glam::{EulerRot, Mat3, Vec3};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Ellipsoid {
    pub center: [f32; 3],
    pub radii: [f32; 3],
    /// Local XYZ Euler angles in degrees.
    #[serde(default)]
    pub rotation: [f32; 3],
    /// Width of the smooth transition to previous strokes in metres.
    #[serde(default)]
    pub blend: f32,
    #[serde(default)]
    pub subtract: bool,
}

struct Brush {
    center: Vec3,
    radii: Vec3,
    inv_rotation: Mat3,
    blend: f32,
    subtract: bool,
}

impl Brush {
    fn new(stroke: &Ellipsoid) -> Result<Self> {
        let center = Vec3::from_array(stroke.center);
        let radii = Vec3::from_array(stroke.radii);
        if !center.is_finite()
            || center.abs().max_element() > MAX_COORDINATE
            || !radii.is_finite()
            || radii.min_element() <= 0.
            || radii.max_element() > MAX_COORDINATE
            || !(0.0..=MAX_COORDINATE).contains(&stroke.blend)
            || !stroke.rotation.iter().all(|v| v.is_finite())
        {
            return Err("invalid ellipsoid stroke coordinates, positive radii, rotation or non-negative blend".into());
        }
        let [x, y, z] = stroke.rotation.map(f32::to_radians);
        Ok(Self {
            center,
            radii,
            blend: stroke.blend,
            subtract: stroke.subtract,
            inv_rotation: Mat3::from_euler(EulerRot::XYZ, x, y, z).transpose(),
        })
    }

    fn apply(&self, p: Vec3, field: f32) -> f32 {
        // Conservative distance estimate, exact on the ellipsoid. The box
        // bound also guarantees that the exterior padding is sufficient.
        let local = self.inv_rotation * (p - self.center);
        let d = ((local / self.radii).length() - 1.0) * self.radii.min_element();
        let d = d.max((local.abs() - self.radii).max_element());
        let a = if self.subtract { -field } else { field };
        let mut m = a.min(d);
        if self.blend > 0. {
            let t = (self.blend - (a - d).abs()).max(0.0);
            m -= 0.25 * t * t / self.blend;
        }
        if self.subtract { -m } else { m }
    }
}

struct Sample {
    p: Vec3,
    value: f32,
}

struct Contour {
    samples: Vec<Sample>,
    edges: HashMap<(usize, usize), u32>,
    mesh: Mesh,
}

impl Contour {
    /// An edge has exactly one inside and one outside sample. Use that
    /// ordering as a stable shared key between adjacent tetrahedra.
    fn crossing(&mut self, inside: usize, outside: usize) -> u32 {
        *self.edges.entry((inside, outside)).or_insert_with(|| {
            let a = &self.samples[inside];
            let b = &self.samples[outside];
            // Avoid coincident vertices at exact zero-valued grid corners.
            let fraction = (a.value / (a.value - b.value)).clamp(0.001, 0.999);
            let id = self.mesh.positions.len() as u32;
            self.mesh.positions.push(a.p.lerp(b.p, fraction).to_array());
            id
        })
    }

    fn triangle(&mut self, indices: [u32; 3], outward: Vec3) {
        let [a, b, c] = indices.map(|i| Vec3::from_array(self.mesh.positions[i as usize]));
        let mut face = indices;
        if (b - a).cross(c - a).dot(outward) < 0.0 {
            face.swap(1, 2);
        }
        self.mesh.indices.push(face);
    }

    fn tetrahedron(&mut self, corners: [usize; 4]) {
        let mut inside = [0; 4];
        let mut outside = [0; 4];
        let mut n = 0;
        for (i, s) in corners.into_iter().enumerate() {
            if self.samples[s].value < 0. {
                inside[n] = s;
                n += 1;
            } else {
                outside[i - n] = s;
            }
        }
        if n == 0 || n == 4 {
            return;
        }
        let [a, b, c, _] = inside;
        let [u, v, w, _] = outside;
        let outward = self.samples[u].p - self.samples[a].p;
        let first = self.crossing(a, u);
        if n == 2 {
            let p = self.crossing(a, v);
            let q = self.crossing(b, v);
            let r = self.crossing(b, u);
            self.triangle([first, p, q], outward);
            self.triangle([first, q, r], outward);
        } else {
            let (p, q) = if n == 1 {
                (self.crossing(a, v), self.crossing(a, w))
            } else {
                (self.crossing(b, u), self.crossing(c, u))
            };
            self.triangle([first, p, q], outward);
        }
    }
}

pub(super) fn mesh(resolution: u16, strokes: &[Ellipsoid], limit: usize) -> Result<Mesh> {
    if !(8..=64).contains(&resolution) || !(1..=32).contains(&strokes.len()) || strokes[0].subtract
    {
        return Err(
            "volume needs resolution 8..=64 and 1..=32 strokes, starting with an additive stroke"
                .into(),
        );
    }
    let brushes = strokes
        .iter()
        .map(Brush::new)
        .collect::<Result<Vec<_>, _>>()?;
    let mut lo = Vec3::splat(f32::INFINITY);
    let mut hi = -lo;
    // At distance >= max blend from every additive brush, a smooth union
    // stays positive even after subsequent strokes. Subtractions only remove.
    let margin = brushes.iter().map(|b| b.blend).fold(0., f32::max);
    for brush in brushes.iter().filter(|b| !b.subtract) {
        let frame = brush.inv_rotation.transpose();
        let half = (brush.radii + margin).to_array();
        let extent = frame.x_axis.abs() * half[0]
            + frame.y_axis.abs() * half[1]
            + frame.z_axis.abs() * half[2];
        lo = lo.min(brush.center - extent);
        hi = hi.max(brush.center + extent);
    }
    let step = (hi - lo).max_element() / f32::from(resolution);
    if !step.is_finite() || step <= 0. {
        return Err("volume too small for floating-point grid".into());
    }
    let [nx, ny, nz] = ((hi - lo) / step).ceil().to_array().map(|n| n as usize + 3);
    let mut samples = Vec::with_capacity(nx * ny * nz);
    for z in 0..nz {
        for y in 0..ny {
            for x in 0..nx {
                let p = lo + step * (Vec3::new(x as f32, y as f32, z as f32) - Vec3::ONE);
                let value = brushes.iter().fold(f32::INFINITY, |d, b| b.apply(p, d));
                samples.push(Sample { p, value });
            }
        }
    }
    let mut contour = Contour {
        samples,
        edges: HashMap::new(),
        mesh: reserve(0, 0, limit)?,
    };
    let plane = nx * ny;
    for z in 0..nz - 1 {
        for y in 0..ny - 1 {
            for x in 0..nx - 1 {
                let base = x + y * nx + z * plane;
                let opposite = base + 1 + nx + plane;
                let ring = [
                    base + 1,
                    base + 1 + nx,
                    base + nx,
                    base + nx + plane,
                    base + plane,
                    base + 1 + plane,
                ];
                let sign = contour.samples[base].value < 0.;
                if (contour.samples[opposite].value < 0.) == sign
                    && ring
                        .iter()
                        .all(|&s| (contour.samples[s].value < 0.) == sign)
                {
                    continue;
                }
                // A fixed body diagonal gives the same face decomposition
                // on opposite sides of every shared cell boundary.
                for i in 0..6 {
                    contour.tetrahedron([base, ring[i], ring[(i + 1) % 6], opposite]);
                }
                if contour.mesh.indices.len() > limit {
                    return Err(
                        "volume exceeds triangle budget, reduce resolution or repetitions".into(),
                    );
                }
            }
        }
    }
    if contour.mesh.indices.is_empty() {
        return Err("empty volume, increase resolution or check subtractive strokes".into());
    }
    Ok(contour.mesh)
}
