//! Prepare exactly the bytes to be delivered. Every report refers to their
//! digest. Geometry checks run before any destination is opened.
use super::{Bounds, Layout, Profile, encode, import::reopen, layout};
use crate::{Edit, assembly, clearance, render};
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::{Value, json};
use vre_core::{Axis, Camera, Error, Project, Requirement, Result, Scene, view::Mode};

#[derive(Debug, Default, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Request {
    #[serde(default)]
    pub profile: Profile,
    #[serde(default)]
    pub preview: Option<Edit>,
    /// Optional side-by-side beauty proof with a grain difference panel.
    #[serde(default)]
    pub proof_camera: Option<Camera>,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Export {
    pub revision: u64,
    #[serde(default)]
    pub profile: Profile,
}

pub struct Package {
    pub report: Value,
    pub proof: Option<Vec<u8>>,
    bytes: Vec<u8>,
    failed: Vec<String>,
}

impl Package {
    /// Consume an approved package without re-evaluating the asset.
    pub fn into_export(self) -> Result<(Value, Vec<u8>)> {
        if let Some(first) = self.failed.first() {
            return Err(Error::precondition("delivery requirements not met")
                .with_target(first)
                .with_details(json!({"blocked":self.failed}))
                .with_hint("inspect delivery with the same profile to see measured values"));
        }
        Ok((self.report, self.bytes))
    }
}

struct Measurements<'a> {
    scene: &'a Scene,
    layout: Layout,
    assembly: Option<Value>,
    bytes: usize,
    profile: Profile,
}

impl Measurements<'_> {
    fn extent(&self, part: Option<&str>) -> Result<glam::DVec3> {
        let bounds = self
            .layout
            .bounds
            .iter()
            .zip(&self.scene.parts)
            .filter(|(_, p)| part.is_none_or(|id| p.id == id))
            .filter_map(|(bounds, _)| *bounds)
            .reduce(Bounds::union)
            .ok_or_else(|| Error::precondition("no geometry to measure"))?;
        Ok(bounds.max - bounds.min)
    }

    fn check(&self, check: &Requirement) -> Result<(&'static str, Value)> {
        let status = |ok| if ok { "pass" } else { "fail" };
        match check {
            Requirement::Extent {
                part,
                axis,
                min_m,
                max_m,
            } => {
                let size = self.extent(part.as_deref())?;
                let meters = match axis {
                    Axis::X => size.x,
                    Axis::Y => size.y,
                    Axis::Z => size.z,
                };
                Ok((status(meters >= *min_m && meters <= *max_m), json!(meters)))
            }
            Requirement::Gap { a, b, min_m } => {
                let result = clearance::measure(
                    self.scene,
                    &clearance::Clearance {
                        a: a.clone(),
                        b: b.clone(),
                        tolerance_m: *min_m,
                    },
                )?;
                let meters = result["distance_m"]
                    .as_f64()
                    .ok_or_else(|| Error::internal("missing gap"))?;
                Ok((status(meters >= *min_m), json!(meters)))
            }
            Requirement::Triangles { max } => Ok((
                status(self.layout.triangles <= *max as usize),
                json!(self.layout.triangles),
            )),
            Requirement::Bytes { max } => {
                Ok((status(self.bytes <= *max as usize), json!(self.bytes)))
            }
            Requirement::UvAtlas {} => {
                Ok((status(self.profile == Profile::Atlas), json!(self.profile)))
            }
            Requirement::Joints {} | Requirement::Floating { .. } => {
                let graph = self
                    .assembly
                    .as_ref()
                    .ok_or_else(|| Error::internal("missing assembly"))?;
                Ok(graph_check(graph, check))
            }
        }
    }
}

fn graph_check(graph: &Value, rule: &Requirement) -> (&'static str, Value) {
    if let Requirement::Floating { max } = rule {
        let n = &graph["floating"]["unexplained_parts"];
        // A missing contact could still connect an apparently floating group.
        let status =
            if graph["work"]["limit_reached"] != false || graph["contacts"]["undetermined"] != 0 {
                "undetermined"
            } else if n.as_u64().is_some_and(|n| n <= u64::from(*max)) {
                "pass"
            } else {
                "fail"
            };
        return (status, n.clone());
    }
    let joints = &graph["relations"];
    let status = if joints["failed"] != 0 || joints["declared"] == 0 {
        "fail"
    } else if joints["undetermined"] != 0 {
        "undetermined"
    } else {
        "pass"
    };
    (
        status,
        json!({"declared":joints["declared"],"met":joints["met"],"undetermined":joints["undetermined"]}),
    )
}

