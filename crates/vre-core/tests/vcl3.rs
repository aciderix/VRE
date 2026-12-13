//! VCL version 3: indexed repetition along curves, mirrored twins and
//! controls counted in whole numbers.
use glam::Vec3;
use serde_json::{Value, json};
use std::collections::BTreeSet;
use vre_core::{Change, Document, ErrorCode, Project, Scene};

fn document(value: Value) -> Document {
    serde_json::from_value(value).unwrap()
}

fn change(value: Value) -> Change {
    serde_json::from_value(value).unwrap()
}

/// A wedge stone, upright along +Y, front facing +Z.
fn stone() -> Value {
    json!({"kind":"extrude","depth":0.2,"profile":[[-0.1,0],[0.1,0],[0.14,0.3],[-0.14,0.3]]})
}

fn arch(count: Value) -> Value {
    json!({
        "version":3,"id":"arch","name":"Arch","brief":"",
        "parameters":{
            "stones":{"value":7,"unit":"count","min":3,"max":21,"description":"Stones in the arch."},
            "radius":{"value":1.5,"unit":"m","min":1,"max":3,"description":"Inner radius of the arch."}
        },
        "materials":{"ashlar":{"color":[0.7,0.65,0.55]},"marl":{"color":[0.72,0.58,0.45]}},
        "parts":[
            {"id":"ring","name":"Ring","position":[0,2,0]},
            {"id":"stone","name":"Voussoir","parent":"ring","shape":stone(),
             "repeat":{"count":count,"along":{"kind":"arc","radius":"$radius","start":0,"end":180},
                       "materials":["ashlar","marl"]}},
            {"id":"stone_gem","name":"Stone gem","parent":"stone","position":[0,0.15,0.2],
             "scale":["=1 + 0.1 * i","=1 + 0.1 * i",1],
             "shape":{"kind":"gem","radius":0.04,"depth":0.02}}
        ]
    })
}

fn centroid(scene: &Scene, id: &str) -> Vec3 {
    let mesh = scene
        .parts
        .iter()
        .find(|p| p.id == id)
        .unwrap()
        .mesh
        .as_ref()
        .unwrap();
    mesh.positions
        .iter()
        .map(|p| Vec3::from_array(*p))
        .sum::<Vec3>()
        / mesh.positions.len() as f32
}

/// Six times the signed volume of a closed mesh: positive when faces point out.
fn signed_volume(scene: &Scene, id: &str) -> f32 {
    let mesh = scene
        .parts
        .iter()
        .find(|p| p.id == id)
        .unwrap()
        .mesh
        .as_ref()
        .unwrap();
    mesh.indices
        .iter()
        .map(|&[a, b, c]| {
            let [a, b, c] = [a, b, c].map(|i| Vec3::from_array(mesh.positions[i as usize]));
            a.dot(b.cross(c))
        })
        .sum()
}

