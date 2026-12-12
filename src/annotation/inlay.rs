//! Project an open centerline onto visible surface samples. Keep the trim
//! separate so removing it never requires undoing a cut in the support.
use crate::{
    Edit,
    render::{Camera, Frame, Mode, render},
};
use glam::{Mat3, Mat4, Vec3};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::json;
use vre_core::{Change, Error, Project, Result, geometry};

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Inlay {
    /// Camera used to mark the pixels. Only nearest surface coverage matters.
    pub camera: Camera,
    /// Existing visible part ID required at every crossed pixel.
    pub target: String,
    /// New child part ID. Existing IDs cannot be replaced.
    pub id: String,
    /// Name for the raised trim.
    pub name: String,
    /// Existing VCL material ID.
    pub material: String,
    /// Open polyline through distinct `[x,y]` pixel centers from the upper left.
    #[schemars(length(min = 2, max = 128))]
    pub pixels: Vec<[u32; 2]>,
    /// Positive world-space tube radius in metres. The center lies on the surface.
    pub radius_m: f32,
    /// Maximum allowed camera depth change in metres between adjacent samples.
    pub max_depth_step_m: f32,
}

// Test every pixel traversed by a segment, including short crossings that a
// fixed-rate sampler can miss. Exact corner ties cross both axes at once.
fn segment(
    frame: &Frame,
    a: [u32; 2],
    b: [u32; 2],
    spec: &Inlay,
    budget: &mut usize,
) -> Result<Vec<Vec3>> {
    let [start, end] = [a, b].map(|p| glam::UVec2::from_array(p).as_ivec2());
    let delta = end - start;
    let steps = delta.abs();
    let mut tile = start;
    let mut entry = 0.;
    let mut depth = None::<f32>;
    let mut samples = Vec::new();
    loop {
        *budget = budget
            .checked_sub(1)
            .ok_or_else(|| vre_core::Error::limit("inlay exceeds 4096 pixel visits"))?;
        let crossed = (tile - start).abs();
        // Compare rational exit times using exact integer cross products.
        // Frame dimensions are already bounded to 2048.
        let numer = crossed * 2 + glam::IVec2::ONE;
        let x = numer.x * steps.y;
        let y = numer.y * steps.x;
        let exit = if tile == end {
            1.
        } else if x <= y {
            numer.x as f32 / (2 * steps.x) as f32
        } else {
            numer.y as f32 / (2 * steps.y) as f32
        };
        let t = if tile == start {
            0.
        } else if tile == end {
            1.
        } else {
            0.5 * (entry + exit)
        };
        let offset = (start - tile).as_vec2() + delta.as_vec2() * t;
        let pixel = tile.as_uvec2().to_array();
        let hit = frame
            .projected_surface(pixel, offset)?
            .ok_or_else(|| format!("inlay misses the surface at {pixel:?}"))?;
        if hit.id != spec.target {
            return Err(vre_core::Error::precondition(format!(
                "inlay expected {} at {pixel:?}, found {}",
                spec.target, hit.id
            ))
            .with_target(hit.id));
        }
        if depth.is_some_and(|last| (hit.depth - last).abs() > spec.max_depth_step_m) {
            return Err(vre_core::Error::precondition(format!(
                "inlay crosses a depth discontinuity at {pixel:?}"
            )));
        }
        depth = Some(hit.depth);
        samples.push(hit.point);
        if tile == end {
            break;
        }
        entry = exit;
        if x <= y {
            tile.x += delta.x.signum();
        }
        if y <= x {
            tile.y += delta.y.signum();
        }
    }
    Ok(samples)
}

// Retain each authored corner and insert points only where a chord would
// depart from the sampled surface by more than one tenth of the wire radius.
fn simplify(samples: &[Vec3], radius: f32, path: &mut Vec<Vec3>) -> Result<()> {
    let mut spans = vec![(0, samples.len() - 1)];
    while let Some((i, j)) = spans.pop() {
        let chord = samples[j] - samples[i];
        let length2 = chord.length_squared();
        if !(length2 > 0. && length2.is_finite()) {
            return Err(vre_core::Error::precondition(
                "unresolvable inlay segment, change the camera or pixel path",
            ));
        }
        let mut split = None;
        let mut worst = (radius * 0.1).powi(2);
        for k in i + 1..j {
            let v = samples[k] - samples[i];
            let t = (v.dot(chord) / length2).clamp(0., 1.);
            let d2 = (v - chord * t).length_squared();
            if d2 > worst {
                split = Some(k);
                worst = d2;
            }
        }
        if let Some(k) = split {
            spans.extend([(k, j), (i, k)]);
        } else {
            path.push(samples[j]);
            if path.len() > 2048 {
                return Err(Error::limit("inlay path exceeds 2048 sweep points"));
            }
        }
    }
    Ok(())
}

