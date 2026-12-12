//! Non-destructive component-scale patina from rain exposure and a high-water mark.
use crate::render::{Camera, Mode, render};
use glam::DVec3;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use vre_core::{Change, Document, Error, Material, Result, err};

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Aging {
    /// Distinct mesh IDs. Other meshes still cast rain shadows.
    pub parts: Vec<String>,
    /// Fraction of rain-exposed material affected, in `[0, 1]`.
    pub rain: f32,
    /// World-space Y in metres where the damp layer fades to zero.
    pub waterline_m: f32,
    /// Vertical distance in metres from full dampness to the waterline.
    pub rise_m: f32,
    /// Strength of damp discoloration below the waterline, in `[0, 1]`.
    pub damp: f32,
    /// sRGB tint of the deposit or oxide, in `[0, 1]` per channel.
    pub tint: [f32; 3],
}

/// Produce one editable material per affected component, without replacing
/// a shared material. Vertical exposure is sampled from an orthographic ID pass.
pub fn propose(doc: &Document, settings: &Aging) -> Result<Vec<Change>> {
    let targets: BTreeSet<_> = settings.parts.iter().collect();
    if targets.is_empty() || targets.len() != settings.parts.len() || targets.len() > 256 {
        return Err("select 1..256 distinct mesh IDs".into());
    }
    if !settings.waterline_m.is_finite()
        || !settings.rise_m.is_finite()
        || settings.rise_m <= 0.
        || [settings.rain, settings.damp]
            .iter()
            .chain(&settings.tint)
            .any(|v| !(0.0..=1.0).contains(v))
    {
        return Err(
            "expected finite waterline, positive rise and strengths and tint in [0,1]".into(),
        );
    }
    let scene = doc.compile()?;
    for id in targets {
        if !scene.parts.iter().any(|p| &p.id == id && p.mesh.is_some()) {
            return Err(err!("expected a mesh for {id}"));
        }
    }

    let sky = render(
        &scene,
        &Camera {
            pitch: 90.,
            width: 512,
            height: 512,
            mode: Mode::Ids,
            ..Camera::default()
        },
    )?;
    let pixel_area = (f64::from(sky.fixed_camera().span.ok_or("cannot frame scene")?)
        / f64::from(sky.height))
    .powi(2);
    let mut wet_area = BTreeMap::<&str, f64>::new();
    for y in 0..sky.height {
        for x in 0..sky.width {
            if let Some(hit) = sky.surface(x, y)? {
                *wet_area.entry(hit.id).or_default() += pixel_area;
            }
        }
    }

    let mut changes = Vec::new();
    let mut new_ids = (0..256)
        .map(|i| format!("patina_{i}"))
        .filter(|id| !doc.materials.contains_key(id));
    for id in &settings.parts {
        let p = scene
            .parts
            .iter()
            .find(|p| &p.id == id)
            .ok_or("missing selected mesh")?;
        let mesh = p.mesh.as_ref().ok_or("expected mesh")?;
        let (mut area, mut low_area) = (0., 0.);
        for face in &mesh.indices {
            let [a, b, c] = face.map(|i| DVec3::from(mesh.positions[i as usize].map(f64::from)));
            let triangle_area = (b - a).cross(c - a).length() * 0.5;
            let y = (a.y + b.y + c.y) / 3.;
            area += triangle_area;
            low_area += triangle_area
                * ((f64::from(settings.waterline_m) - y) / f64::from(settings.rise_m))
                    .clamp(0., 1.);
        }
        let exposure =
            (wet_area.get(id.as_str()).copied().unwrap_or_default() / area).clamp(0., 1.) as f32;
        let dampness = (low_area / area) as f32;
        let strength = 1. - (1. - settings.rain * exposure) * (1. - settings.damp * dampness);
        if strength <= 0. {
            continue;
        }
        let mut part = doc
            .parts
            .iter()
            .find(|node| &node.id == id)
            .ok_or_else(|| Error::not_found("part", id))?
            .clone();
        if doc.materials.len() + changes.len() / 2 >= 256 {
            return Err(Error::limit("patina exceeds the 256-material budget"));
        }
        let key = new_ids.next().ok_or("no available patina names")?;
        let blend = |a: f32, b: f32| a * (1. - strength) + b * strength;
        let material = Material {
            color: std::array::from_fn(|i| blend(p.material.color[i], settings.tint[i])),
            metallic: blend(p.material.metallic, 0.),
            roughness: blend(p.material.roughness, 0.9),
            ..p.material.clone()
        };
        part.material = Some(key.clone());
        changes.push(Change::Material { id: key, material });
        changes.push(Change::Put {
            part: Box::new(part),
        });
    }
    if changes.is_empty() {
        return Err(vre_core::Error::precondition(
            "no exposure or dampness on selected meshes",
        ));
    }
    Ok(changes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use vre_core::Project;

    fn fixture() -> (Project, Aging) {
        let document = serde_json::from_value(json!({
            "version":1,"id":"shrine","name":"Rain test","brief":"Plate under shelter",
            "materials":{"brass":{"color":[1.,0.8,0.2],"metallic":0.9}},
            "parts":[
                {"id":"floor","name":"floor","material":"brass","shape":{"kind":"extrude","depth":1.,"profile":[[0,0],[1,0],[1,0.2],[0,0.2]]}},
                {"id":"roof","name":"roof","material":"brass","position":[0,3,0],"shape":{"kind":"extrude","depth":1.,"profile":[[0,0],[1,0],[1,0.2],[0,0.2]]}}
            ]
        })).unwrap();
        (
            Project::new(document).unwrap(),
            Aging {
                parts: vec!["floor".into(), "roof".into()],
                rain: 1.,
                waterline_m: 1.,
                rise_m: 0.5,
                damp: 0.,
                tint: [0., 0.2, 0.25],
            },
        )
    }

    #[test]
    fn exposure_and_dampness_respect_shelter_and_undo() {
        let (mut project, mut settings) = fixture();
        let initial = project.document().clone();
        let rain = propose(&initial, &settings).unwrap();
        let wet = project.preview(&rain).unwrap().compile().unwrap();
        assert_eq!(wet.parts[0].material, initial.materials["brass"]);
        assert!(wet.parts[1].material.metallic < 0.7);
        settings.rain = 0.;
        settings.damp = 1.;
        let damp = propose(&initial, &settings).unwrap();
        project.commit(0, "high tide", &damp).unwrap();
        let scene = project.scene().unwrap();
        assert_eq!(scene.parts[0].material.color, settings.tint);
        assert_eq!(scene.parts[1].material, initial.materials["brass"]);
        project.undo().unwrap();
        assert_eq!(project.document(), &initial);
    }

    #[test]
    fn historical_flood_leaves_the_sheltered_lintel_and_bell_intact() {
        let doc = serde_json::from_str(include_str!("../examples/sanctuary.json")).unwrap();
        let settings = serde_json::from_str(include_str!("../examples/aging.json")).unwrap();
        let changes = propose(&doc, &settings).unwrap();
        let project = Project::new(doc).unwrap();
        let before = project.scene().unwrap();
        let after = project.preview(&changes).unwrap().compile().unwrap();
        for (old, new) in before.parts.iter().zip(&after.parts) {
            assert_eq!(old.id, new.id);
            assert_eq!(old.mesh, new.mesh);
            match old.id.as_str() {
                "lintel" | "bell" => assert_eq!(old.material, new.material),
                "step0" => assert_ne!(old.material, new.material),
                _ => {}
            }
        }
    }

    #[test]
    fn invalid_or_empty_requests_have_no_effect() {
        let (project, mut settings) = fixture();
        let doc = project.document();
        settings.parts.pop();
        assert!(propose(doc, &settings).is_err());
        settings.parts.push("missing".into());
        assert!(propose(doc, &settings).is_err());
        settings.parts = vec!["roof".into()];
        settings.rise_m = f32::NAN;
        assert!(propose(doc, &settings).is_err());
    }
}
