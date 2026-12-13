//! Render both gate studies at the same framing, plus the revised gate in clay.
use std::path::Path;
use vre::render::{Camera, gallery, render};
use vre_core::{Project, Result, read_json, write_atomic};

fn main() -> Result<()> {
    let original = Project::load(Path::new("examples/gate.json"))?.scene()?;
    let revised = Project::load(Path::new("examples/gate-v2.json"))?.scene()?;
    let camera: Camera = read_json(Path::new("examples/gate-v2.camera.json"))?;
    let side: Camera = read_json(Path::new("examples/gate-v2.side.json"))?;
    let output = Path::new("docs/artwork");
    write_atomic(
        &output.join("gate-v2.png"),
        &render(&revised, &camera)?.png()?,
    )?;
    let views = [
        (&original, camera.clone()),
        (&revised, camera),
        (&revised, side),
    ];
    write_atomic(&output.join("gate-revision.png"), &gallery(&views)?)
}