#[test]
fn a_repetition_places_stones_along_an_arc_with_stable_ids() {
    let doc = document(arch(json!("$stones")));
    let scene = doc.compile().unwrap();
    let ids: Vec<&str> = scene.parts.iter().map(|p| p.id.as_str()).collect();
    assert_eq!(
        ids,
        [
            "ring",
            "stone_0",
            "stone_gem_0",
            "stone_1",
            "stone_gem_1",
            "stone_2",
            "stone_gem_2",
            "stone_3",
            "stone_gem_3",
            "stone_4",
            "stone_gem_4",
            "stone_5",
            "stone_gem_5",
            "stone_6",
            "stone_gem_6"
        ]
    );
    let name = |id: &str| {
        scene
            .parts
            .iter()
            .find(|p| p.id == id)
            .unwrap()
            .name
            .clone()
    };
    assert_eq!(name("stone_3"), "Voussoir 3");
    assert_eq!(name("stone_gem_3"), "Stone gem 3");
    // Cells: the middle stone sits at the crown, upright.
    let crown = centroid(&scene, "stone_3");
    assert!(crown.x.abs() < 1e-4, "{crown}");
    assert!(crown.y > 2.0 + 1.5, "{crown}");
    // Instances take the materials in turn.
    let color = |id: &str| {
        scene
            .parts
            .iter()
            .find(|p| p.id == id)
            .unwrap()
            .material
            .color
    };
    assert_eq!(color("stone_0"), [0.7, 0.65, 0.55]);
    assert_eq!(color("stone_1"), [0.72, 0.58, 0.45]);
    assert_eq!(color("stone_2"), color("stone_0"));
    // The index reaches descendants: later gems are larger.
    let size = |id: &str| {
        let mesh = scene
            .parts
            .iter()
            .find(|p| p.id == id)
            .unwrap()
            .mesh
            .as_ref()
            .unwrap();
        let xs = mesh.positions.iter().map(|p| p[0]);
        let (lo, hi) = xs.fold((f32::MAX, f32::MIN), |(l, h), x| (l.min(x), h.max(x)));
        hi - lo
    };
    assert!(size("stone_gem_3") > size("stone_gem_0"));
    // Every stone is closed and faces outward.
    assert!(signed_volume(&scene, "stone_5") > 0.);
}

#[test]
fn the_count_is_a_control_and_must_be_whole() {
    let mut project = Project::new(document(arch(json!("$stones")))).unwrap();
    project.set("stones", 9.).unwrap();
    let scene = project.scene().unwrap();
    assert!(scene.parts.iter().any(|p| p.id == "stone_8"));
    let error = project.set("stones", 9.5).unwrap_err();
    assert_eq!(error.code, ErrorCode::OutOfRange);
    assert_eq!(error.target.as_deref(), Some("stones"));
    // A literal count outside 0..=256 fails on the node.
    for bad in [json!(300), json!(-1), json!("=1.5")] {
        let error = document(arch(bad)).compile().unwrap_err();
        assert_eq!(error.code, ErrorCode::OutOfRange, "{error}");
        assert_eq!(error.target.as_deref(), Some("stone"));
    }
    // Zero instances remove the subtree.
    let none = document(arch(json!(0))).compile().unwrap();
    assert_eq!(none.parts.len(), 1);
    // Fractional bounds for a counted control are refused.
    let mut doc = document(arch(json!("$stones")));
    doc.parameters.get_mut("stones").unwrap().max = Some(21.5);
    assert_eq!(doc.compile().unwrap_err().code, ErrorCode::OutOfRange);
}

#[test]
fn a_mirror_builds_a_reflected_twin_with_renamed_ids() {
    let doc = document(json!({
        "version":3,"id":"gate","name":"Gate","brief":"",
        "parameters":{"spread":{"value":2,"unit":"m","min":1,"max":3,"description":"Half the distance between the piers."}},
        "parts":[
            {"id":"west_pier","name":"West pier","position":["=-spread",0,0],
             "shape":{"kind":"extrude","depth":0.4,"profile":[[-0.3,0],[0.2,0],[0.2,2],[-0.3,2]]},
             "mirror":{"axis":"x","rename":{"from":"west","to":"east"}}},
            {"id":"west_lamp","name":"Lamp of the west pier","parent":"west_pier","position":[-0.4,1.5,0],
             "shape":{"kind":"gem","radius":0.08,"depth":0.06}}
        ]
    }));
    let scene = doc.compile().unwrap();
    let ids: BTreeSet<&str> = scene.parts.iter().map(|p| p.id.as_str()).collect();
    assert_eq!(
        ids,
        BTreeSet::from(["west_pier", "west_lamp", "east_pier", "east_lamp"])
    );
    let part = |id: &str| scene.parts.iter().find(|p| p.id == id).unwrap();
    assert_eq!(part("east_pier").name, "East pier");
    assert_eq!(part("east_lamp").name, "Lamp of the east pier");
    assert_eq!(part("east_lamp").parent.as_deref(), Some("east_pier"));
    // Geometry is reflected across x = 0, inner faces toward the passage.
    let (w, e) = (centroid(&scene, "west_pier"), centroid(&scene, "east_pier"));
    assert!(
        (w.x + e.x).abs() < 1e-5 && (w.y - e.y).abs() < 1e-5,
        "{w} {e}"
    );
    let (wl, el) = (centroid(&scene, "west_lamp"), centroid(&scene, "east_lamp"));
    assert!((wl.x + el.x).abs() < 1e-5 && el.x > e.x, "{wl} {el}");
    // Windings are restored: both closed piers face outward.
    assert!(signed_volume(&scene, "west_pier") > 0.);
    assert!(signed_volume(&scene, "east_pier") > 0.);
    let twin = doc.world_transform("east_lamp").unwrap();
    assert!(twin.determinant() < 0.);
    assert_eq!(doc.template_of("east_lamp").as_deref(), Some("west_lamp"));
    // One control drives both sides.
    let spread = doc.affected_by("spread").unwrap();
    assert_eq!(
        spread,
        BTreeSet::from(["west_pier", "west_lamp", "east_pier", "east_lamp"].map(String::from))
    );
}