fn shape(world: Mat4, points: &[Vec3], radius: f32) -> Result<geometry::Shape> {
    let inverse = world.inverse();
    if !inverse.is_finite() {
        return Err("inlay target transform cannot be inverted".into());
    }
    let local = |p| inverse.transform_point3(p).to_array();
    let sweep = |path, radius| geometry::Shape::Sweep {
        path,
        radius,
        end_radius: None,
        segments: 12,
        subdivisions: 1,
        closed: false,
    };
    let linear = Mat3::from_mat4(world);
    let gram = linear.transpose() * linear;
    let s2 = gram.x_axis.x;
    if s2 > 0. && (gram / s2).abs_diff_eq(Mat3::IDENTITY, 1e-5) {
        return Ok(sweep(
            points.iter().copied().map(local).collect(),
            radius / s2.sqrt(),
        ));
    }
    // A round local sweep under anisotropic scaling or shear would become
    // elliptical. Build in metres, then transform its vertices into parent space.
    let mesh = geometry::build(&sweep(
        points.iter().map(|p| p.to_array()).collect(),
        radius,
    ))?;
    Ok(geometry::Shape::Surface {
        positions: mesh
            .positions
            .into_iter()
            .map(|p| local(p.into()))
            .collect(),
        indices: mesh.indices,
    })
}

