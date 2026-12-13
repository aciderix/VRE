//! Map a pixel on a diagnostic capture back to an editable component.
use vre_core::{Change, Document, Modifier, Result};
mod inlay;
pub use inlay::{Inlay, inlay};

use crate::render::{Camera, Mode, render};
use glam::Mat3;
use serde_json::json;

/// Propose a local sculpt layer along the picked triangle's world-space normal.
/// Positive displacement raises the surface. The returned edit is unapplied.
pub fn stroke(
    doc: &Document,
    camera: &Camera,
    pixel: [u32; 2],
    radius_m: f32,
    displacement_m: f32,
) -> Result<Change> {
    if !radius_m.is_finite()
        || radius_m <= 0.
        || !displacement_m.is_finite()
        || displacement_m == 0.
    {
        return Err(
            "stroke needs a positive finite radius and a finite nonzero displacement".into(),
        );
    }
    let scene = doc.compile()?;
    // The ID pass has the same coverage as the shaded pass, without lighting.
    let frame = render(
        &scene,
        &Camera {
            mode: Mode::Ids,
            ..camera.clone()
        },
    )?;
    let hit = frame
        .surface(pixel[0], pixel[1])?
        .ok_or_else(|| vre_core::Error::precondition("stroke misses the geometry"))?;
    let world = doc.world_transform(hit.id)?;
    let inv = world.inverse();
    let center = inv.transform_point3(hit.point);
    let direction = inv.transform_vector3(hit.normal);
    let amount = displacement_m * direction.length();
    // Bound the squared maximum stretch by the largest absolute row sum
    // of AᵀA. This handles shear from rotated, non-uniformly scaled parents.
    let linear = Mat3::from_mat4(world);
    let gram = linear.transpose() * linear;
    let stretch = [gram.x_axis, gram.y_axis, gram.z_axis]
        .into_iter()
        .map(|column| column.abs().element_sum())
        .fold(0., f32::max)
        .sqrt();
    let radius = radius_m / stretch;
    if !amount.is_finite() || !radius.is_finite() || radius <= 0. || !center.is_finite() {
        return Err("stroke out of range for component transform".into());
    }
    let mut preview = doc.clone();
    let Some(node) = preview.parts.iter_mut().find(|p| p.id == hit.id) else {
        let template = doc.template_of(hit.id).unwrap_or_default();
        return Err(vre_core::Error::precondition(format!(
            "{} is generated from {template} by a repeat or mirror; a sculpt layer on {template} would change every copy",
            hit.id
        ))
        .with_target(hit.id)
        .with_hint("make the copy a declared part first, or sculpt the declaration on purpose"));
    };
    node.modifiers.push(Modifier::Sculpt {
        center: center.into(),
        radius,
        direction: direction
            .try_normalize()
            .ok_or("invalid surface normal")?
            .into(),
        amount: json!(amount),
    });
    let part = Box::new(node.clone());
    if preview.compile()? == scene {
        return Err(vre_core::Error::precondition(
            "stroke changes no vertices, check masks, enlarge radius or subdivide",
        ));
    }
    Ok(Change::Put { part })
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::Vec3;
    use vre_core::Project;

    fn patch() -> (Project, Camera) {
        let doc = serde_json::from_value(json!({
            "id":"study","version":1,"name":"Study","brief":"Raise a relief",
            "parts":[
                {"id":"base","name":"Base","scale":[2,1.5,1],"rotation":[0,25,0],"position":[2.5,1,0.2]},
                {"id":"panel","name":"Panel","parent":"base","rotation":[20,0,35],
                    "shape":{"kind":"surface","positions":[[0,0,0],[-1,-1,0],[1,-1,0],[1,1,0],[-1,1,0]],
                    "indices":[[0,1,2],[0,2,3],[0,3,4],[0,4,1]]}}
            ]
        })).unwrap();
        let camera = Camera {
            width: 63,
            height: 63,
            target: Some([2.5, 1., 0.2]),
            ..Camera::default()
        };
        (Project::new(doc).unwrap(), camera)
    }

    #[test]
    fn move_in_world_space_under_scaled_rotated_ancestors_and_undo() {
        let (mut project, camera) = patch();
        let original = project.scene().unwrap();
        let frame = render(&original, &camera).unwrap();
        let hit = frame.surface(31, 31).unwrap().unwrap();
        let change = stroke(project.document(), &camera, [31, 31], 0.3, -0.05).unwrap();
        assert_eq!(project.revision(), 0);
        project.commit(0, "dent", &[change]).unwrap();
        let edited = project.scene().unwrap();
        let vertices = &edited.parts[1].mesh.as_ref().unwrap().positions;
        let expected = hit.point - 0.05 * hit.normal;
        assert!(Vec3::from(vertices[0]).distance(expected) < 1e-5);
        assert_eq!(
            &vertices[1..],
            &original.parts[1].mesh.as_ref().unwrap().positions[1..]
        );
        project.undo().unwrap();
        assert_eq!(project.scene().unwrap(), original);
    }

    #[test]
    fn cannot_edit_background_or_empty_brush() {
        let (project, camera) = patch();
        let doc = project.document();
        assert!(
            stroke(doc, &camera, [0, 0], 1., 0.1)
                .unwrap_err()
                .message
                .contains("misses")
        );
        assert!(
            stroke(doc, &camera, [32, 31], 0.001, 0.1)
                .unwrap_err()
                .message
                .contains("no vertices")
        );
        assert!(stroke(doc, &camera, [31, 31], 0., 0.1).is_err());
    }
}