#[test]
fn repetitions_nest_follow_paths_and_combine_with_mirrors() {
    let doc = document(json!({
        "version":3,"id":"vine","name":"Vine","brief":"",
        "parameters":{
            "vines":{"value":2,"unit":"count","min":1,"max":4,"description":"Vines per side."},
            "leaves":{"value":3,"unit":"count","min":2,"max":12,"description":"Leaves per vine."}
        },
        "parts":[
            {"id":"west_trellis","name":"West trellis","position":[-1,0,0],
             "mirror":{"rename":{"from":"west","to":"east"}}},
            {"id":"west_vine","name":"West vine","parent":"west_trellis","position":["=0.3 * j",0,0],
             "repeat":{"count":"$vines","index":"j"}},
            {"id":"west_leaf","name":"West leaf","parent":"west_vine",
             "shape":{"kind":"gem","radius":"=0.03 + 0.01 * k","depth":0.01},
             "repeat":{"count":"$leaves","index":"k","along":{"kind":"path","spacing":"ends",
                "points":[[0,0,0],[0,1,0],["=0.2 + 0.1 * j",1.5,0]]}}}
        ]
    }));
    let scene = doc.compile().unwrap();
    let ids: BTreeSet<&str> = scene.parts.iter().map(|p| p.id.as_str()).collect();
    assert!(ids.contains("west_leaf_1_2") && ids.contains("east_leaf_0_0"));
    assert_eq!(ids.len(), 2 + 2 * 2 + 2 * 2 * 3);
    // Ends spacing: the first leaf at the start of the path, the last at its end.
    let start = centroid(&scene, "west_leaf_0_0");
    assert!((start - Vec3::new(-1., 0., 0.)).length() < 0.02, "{start}");
    let end = centroid(&scene, "west_leaf_1_2");
    assert!(
        (end - Vec3::new(-1. + 0.3 + 0.3, 1.5, 0.)).length() < 0.03,
        "{end}"
    );
    let mirrored = centroid(&scene, "east_leaf_1_2");
    assert!((mirrored.x + end.x).abs() < 1e-4, "{mirrored} {end}");
    // Counts reach every generated leaf.
    let leaves = doc.affected_by("leaves").unwrap();
    assert_eq!(leaves.len(), 12);
    assert!(leaves.iter().all(|id| id.contains("_leaf_")));
    assert_eq!(doc.affected_by("vines").unwrap().len(), 16);
}