/// Propose one revision-bound addition. The project is untouched on success
/// and on failure. Sampling stops at the first missed or occluded pixel.
pub fn inlay(project: &Project, spec: &Inlay) -> Result<Edit> {
    let doc = project.document();
    if spec.id == doc.id || doc.parts.iter().any(|p| p.id == spec.id) {
        return Err(vre_core::Error::exists("inlay needs an unused part ID").with_target(&spec.id));
    }
    if !doc.materials.contains_key(&spec.material) {
        return Err(vre_core::Error::not_found("inlay material", &spec.material));
    }
    let world = doc.world_transform(&spec.target)?;
    if ![spec.radius_m, spec.max_depth_step_m]
        .into_iter()
        .all(|v| v.is_finite() && v > 0.)
    {
        return Err("inlay radius and depth step must be positive finite metre values".into());
    }
    let points = &spec.pixels;
    if !(2..=128).contains(&points.len())
        || points.iter().enumerate().any(|(i, p)| {
            p[0] >= spec.camera.width || p[1] >= spec.camera.height || points[..i].contains(p)
        })
    {
        return Err("inlay requires 2..128 distinct pixels inside the camera frame".into());
    }
    let frame = render(
        &project.scene()?,
        &Camera {
            mode: Mode::Ids,
            ..spec.camera.clone()
        },
    )?;
    // Detect a reversal in the sketch before floating-point projection on
    // tilted faces can turn it into a near-zero tangent in the sweep.
    for corners in points.windows(3) {
        let xy = |p| glam::UVec2::from_array(p).as_ivec2();
        let a = xy(corners[1]) - xy(corners[0]);
        let b = xy(corners[2]) - xy(corners[1]);
        if a.perp_dot(b) == 0 && a.dot(b) < 0 {
            return Err("inlay cannot reverse along the preceding pixel segment".into());
        }
    }
    let mut path = vec![];
    let mut budget = 4096;
    for pair in points.windows(2) {
        let samples = segment(&frame, pair[0], pair[1], spec, &mut budget)?;
        if path.is_empty() {
            path.push(samples[0]);
        }
        simplify(&samples, spec.radius_m, &mut path)?;
    }
    let part = serde_json::from_value(json!({
        "id":spec.id,"name":spec.name,"parent":spec.target,"material":spec.material,
        "shape":shape(world,&path,spec.radius_m)?
    }))
    .map_err(|e| e.to_string())?;
    let edit = Edit {
        revision: project.revision(),
        label: format!("Project trim onto {}", spec.target),
        changes: vec![Change::Put {
            part: Box::new(part),
        }],
    };
    edit.preview(project)?;
    Ok(edit)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;

    fn fixture(extra: Option<Value>) -> (Project, Inlay) {
        let mut parts = vec![json!({
            "id":"panel","name":"Panel",
            "shape":{"kind":"extrude","depth":0.1,"profile":[[-1,-1],[1,-1],[1,1],[-1,1]]}
        })];
        if let Some(extra) = extra {
            parts.push(extra);
        }
        let doc = serde_json::from_value(json!({
            "id":"study","version":1,"name":"Study","brief":"Lay a wire",
            "materials":{"brass":{"color":[0.98,0.65,0.3]}}, "parts":parts
        }))
        .unwrap();
        let spec = Inlay {
            camera: Camera {
                width: 101,
                height: 101,
                target: Some([0.; 3]),
                span: Some(2.4),
                ..Default::default()
            },
            target: "panel".into(),
            id: "wire".into(),
            material: "brass".into(),
            name: "Raised brass trim".into(),
            radius_m: 0.018,
            max_depth_step_m: 0.08,
            pixels: vec![[18, 34], [82, 66]],
        };
        (Project::new(doc).unwrap(), spec)
    }

    #[test]
    fn inlay_on_tilted_plane_is_a_compact_visible_sweep_and_undo_is_exact() {
        let (mut project, mut spec) = fixture(None);
        spec.camera.yaw = 23.;
        let before = project.scene().unwrap();
        let edit = inlay(&project, &spec).unwrap();
        assert_eq!(project.revision(), 0);
        let preview = edit.preview(&project).unwrap();
        assert_eq!(preview.parts[0], before.parts[0]);
        let frame = render(&preview, &spec.camera).unwrap();
        assert_eq!(frame.inspect(50, 50).unwrap()["part_id"], "wire");
        edit.commit(&mut project).unwrap();
        let node = &project.document().parts[1];
        assert_eq!(node.parent.as_deref(), Some("panel"));
        let shape = node.shape.as_ref().unwrap();
        assert_eq!(shape["kind"], "sweep");
        let path = shape["path"].as_array().unwrap();
        assert_eq!(path.len(), 2);
        for p in path {
            assert!((p[2].as_f64().unwrap() - 0.1).abs() < 1e-5);
        }
        assert!(
            inlay(&project, &spec)
                .unwrap_err()
                .message
                .contains("unused")
        );
        project.undo().unwrap();
        assert_eq!(project.scene().unwrap(), before);
        assert!(
            edit.commit(&mut project)
                .unwrap_err()
                .message
                .contains("stale")
        );
    }

    #[test]
    fn inlay_preserves_world_radius_under_shear_and_parent_scale() {
        let (project, spec) = fixture(None);
        let mut doc = project.document().clone();
        doc.parts[0].parent = Some("base".into());
        doc.parts[0].rotation = [json!(0), json!(0), json!(18)];
        doc.parts.push(
            serde_json::from_value(json!({
                "id":"base","name":"Support","scale":[2,1.5,0.75],"rotation":[0,15,0]
            }))
            .unwrap(),
        );
        let project = Project::new(doc).unwrap();
        let preview = inlay(&project, &spec).unwrap().preview(&project).unwrap();
        let mesh = preview.parts.last().unwrap().mesh.as_ref().unwrap();
        let cap_center = Vec3::from_array(mesh.positions[mesh.positions.len() - 2]);
        for p in &mesh.positions[..12] {
            assert!((cap_center.distance(Vec3::from_array(*p)) - spec.radius_m).abs() < 1e-5);
        }
    }

    #[test]
    fn inlay_stops_at_hidden_pixels_between_control_points() {
        // The small plate covers one pixel in a cell only briefly crossed by
        // the diagonal, away from both endpoints and their midpoint.
        let (project, spec) = fixture(Some(json!({
            "id":"clip","name":"Clip","position":[-0.552,0.264,0.2],
            "shape":{"kind":"extrude","depth":0.1,"profile":[[-0.01,-0.01],[0.01,-0.01],[0.01,0.01],[-0.01,0.01]]}
        })));
        assert!(
            inlay(&project, &spec)
                .unwrap_err()
                .message
                .contains("found clip")
        );
        assert_eq!(project.revision(), 0);
    }

    #[test]
    fn inlay_bounds_the_combined_sampling_work_across_segments() {
        let (project, mut spec) = fixture(None);
        spec.pixels = (15..85)
            .map(|row| [if row % 2 == 0 { 12 } else { 88 }, row])
            .collect();
        assert!(
            inlay(&project, &spec)
                .unwrap_err()
                .message
                .contains("4096 pixel visits")
        );
        assert_eq!(project.revision(), 0);
    }

    #[test]
    fn inlay_rejects_jumps_inside_one_part_and_invalid_requests() {
        let (project, mut spec) = fixture(None);
        let mut doc = project.document().clone();
        doc.parts[0].shape = Some(json!({"kind":"surface",
            "positions":[[-1,-1,0],[0,-1,0],[0,1,0],[-1,1,0],[0,-1,0.2],[1,-1,0.2],[1,1,0.2],[0,1,0.2]],
            "indices":[[0,1,2],[0,2,3],[4,5,6],[4,6,7]]
        }));
        let stepped = Project::new(doc).unwrap();
        assert!(
            inlay(&stepped, &spec)
                .unwrap_err()
                .message
                .contains("depth")
        );
        for bad in [
            vec![],
            vec![[18, 34], [18, 34]],
            vec![[0, 0], [101, 50]],
            vec![[0, 0], [32, 50]],
            vec![[10, 50], [90, 50], [15, 50]],
        ] {
            spec.pixels = bad;
            assert!(inlay(&project, &spec).is_err());
        }
        spec.pixels = vec![[18, 34], [82, 66]];
        spec.radius_m = f32::NAN;
        assert!(inlay(&project, &spec).is_err());
        spec.radius_m = 0.01;
        spec.max_depth_step_m = 0.;
        assert!(inlay(&project, &spec).is_err());
        spec.max_depth_step_m = 0.2;
        spec.material = "missing".into();
        assert!(inlay(&project, &spec).is_err());
    }
}
