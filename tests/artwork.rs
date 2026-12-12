//! Exercise the full editable assets at delivery resolution. Kept out of the
//! default debug test loop because the six scenes exceed a million triangles.
use std::path::Path;
use vre::{
    delivery,
    render::{Camera, Mode, render},
};
use vre_core::{Project, read_json};

#[test]
#[ignore = "run with cargo test --release --test artwork -- --ignored"]
fn full_resolution_artwork_preserves_topology_identity_and_framing() {
    for name in [
        "relic",
        "gate",
        "guardian",
        "automaton",
        "sanctuary",
        "plume",
    ] {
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

#[test]
#[ignore = "run with cargo test --release --test artwork -- --ignored"]
fn refinement_checks_contact_even_when_a_trial_reproduces_the_reference() {
    let mut project = Project::load(Path::new("examples/plume.json")).unwrap();
    let before = project.scene().unwrap();
    project.set("jewel", 0.006).unwrap();
    let review: vre::reference::Review =
        read_json(Path::new("examples/plume.compare.json")).unwrap();
    let target = std::fs::read("docs/artwork/plume-target.png").unwrap();
    let result = vre::reference::compare(&project, &target, &review, true)
        .unwrap()
        .report;
    let trials = &result["trials"];
    assert_eq!(trials[0]["evaluation"]["blocked"][0], "contact(opal,bezel)");
    assert_eq!(trials[3]["evaluation"]["blocked"][0], "heel");
    assert_eq!(result["selected_trial"], 2);
    assert_eq!(result["baseline"]["first_check"]["kind"], "contact");
    let edit: vre::Edit = serde_json::from_value(result["proposed_edit"].clone()).unwrap();
    assert_eq!(project.revision(), 1);
    edit.commit(&mut project).unwrap();
    assert!(project.scene().unwrap() == before);
    project.undo().unwrap();
    assert_eq!(project.document().parameters["jewel"], 0.006);
}

#[test]
#[ignore = "run with cargo test --release --test artwork -- --ignored"]
fn original_references_match_and_report_holdout_failures() {
    for name in ["relic", "automaton", "gate", "guardian", "sanctuary"] {
        let project = Project::load(Path::new(&format!("examples/{name}.json"))).unwrap();
        let spec = read_json(Path::new(&format!("references/{name}.json"))).unwrap();
        let png = std::fs::read(format!("references/{name}.png")).unwrap();
        let result = vre::reference::register(&project, &png, &spec).unwrap();
        assert!(result.fit_rms_px < result.seed_rms_px, "{name}");
        assert!(
            result.landmarks.iter().all(|l| l.visible_part_pixels > 0),
            "{name}"
        );
        let regression = result.check_rms_px.unwrap() > result.seed_check_rms_px.unwrap();
        assert_eq!(
            result
                .warnings
                .iter()
                .any(|w| w.contains("check error increased")),
            regression
        );
        assert!(result.landmarks.iter().filter(|l| l.check_only).count() >= 2);
        let frame = render(
            &project.scene().unwrap(),
            &Camera {
                mode: Mode::Ids,
                ..result.comparison.camera
            },
        )
        .unwrap();
        let (w, h) = (frame.width as usize, frame.height as usize);
        assert!(
            frame
                .silhouette()
                .enumerate()
                .all(|(i, on)| !on
                    || ((8..w - 8).contains(&(i % w)) && (8..h - 8).contains(&(i / w)))),
            "{name} clipped"
        );
    }
}
