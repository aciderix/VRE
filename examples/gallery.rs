//! Build the benchmark strip from the actual editable sources.
use std::path::Path;
use vre::render::{Camera, gallery};
use vre_core::{Project, write_atomic};

fn main() -> Result<(), String> {
    let mut scenes = Vec::new();
    for (name, yaw, pitch) in [
        ("relic", 0., 0.),
        ("gate", 12., 4.),
        ("guardian", -15., 6.),
        ("automaton", 0., 0.),
        ("sanctuary", 22., 17.),
    ] {
        let file = format!("examples/{name}.json");
        let project = Project::load(Path::new(&file))?;
        let scene = project.scene()?;
        println!(
            "{name}: {} nodes, {} triangles",
            scene.parts.len(),
            scene
                .parts
                .iter()
                .filter_map(|p| p.mesh.as_ref())
                .map(|m| m.indices.len())
                .sum::<usize>()
        );
        scenes.push((
            scene,
            Camera {
                yaw,
                pitch,
                ..Default::default()
            },
        ));
    }
    let frames: Vec<_> = scenes.iter().map(|(s, c)| (s, c.clone())).collect();
    write_atomic(Path::new("docs/gallery.png"), &gallery(&frames)?)
}