#[test]
fn generated_parts_can_carry_their_own_children() {
    let mut value = arch(json!(5));
    value["parts"].as_array_mut().unwrap().push(
        json!({"id":"keystone_plaque","name":"Keystone plaque","parent":"stone_2",
            "position":[0,0.15,0.22],"shape":{"kind":"gem","radius":0.05,"depth":0.02}}),
    );
    let scene = document(value).compile().unwrap();
    let plaque = scene
        .parts
        .iter()
        .find(|p| p.id == "keystone_plaque")
        .unwrap();
    assert_eq!(plaque.parent.as_deref(), Some("stone_2"));
    // A parent that is neither declared nor generated is reported.
    let mut missing = arch(json!(2));
    missing["parts"][2]["parent"] = json!("stone_9");
    let error = document(missing).compile().unwrap_err();
    assert_eq!(error.code, ErrorCode::NotFound);
}

#[test]
fn invalid_repetitions_and_mirrors_fail_with_a_target() {
    // A mirrored ID must contain the renamed text.
    let unrenamed = document(json!({
        "version":3,"id":"pair","name":"Pair","brief":"",
        "parts":[{"id":"west_post","name":"Post","mirror":{"rename":{"from":"west","to":"east"}}},
                 {"id":"cap","name":"Cap","parent":"west_post"}]
    }));
    let error = unrenamed.compile().unwrap_err();
    assert_eq!(error.target.as_deref(), Some("cap"));
    // An index cannot hide a control.
    let mut shadow = arch(json!(3));
    shadow["parts"][1]["repeat"]["index"] = json!("radius");
    let error = document(shadow).compile().unwrap_err();
    assert_eq!(error.code, ErrorCode::InvalidDocument);
    // A generated ID cannot collide with a declared one.
    let mut collide = arch(json!(3));
    collide["parts"]
        .as_array_mut()
        .unwrap()
        .push(json!({"id":"stone_1","name":"Loose stone"}));
    assert!(
        document(collide)
            .compile()
            .unwrap_err()
            .message
            .contains("duplicate id stone_1")
    );
    // The scene part limit holds across nested repetitions.
    let mut huge = arch(json!(200));
    huge["parts"][2]["repeat"] = json!({"count":200,"index":"k"});
    let error = document(huge).compile().unwrap_err();
    assert_eq!(error.code, ErrorCode::LimitExceeded);
    // Version 3 features need version 3.
    let mut old = arch(json!(3));
    old["version"] = json!(2);
    let error = document(old).compile().unwrap_err();
    assert_eq!(error.code, ErrorCode::InvalidDocument);
    assert!(error.hint.unwrap().contains("\"version\":3"));
}

#[test]
fn older_documents_keep_their_exact_form_and_upgrade_explicitly() {
    let text = std::fs::read_to_string("../../examples/portal.json").unwrap();
    let doc: Document = serde_json::from_str(&text).unwrap();
    assert_eq!(doc.required_version(), 2);
    let again: Value = serde_json::to_value(&doc).unwrap();
    assert!(
        again["parts"]
            .as_array()
            .unwrap()
            .iter()
            .all(|p| p.get("repeat").is_none())
    );
    let mut project = Project::new(doc).unwrap();
    let count = change(
        json!({"op":"define","key":"courses","value":3,"unit":"count",
        "min":1,"max":6,"description":"Courses of stone."}),
    );
    let error = project
        .commit(0, "count", std::slice::from_ref(&count))
        .unwrap_err();
    assert!(error.hint.unwrap().contains("upgrade"));
    project
        .commit(
            0,
            "upgrade",
            &[change(json!({"op":"upgrade","version":3})), count],
        )
        .unwrap();
    assert_eq!(project.document().version, 3);
}

