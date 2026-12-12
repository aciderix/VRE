//! Rebuild the five studio portraits and gallery from the actual editable sources.
use std::path::Path;
use vre::render::{Camera, Mode, gallery, render};
use vre_core::{Project, read_json, write_atomic};

fn main() -> Result<(), String> {
    let directory = Path::new("docs/artwork");
    std::fs::create_dir_all(directory).map_err(|e| e.to_string())?;
    let mut scenes = Vec::new();
    for name in ["relic", "gate", "guardian", "automaton", "sanctuary"] {
        let project = Project::load(Path::new(&format!("examples/{name}.json")))?;
        let camera: Camera = read_json(Path::new(&format!("examples/{name}.camera.json")))?;
        let scene = project.scene()?;
        let triangles = scene
            .parts
            .iter()
            .filter_map(|p| p.mesh.as_ref())
            .map(|m| m.indices.len())
            .sum::<usize>();
        println!("{name}: {} nodes, {triangles} triangles", scene.parts.len());
        let frame = render(&scene, &camera).map_err(|e| format!("{name}: {e}"))?;
        write_atomic(&directory.join(format!("{name}.png")), &frame.png()?)?;
        scenes.push((scene, camera));
    }
    let frames: Vec<_> = scenes.iter().map(|(s, c)| (s, c.clone())).collect();
    write_atomic(Path::new("docs/gallery.png"), &gallery(&frames)?)?;
    // Inspect the depth of every model without the color and finish cues.
    let study: Vec<_> = scenes
        .iter()
        .map(|(s, _)| {
            (
                s,
                Camera {
                    yaw: 68.,
                    pitch: 10.,
                    mode: Mode::Clay,
                    ..Camera::default()
                },
            )
        })
        .collect();
    write_atomic(&directory.join("profiles.png"), &gallery(&study)?)
}