/// Render only the effect of removing VRE grain at a fixed camera. Identical
/// lighting in both views makes the residual independent of viewer defaults.
fn proof(native: &Scene, restored: &mut Scene, camera: &Camera) -> Result<(Value, Vec<u8>)> {
    if camera.width > 1024 || camera.height > 1024 {
        return Err(
            Error::range("proof panels must be at most 1024 by 1024").with_target("proof_camera")
        );
    }
    let frame = render::render(
        native,
        &Camera {
            mode: Mode::Beauty,
            ..camera.clone()
        },
    )?;
    let fixed = frame.fixed_camera();
    let rgba = frame.rgba;
    for part in &mut restored.parts {
        part.material.grain = 0.;
    }
    let other = render::render(restored, &fixed)?;
    let stride = camera.width as usize * 4;
    let mut sheet = Vec::with_capacity(rgba.len() * 3);
    let mut changed = 0usize;
    for (a, b) in rgba
        .chunks_exact(stride)
        .zip(other.rgba.chunks_exact(stride))
    {
        sheet.extend_from_slice(a);
        sheet.extend_from_slice(b);
        for (x, y) in a.as_chunks::<4>().0.iter().zip(b.as_chunks::<4>().0) {
            changed += usize::from(x[..3] != y[..3]);
            for i in 0..3 {
                sheet.push(x[i].abs_diff(y[i]).saturating_mul(8));
            }
            sheet.push(255);
        }
    }
    let png = render::png_rgba(camera.width * 3, camera.height, &sheet)?;
    Ok((
        json!({"camera":fixed,"panels":["VRE beauty","reopened GLB without procedural grain","absolute RGB difference x8"],
        "changed_pixels":changed,"same_vre_lighting":true}),
        png,
    ))
}

/// Prepare an in-memory archive, verify the round trip, and evaluate the
/// selected revision's brief. No project or export file is modified.
pub fn prepare(project: &Project, request: &Request) -> Result<Package> {
    let (doc, scene) = if let Some(edit) = &request.preview {
        project.check(edit.revision, &edit.label)?;
        project.evaluate(&edit.changes)?
    } else {
        (project.document().clone(), project.scene()?)
    };
    let (bytes, vertices) = encode(&scene, request.profile)?;
    let (_, mut restored) = reopen(&bytes)?;
    if restored.id != scene.id || restored.name != scene.name || restored.parts != scene.parts {
        return Err(Error::integrity("GLB round trip changed scene components"));
    }
    let mut checked = vec![
        "mesh_layout",
        "material_ranges",
        "static_glb_reopen",
        "component_equality",
        "byte_reencoding",
    ];
    let mut omitted = vec![
        "external_gltf_validator",
        "external_viewer",
        "artistic_fidelity",
        "structural_stability",
        "solid_containment",
    ];
    let mut checks = serde_json::Map::new();
    let mut failed = Vec::new();
    let mut brief = Value::Null;
    let needs_graph = doc.requirements.as_ref().is_some_and(|r| {
        r.checks
            .values()
            .any(|c| matches!(c, Requirement::Joints {} | Requirement::Floating { .. }))
    });
    let graph = if needs_graph {
        checked.push("assembly");
        Some(assembly::analyze(&scene, &assembly::Query::default())?)
    } else {
        omitted.push("assembly");
        None
    };
    let measurements = Measurements {
        scene: &scene,
        layout: layout(&scene)?,
        assembly: graph,
        bytes: bytes.len(),
        profile: request.profile,
    };
    if let Some(req) = &doc.requirements {
        brief = json!({"intent":req.intent,"viewing_distances_m":req.viewing_distances_m,"exclusions":req.exclusions});
        for (name, rule) in &req.checks {
            let item = match measurements.check(rule) {
                Ok((status, actual)) => {
                    if status != "pass" {
                        failed.push(name.clone());
                    }
                    json!({"rule":rule,"status":status,"actual":actual})
                }
                Err(e) if e.code == vre_core::ErrorCode::LimitExceeded => {
                    failed.push(name.clone());
                    json!({"rule":rule,"status":"undetermined","reason":"limit_exceeded"})
                }
                Err(e) => return Err(e),
            };
            checks.insert(name.clone(), item);
        }
    } else {
        omitted.push("brief_requirements");
    }
    let (image_info, image) = if let Some(camera) = &request.proof_camera {
        let (info, image) = proof(&scene, &mut restored, camera)?;
        checked.push("grain_proof");
        (info, Some(image))
    } else {
        omitted.push("grain_proof");
        (Value::Null, None)
    };
    let report = json!({
        "asset":scene.id, "revision":project.revision(), "preview":request.preview.is_some(),
        "status":if failed.is_empty() {"ready"} else {"blocked"},
        "profile":request.profile,"sha256":crate::reference::sha256(&bytes),"bytes":bytes.len(),
        "units":"m","up":"+Y","size_m":measurements.extent(None)?.to_array(),
        "triangles":measurements.layout.triangles,"vertices":vertices,
        "parts":scene.parts.len(),"uv_atlas":request.profile==Profile::Atlas,
        "brief":brief,"checks":checks,"blocked":failed,"performed":checked,"not_performed":omitted,
        "grain_parts":scene.parts.iter().filter(|p| p.mesh.is_some() && p.material.grain>0.).count(),
        "proof":image_info,
        "assumptions":["Static world-space geometry. Controls, delivery brief and history stay in the project.",
        "VRE grain is stored as metadata. Lighting and procedural grain need viewer support.",
        "Viewing distances and exclusions guide manual review. Gap uses unsigned surface distance."],
    });
    Ok(Package {
        report,
        proof: image,
        bytes,
        failed,
    })
}

#[test]
fn uncertain_contacts_never_certify_the_brief() {
    let graph = json!({"work":{"limit_reached":false},"contacts":{"undetermined":1},
        "floating":{"unexplained_parts":1},
        "relations":{"declared":1,"met":0,"failed":0,"undetermined":1}});
    for rule in [Requirement::Floating { max: 1 }, Requirement::Joints {}] {
        assert_eq!(graph_check(&graph, &rule).0, "undetermined");
    }
}