#[test]
fn sweeps_follow_arc_paths_and_counts_reach_shapes() {
    let doc = document(json!({
        "version":3,"id":"ring","name":"Ring","brief":"",
        "parameters":{
            "radius":{"value":1.2,"unit":"m","min":0.5,"max":2,"description":"Radius of the bead."},
            "rays":{"value":12,"unit":"count","min":3,"max":24,"description":"Rays of the star."}
        },
        "parts":[
            {"id":"bead","name":"Bead","shape":{"kind":"sweep","radius":0.02,
                "path":{"arc":{"radius":"$radius","start":0,"end":180,"segments":36,"center":[0,0,0.1]}}}},
            {"id":"loop","name":"Loop","shape":{"kind":"sweep","radius":0.02,"closed":true,
                "path":{"arc":{"radii":[0.5,1],"start":0,"end":360,"segments":48}}}},
            {"id":"star","name":"Star","shape":{"kind":"radial","count":"$rays",
                "motif":{"kind":"gem","radius":0.05,"depth":0.02},"offset":[0.4,0,0]}}
        ]
    }));
    assert_eq!(doc.required_version(), 3);
    let scene = doc.compile().unwrap();
    let mesh = |id: &str| {
        scene
            .parts
            .iter()
            .find(|p| p.id == id)
            .unwrap()
            .mesh
            .clone()
            .unwrap()
    };
    let bead = mesh("bead");
    let xs = bead.positions.iter().map(|p| p[0]);
    let (lo, hi) = xs.fold((f32::MAX, f32::MIN), |(l, h), x| (l.min(x), h.max(x)));
    assert!(
        (hi - 1.22).abs() < 0.01 && (lo + 1.22).abs() < 0.01,
        "{lo} {hi}"
    );
    assert!(bead.positions.iter().all(|p| p[1] >= -0.021));
    // The ellipse spans its two radii; a full turn closes without a repeated point.
    let ys = mesh("loop")
        .positions
        .iter()
        .map(|p| p[1])
        .fold(f32::MIN, f32::max);
    assert!((ys - 1.02).abs() < 0.01, "{ys}");
    // A counted control sets the number of copies inside a shape.
    let gems = mesh("star").indices.len();
    let mut more = doc.clone();
    more.set_value("rays", 24.).unwrap();
    let doubled = more.compile().unwrap();
    let star = doubled
        .parts
        .iter()
        .find(|p| p.id == "star")
        .unwrap()
        .mesh
        .clone()
        .unwrap();
    assert_eq!(star.indices.len(), 2 * gems);
    // An arc needs one radius form and distinct angles.
    for bad in [
        json!({"radius":1,"radii":[1,2],"start":0,"end":90}),
        json!({"radius":1,"start":5,"end":5}),
    ] {
        let mut broken = doc.clone();
        broken.parts[0].shape = Some(json!({"kind":"sweep","radius":0.02,"path":{"arc":bad}}));
        assert!(broken.compile().is_err());
    }
}

#[test]
fn a_side_variable_lets_mirrored_twins_shift_the_same_way() {
    let doc = document(json!({
        "version":3,"id":"towers","name":"Towers","brief":"",
        "parameters":{"stagger":{"value":0.4,"unit":"m","min":0,"max":1,"description":"Eastward shift of both towers."}},
        "parts":[
            {"id":"west_tower","name":"West tower","position":["=-2 + s * stagger",0,0],
             "shape":{"kind":"gem","radius":0.2,"depth":0.2},
             "mirror":{"rename":{"from":"west","to":"east"},"side":"s"}}
        ]
    }));
    let scene = doc.compile().unwrap();
    let (w, e) = (
        centroid(&scene, "west_tower"),
        centroid(&scene, "east_tower"),
    );
    // Both sit 0.4 m east of their symmetric places.
    assert!((w.x + 1.6).abs() < 1e-4, "{w}");
    assert!((e.x - 2.4).abs() < 1e-4, "{e}");
    // The side name follows the rules of an index.
    let mut clash = doc.clone();
    clash.parts[0].mirror.as_mut().unwrap().side = Some("stagger".into());
    assert_eq!(
        clash.compile().unwrap_err().code,
        ErrorCode::InvalidDocument
    );
}
