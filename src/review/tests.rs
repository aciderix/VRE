use super::*;
use vre_core::Project;

fn fixture() -> Document {
    serde_json::from_value(json!({
        "version":1,"id":"panel","name":"Panel","brief":"Open frame",
        "parameters":{"width":1.0},
        "recipes":{"block":{"parameters":{},"shape":{"kind":"extrude",
            "profile":[[-0.5,-0.5],[0.5,-0.5],[0.5,0.5],[-0.5,0.5]],"depth":1.0}}},
        "parts":[
            {"id":"plate","name":"Main body","shape":{"recipe":"block"},"scale":["$width",1,1]},
            {"id":"inside","name":"Inner core","shape":{"recipe":"block"},
                "position":[0,0,0.25],"scale":[0.5,0.5,0.5]},
            {"id":"speck","name":"Fine mark","shape":{"recipe":"block"},
                "position":[0.6,0.3,0.5],"scale":[0.02,0.02,0.02]},
            {"id":"sheet","name":"Unsealed triangle","shape":{"kind":"surface",
                "positions":[[0,0,1.1],[0.25,0,1.1],[0,0.1,1.1]],"indices":[[0,1,2]]}}
        ]
    }))
    .unwrap()
}

#[test]
fn critique_separates_occlusion_size_topology_and_artist_judgment() {
    let report = critique(&fixture()).unwrap();
    let technical = &report["technical"]["findings"];
    assert_eq!(technical.as_array().unwrap().len(), 1);
    assert_eq!(technical[0]["id"], "sheet");
    assert_eq!(technical[0]["evidence"]["boundary_edges"], 3);
    let visual = &report["visibility"]["findings"];
    assert_eq!(visual[0]["id"], "inside");
    assert_eq!(visual[0]["kind"], "unseen");
    assert_eq!(visual[0]["visible_pixels"], json!([0, 0, 0, 0]));
    assert_eq!(visual[1]["id"], "speck");
    assert_eq!(visual[1]["kind"], "small_projection");
    assert_eq!(report["human_review"]["status"], "pending");
}

#[test]
fn repeated_thin_fragments_still_have_no_interior_support() {
    let mut samples = vec![EMPTY; SIZE * SIZE];
    let color = [1, 2, 3];
    for y in (1..SIZE).step_by(2) {
        samples[SIZE * y..SIZE * (y + 1)].fill(color);
    }
    let (visible, core) = coverage(&samples)[&color];
    assert_eq!(core, 0);
    assert_eq!(issue(visible, core).unwrap().0, "thin_projection");
}

#[test]
fn compare_branches_preserves_input_order_and_replays_a_selection() {
    let doc = fixture();
    let search = serde_json::from_value(json!({"variants":[
        {"width":1},{"width":-2},{"width":0.65},{"width":0.65},{"unknown":1}
    ]}))
    .unwrap();
    let report = explore(&doc, &search).unwrap();
    assert_eq!(report, explore(&doc, &search).unwrap());
    assert_eq!(report["valid_count"], 3);
    assert_eq!(doc, fixture());
    let variants = &report["variants"];
    assert_eq!(
        variants[0]["compared_to_base"],
        json!({"silhouette_pixels":0,"component_swap_pixels":0})
    );
    assert!(
        variants[1]["error"]["message"]
            .as_str()
            .unwrap()
            .contains("scale")
    );
    assert_eq!(variants[1]["error"]["code"], "out_of_range");
    assert!(
        variants[4]["error"]["message"]
            .as_str()
            .unwrap()
            .contains("unknown")
    );
    assert_eq!(variants[4]["error"]["code"], "not_found");
    assert!(
        variants[2]["compared_to_base"]["silhouette_pixels"]
            .as_u64()
            .unwrap()
            > 1000
    );
    assert_eq!(
        variants[2]["nearest_variant"],
        json!({"index":3,"different_pixels":0})
    );
    let mut project = Project::new(doc).unwrap();
    let changes: Vec<Change> = serde_json::from_value(variants[2]["changes"].clone()).unwrap();
    project.commit(0, "narrow panel", &changes).unwrap();
    assert_eq!(project.document().parameters["width"].value, 0.65);
    project.undo().unwrap();
    assert_eq!(project.document(), &fixture());
}

#[test]
fn rejects_empty_and_unbounded_requests() {
    let doc = fixture();
    for variants in [
        vec![],
        vec![BTreeMap::new()],
        vec![doc.values().unwrap(); 9],
    ] {
        assert!(explore(&fixture(), &Search { variants }).is_err());
    }
}

#[test]
fn relic_search_moves_both_the_outline_and_inner_parts() {
    let doc: Document = serde_json::from_str(include_str!("../../examples/relic.json")).unwrap();
    let search: Search = serde_json::from_str(include_str!("../../examples/search.json")).unwrap();
    let result = explore(&doc, &search).unwrap();
    assert_eq!(result["valid_count"], search.variants.len());
    let changes = &result["variants"][0]["compared_to_base"];
    for field in ["silhouette_pixels", "component_swap_pixels"] {
        assert!(changes[field].as_u64().unwrap() > 0)
    }
}

#[test]
fn targeted_edit_exposes_bezel_and_preserves_outer_assembly() {
    let source = crate::relic().unwrap();
    // The relic's stone was measured and reduced; restore the earlier, oversized
    // stone that hid its gold setting to reproduce the review finding.
    let oversized = source
        .preview(&[Change::Set {
            key: "jewel".into(),
            value: 0.021,
        }])
        .unwrap();
    let search: Search = serde_json::from_str(include_str!("../../examples/search.json")).unwrap();
    let changes: Vec<_> = search.variants[2]
        .iter()
        .map(|(key, &value)| Change::Set {
            key: key.clone(),
            value,
        })
        .collect();
    let proposed = source.preview(&changes).unwrap();
    let diff = crate::diff(&oversized.compile().unwrap(), &proposed.compile().unwrap());
    assert_eq!(diff["changed"], json!(["star"]));
    let bezel_flagged = |doc: &Document| {
        critique(doc).unwrap()["visibility"]["findings"]
            .as_array()
            .unwrap()
            .iter()
            .any(|issue| issue["id"] == "bezel")
    };
    assert!(bezel_flagged(&oversized));
    assert!(!bezel_flagged(&proposed));
    assert!(!bezel_flagged(source.document()));
}
