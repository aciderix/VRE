//! Versioned boundary for external segmentation and optical-axis depth estimates.
//! Only observed rays in the anchor view can create vertices. Other cameras refine
//! those rays, and unsupported or occluded surfaces remain open.
use glam::{DQuat, DVec3};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::collections::{BTreeMap, HashSet};
use vre_core::{Document, Result, err};

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Capture {
    pub version: u32,
    pub id: String,
    /// Depth and segmentation provider, version and preprocessing description.
    pub adapter: String,
    pub scale: Scale,
    /// Maximum permitted difference between adjacent depths, in input units.
    pub max_depth_step: f64,
    /// Maximum correction along the anchor optical axis, in input units.
    pub tolerance: f64,
    /// Mask label 1 refers to the first region. Background is 0.
    pub regions: Vec<Region>,
    /// The first view defines the output sampling grid.
    pub views: Vec<View>,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Scale {
    Metric {
        reference: String,
    },
    /// A display scale chosen by the author. No metric measurements inferred.
    Relative {
        display_meters_per_unit: f64,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Region {
    pub id: String,
    pub name: String,
    pub color: [f32; 3],
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct View {
    /// Stable source image ID.
    pub id: String,
    pub calibrated: bool,
    /// Pinhole [fx, fy, cx, cy] in pixels. Pixel centers start at (0, 0).
    pub intrinsics: [f64; 4],
    /// Camera center in input units.
    pub origin: [f64; 3],
    /// Unit camera-to-world quaternion [x, y, z, w]. Local view direction is -Z.
    pub orientation: [f64; 4],
    pub mask: Vec<Vec<u8>>,
    /// Positive axial depth, row-major from the top left. Null marks no reading.
    pub depth: Vec<Vec<Option<f64>>>,
}

fn positive(value: f64) -> bool {
    value.is_finite() && value > 0.0
}

impl View {
    fn validate(&self, regions: usize) -> Result<()> {
        let w = self.depth.first().map_or(0, Vec::len);
        let h = self.depth.len();
        if w < 2
            || h < 2
            || w.saturating_mul(h) > 16_384
            || h != self.mask.len()
            || self.depth.iter().any(|row| row.len() != w)
            || self.mask.iter().any(|row| row.len() != w)
        {
            return Err(err!(
                "{}: expected matching rectangular depth and mask, 2x2 minimum and 16384 pixels maximum",
                self.id
            ));
        }
        if self.mask.iter().flatten().any(|&i| i as usize > regions)
            || !self.depth.iter().flatten().flatten().copied().all(positive)
        {
            return Err(err!(
                "{}: invalid mask label or non-positive depth",
                self.id
            ));
        }
        let [fx, fy, cx, cy] = self.intrinsics;
        let orientation = DQuat::from_array(self.orientation);
        if !positive(fx)
            || !positive(fy)
            || !cx.is_finite()
            || !cy.is_finite()
            || !DVec3::from_array(self.origin).is_finite()
            || !orientation.is_finite()
            || !orientation.is_normalized()
        {
            return Err(err!("{}: invalid pinhole camera or orientation", self.id));
        }
        Ok(())
    }

    fn ray(&self, x: usize, y: usize) -> DVec3 {
        let [fx, fy, cx, cy] = self.intrinsics;
        DQuat::from_array(self.orientation)
            * DVec3::new((x as f64 - cx) / fx, (cy - y as f64) / fy, -1.0)
    }

    // Reproject the anchor point and intersect its ray with the supporting
    // pixel's fronto-parallel depth plane. Avoid unstable grazing intersections.
    fn estimate(&self, sample: &Sample, label: u8, tolerance: f64) -> Option<f64> {
        let inverse = DQuat::from_array(self.orientation).conjugate();
        let direction = inverse * sample.ray;
        let p = inverse * (sample.position() - DVec3::from_array(self.origin));
        if p.z >= 0.0 || direction.z >= -0.1 {
            return None;
        }
        let [fx, fy, cx, cy] = self.intrinsics;
        let x = (cx - fx * p.x / p.z).round();
        let y = (cy + fy * p.y / p.z).round();
        if !x.is_finite() || !y.is_finite() || x < 0.0 || y < 0.0 {
            return None;
        }
        let (x, y) = (x as usize, y as usize);
        if *self.mask.get(y)?.get(x)? != label {
            return None;
        }
        let correction = (-self.depth[y][x]? - p.z) / direction.z;
        let depth = sample.depth + correction;
        (positive(depth) && correction.abs() <= tolerance).then_some(depth)
    }
}

struct Sample {
    origin: DVec3,
    ray: DVec3,
    depth: f64,
    support: u8,
}

impl Sample {
    fn position(&self) -> DVec3 {
        self.origin + self.depth * self.ray
    }
}

#[derive(Default)]
struct Patch {
    positions: Vec<[f32; 3]>,
    triangles: Vec<[u32; 3]>,
    pixels: Vec<usize>,
    support: Vec<u8>,
    labeled: usize,
}

impl Capture {
    fn validate(&self) -> Result<f64> {
        if self.version != 1
            || self.adapter.trim().is_empty()
            || !(1..=8).contains(&self.views.len())
            || !(1..=64).contains(&self.regions.len())
            || !positive(self.max_depth_step)
            || !positive(self.tolerance)
        {
            return Err("expected capture v1, named adapter, 1..8 views, 1..64 regions and positive thresholds".into());
        }
        let mut ids = HashSet::new();
        for region in &self.regions {
            if !ids.insert(&region.id) || region.id.is_empty() || region.id.len() > 32 {
                return Err("region IDs must be unique and 1..32 bytes long".into());
            }
        }
        ids.clear();
        for view in &self.views {
            if !ids.insert(&view.id) || view.id.trim().is_empty() {
                return Err("source image IDs must be unique and nonempty".into());
            }
            view.validate(self.regions.len())?;
        }
        match &self.scale {
            Scale::Metric { reference } if !reference.trim().is_empty() => Ok(1.0),
            Scale::Metric { .. } => Err("metric depth requires a scale reference".into()),
            Scale::Relative {
                display_meters_per_unit,
            } => {
                if self.views.len() != 1 || !positive(*display_meters_per_unit) {
                    return Err("relative depth requires one view and an explicit positive display scale; calibrate before fusion".into());
                }
                Ok(*display_meters_per_unit)
            }
        }
    }

    fn sample(&self, x: usize, y: usize) -> Option<Sample> {
        let anchor = &self.views[0];
        let mut sample = Sample {
            origin: DVec3::from_array(anchor.origin),
            ray: anchor.ray(x, y),
            depth: anchor.depth[y][x]?,
            support: 1,
        };
        let mut sum = sample.depth;
        for (i, view) in self.views.iter().enumerate().skip(1) {
            if let Some(depth) = view.estimate(&sample, anchor.mask[y][x], self.tolerance) {
                sum += depth;
                sample.support |= 1 << i;
            }
        }
        sample.depth = sum / f64::from(sample.support.count_ones());
        Some(sample)
    }

    fn patches(&self, scale: f64) -> Result<Vec<Patch>> {
        let anchor = &self.views[0];
        let (w, h) = (anchor.mask[0].len(), anchor.mask.len());
        let masks: Vec<_> = anchor.mask.iter().flatten().copied().collect();
        let mut patches: Vec<_> = self.regions.iter().map(|_| Patch::default()).collect();
        let mut samples = Vec::with_capacity(w * h);
        for (pixel, &label) in masks.iter().enumerate() {
            if label == 0 {
                samples.push(None);
            } else {
                patches[label as usize - 1].labeled += 1;
                samples.push(self.sample(pixel % w, pixel / w));
            }
        }

        // Try both diagonals. A missing pixel can leave one valid triangle.
        let connected = |[a, b, c]: &[usize; 3]| {
            let (a, b, c) = (*a, *b, *c);
            if masks[a] != masks[b] || masks[a] != masks[c] {
                return false;
            }
            match (&samples[a], &samples[b], &samples[c]) {
                (Some(a), Some(b), Some(c)) => {
                    let max = a.depth.max(b.depth).max(c.depth);
                    let min = a.depth.min(b.depth).min(c.depth);
                    max - min <= self.max_depth_step
                }
                _ => false,
            }
        };
        let mut indices = vec![None; w * h];
        let mut used_views = 0u8;
        for y in 0..h - 1 {
            for x in 0..w - 1 {
                let a = y * w + x;
                let (b, c, d) = (a + 1, a + w, a + w + 1);
                let options = [[[a, c, b], [b, c, d]], [[a, d, b], [a, c, d]]];
                let best = options
                    .into_iter()
                    .max_by_key(|pair| pair.iter().copied().filter(connected).count())
                    .unwrap();
                for tri in best.into_iter().filter(connected) {
                    let patch = &mut patches[masks[tri[0]] as usize - 1];
                    let face = tri.map(|i| {
                        *indices[i].get_or_insert_with(|| {
                            let sample = samples[i].as_ref().unwrap();
                            let index = patch.positions.len() as u32;
                            patch
                                .positions
                                .push((sample.position() * scale).as_vec3().to_array());
                            patch.pixels.push(i);
                            patch.support.push(sample.support);
                            used_views |= sample.support;
                            index
                        })
                    });
                    patch.triangles.push(face);
                }
            }
        }
        for (i, view) in self.views.iter().enumerate().skip(1) {
            if used_views & (1 << i) == 0 {
                return Err(vre_core::Error::precondition(format!(
                    "{}: insufficient overlap; check camera poses, scale, masks and depth tolerance",
                    view.id
                ))
                .with_target(view.id.clone()));
            }
        }
        Ok(patches)
    }
}

/// Convert camera observations to an editable document. This pure operation
/// retains the input evidence and never writes to the original source images.
pub fn reconstruct(input: &Capture) -> Result<Document> {
    let scale = input.validate()?;
    let patches = input.patches(scale)?;
    let mut materials = BTreeMap::new();
    let mut parameters = BTreeMap::new();
    let mut parts = Vec::new();
    let mut evidence = BTreeMap::new();
    for (region, patch) in input.regions.iter().zip(patches) {
        let id = &region.id;
        if patch.triangles.is_empty() {
            return Err(vre_core::Error::precondition(format!(
                "{id}: no connected surface in anchor view; check mask coverage, missing depths or discontinuities"
            ))
            .with_target(id.to_string()));
        }
        let offset = format!("offset_{id}");
        // An authoring control over observed geometry: moving the surface
        // makes it designed rather than observed at that offset.
        parameters.insert(
            offset.clone(),
            json!({"value":0.0,"unit":"m","description":format!(
                "World-Z adjustment of the reconstructed {} surface, in metres. Non-zero values move it away from the observed depth.",
                region.name
            )}),
        );
        materials.insert(
            id,
            json!({"color":region.color, "metallic":0.0,"roughness":0.65}),
        );
        parts.push(json!({
            "id": id, "name": region.name, "position":[0,0,format!("${offset}")],
            "material":id,
            "shape":{"kind":"surface","positions":patch.positions,"indices":patch.triangles},
        }));
        let single = patch.support.iter().filter(|&&bits| bits == 1).count();
        let missing = patch.labeled - patch.positions.len();
        evidence.insert(id, json!({
            "geometry": "inferred", "hidden_surfaces": "unknown",
            "anchor_pixels": patch.pixels, "support_masks": patch.support,
            "anchor_only_vertices": single,
            "unmeshed_mask_pixels": missing,
            "next_view": if matches!(input.scale, Scale::Relative { .. }) {
                "Include a known length and calibrate the camera to establish metric scale."
            } else if input.views.iter().any(|v| !v.calibrated) {
                "Verify the camera estimates against a calibration target."
            } else if missing > 0 {
                "Take a closer overlapping view of the holes or depth boundaries."
            } else if single > 0 {
                "Capture an overlapping side view with calibrated scale to verify single-view regions."
            } else { "Capture the back and an overlapping side view to inspect unseen surfaces." }
        }));
    }
    let metric = matches!(input.scale, Scale::Metric { .. });
    let brief = if metric {
        "Open visible-surface hypothesis. Verify hidden sides before completing geometry."
    } else {
        "Relative depth at arbitrary display scale. Real dimensions and hidden sides are unknown."
    };
    let value = json!({
        "version":1,"id":input.id,"name":"Depth reconstruction","brief":brief,
        "parts":parts,"parameters":parameters,"materials":materials,
        "provenance":{"capture":input,"metric":metric,"regions":evidence}
    });
    let document: Document = serde_json::from_value(value).map_err(|e| e.to_string())?;
    document.compile()?;
    Ok(document)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn capture() -> Capture {
        serde_json::from_str(include_str!("../examples/reconstruction.json")).unwrap()
    }

    #[test]
    fn aligns_distinct_cameras_and_retains_editable_evidence() {
        let input = capture();
        let original = reconstruct(&input).unwrap();
        let document: Document =
            serde_json::from_slice(&serde_json::to_vec(&original).unwrap()).unwrap();
        let provenance = document.provenance.as_ref().unwrap();
        assert_eq!(provenance["metric"], true);
        assert_eq!(provenance["capture"]["views"][1]["id"], "right");
        let evidence = &provenance["regions"]["inlay"];
        let pixel = evidence["anchor_pixels"]
            .as_array()
            .unwrap()
            .iter()
            .position(|i| *i == 6 * 13 + 6)
            .unwrap();
        assert_eq!(evidence["support_masks"][pixel], 3);
        let before = document.compile().unwrap();
        let point = before.parts[1].mesh.as_ref().unwrap().positions[pixel];
        assert!((point[2] - 0.099).abs() < 1e-6);
        let mut project = vre_core::Project::new(document).unwrap();
        project.set("offset_inlay", 0.015).unwrap();
        let after = project.scene().unwrap();
        assert_eq!(before.parts[0], after.parts[0]);
        assert_ne!(before.parts[1], after.parts[1]);
        project.undo().unwrap();
        assert_eq!(project.scene().unwrap(), before);
    }

    #[test]
    fn exports_and_picks_the_named_inlay() {
        let scene = reconstruct(&capture()).unwrap().compile().unwrap();
        let glb = crate::delivery::glb(&scene).unwrap();
        let imported = crate::delivery::import_glb(&glb)
            .unwrap()
            .compile()
            .unwrap();
        let camera = crate::render::Camera {
            width: 65,
            height: 65,
            ..Default::default()
        };
        let frame = crate::render::render(&imported, &camera).unwrap();
        assert_eq!(frame.inspect(32, 32).unwrap()["part_id"], "inlay");
    }

    #[test]
    fn preserves_camera_orientation_and_front_winding() {
        let mut input = capture();
        let rotation = DQuat::from_rotation_y(std::f64::consts::FRAC_PI_2);
        for view in &mut input.views {
            view.origin = (rotation * DVec3::from_array(view.origin)).to_array();
            view.orientation = rotation.to_array();
        }
        let output = reconstruct(&input).unwrap();
        let scene = output.compile().unwrap();
        for part in scene.parts {
            let patch = part.mesh.as_ref().unwrap();
            for triangle in &patch.indices {
                let [a, b, c] =
                    triangle.map(|index| glam::Vec3::from_array(patch.positions[index as usize]));
                assert!((b - a).cross(c - a).x > 0.);
            }
        }
    }

    #[test]
    fn single_view_requires_explicit_relative_scale_and_never_completes_hidden_geometry() {
        let mut input = capture();
        input.scale = Scale::Relative {
            display_meters_per_unit: 0.1,
        };
        assert!(
            reconstruct(&input)
                .unwrap_err()
                .message
                .contains("calibrate")
        );
        input.views.truncate(1);
        let document = reconstruct(&input).unwrap();
        let info = document.provenance.unwrap();
        assert_eq!(info["metric"], false);
        assert_eq!(info["regions"]["rim"]["hidden_surfaces"], "unknown");
        assert!(
            info["regions"]["rim"]["anchor_only_vertices"]
                .as_u64()
                .unwrap()
                > 0
        );
        input.scale = Scale::Metric {
            reference: String::new(),
        };
        assert!(reconstruct(&input).is_err());
    }

    #[test]
    fn excludes_holes_depth_edges_and_conflicting_observations() {
        let mut input = capture();
        input.views[0].depth[6][5] = None;
        input.views[0].depth[6][7] = Some(2.);
        input.views[1].depth[6][6] = Some(5.);
        let document = reconstruct(&input).unwrap();
        let info = document.provenance.unwrap();
        let evidence = &info["regions"]["inlay"];
        assert_eq!(evidence["unmeshed_mask_pixels"], 2);
        assert_eq!(evidence["anchor_only_vertices"], 1);
    }

    #[test]
    fn rejects_missing_overlap_lens_errors_and_bad_samples() {
        let mut input = capture();
        input.views[1].origin[0] = 15.;
        assert!(
            reconstruct(&input)
                .unwrap_err()
                .message
                .contains("insufficient overlap")
        );
        input.views.truncate(1);
        input.views[0].intrinsics[0] = 0.;
        assert!(reconstruct(&input).is_err());
        input.views[0].intrinsics[0] = 20.;
        input.views[0].mask[0][0] = 3;
        assert!(reconstruct(&input).is_err());
        input.views[0].mask[0][0] = 1;
        input.views[0].depth[0][0] = Some(-1.);
        assert!(reconstruct(&input).is_err());
        input.views[0].depth[0].pop();
        assert!(
            reconstruct(&input)
                .unwrap_err()
                .message
                .contains("rectangular")
        );
    }
}
