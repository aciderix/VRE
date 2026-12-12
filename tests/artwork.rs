//! Exercise the full editable assets at delivery resolution. Kept out of the
//! default debug test loop because the five scenes exceed a million triangles.
use std::path::Path;
use vre::{
    delivery,
    render::{Camera, Mode, render},
};
use vre_core::{Project, read_json};

#[test]
#[ignore = "run with cargo test --release --test artwork -- --ignored"]
fn full_resolution_artwork_preserves_topology_identity_and_framing() {
    for name in ["relic", "gate", "guardian", "automaton", "sanctuary"] {
        let project = Project::load(Path::new(&format!("examples/{name}.json"))).unwrap();
        let scene = project.scene().unwrap();
        let report = delivery::inspect(&scene);
        assert_eq!(report["valid"], true, "{name}");
        for part in report["parts"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|p| p.get("topology").is_some())
        {
            let t = &part["topology"];
            assert_eq!(t["non_manifold_edges"], 0, "{name} {}", part["id"]);
            assert_eq!(t["winding_conflicts"], 0, "{name} {}", part["id"]);
            if t["boundary_edges"] != 0 {
                assert_eq!(
                    part["material"]["double_sided"], true,
                    "{name} {}",
                    part["id"]
                );
            }
        }
        let camera: Camera = read_json(Path::new(&format!("examples/{name}.camera.json"))).unwrap();
        assert_eq!(camera.mode, Mode::Beauty);
        let frame = render(&scene, &camera).unwrap();
        let w = frame.width as usize;
        let h = frame.height as usize;
        assert!(
            frame.silhouette().filter(|v| *v).count() > w * h / 10,
            "{name}"
        );
        for (i, visible) in frame.silhouette().enumerate() {
            if visible {
                assert!(
                    i % w > 0 && i % w < w - 1 && i / w > 0 && i / w < h - 1,
                    "{name} touches frame edge"
                );
            }
        }
        drop(frame);
        let bytes = delivery::glb(&scene).unwrap();
        let restored = delivery::import_glb(&bytes).unwrap().compile().unwrap();
        assert!(scene.parts == restored.parts, "{name} lost component data");
        assert!(
            bytes == delivery::glb(&restored).unwrap(),
            "{name} changed on re-export"
        );
    }
}
