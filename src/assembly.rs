//! Contact graph of a compiled assembly: which mesh parts touch or cross,
//! which stand on the ground, and which float with no chain of contacts down
//! to it. Check VCL 4 joint declarations against those measurements.
use crate::clearance::{self, Contact, Surface};
use crate::tools::query::{Detail, MAX_LIMIT, Page};
use glam::DVec3;
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use vre_core::{Control, Error, Relation, Result, Scene};

/// Check a project revision or the scene produced by an uncommitted edit.
#[derive(Clone, Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Request {
    #[serde(flatten)]
    pub query: Query,
    #[serde(default)]
    pub preview: Option<crate::Edit>,
}

impl Request {
    pub fn check(&self, project: &vre_core::Project) -> Result<Value> {
        self.check_with(project, &Control::new())
    }

    /// [`Request::check`] under a progress and cancellation control.
    pub fn check_with(&self, project: &vre_core::Project, control: &Control) -> Result<Value> {
        let scene = match &self.preview {
            Some(edit) => edit.preview(project)?,
            None => project.scene()?,
        };
        let mut report = analyze_with(&scene, &self.query, control)?;
        report["revision"] = json!(project.revision());
        report["preview"] = json!(self.preview.is_some());
        Ok(report)
    }
}

/// Arguments of `assembly`.
#[derive(Clone, Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Query {
    /// Two surfaces closer than this distance in metres touch. From 0 to
    /// 0.05. Default 0.002.
    #[serde(default = "tolerance")]
    #[schemars(range(min = 0.0, max = 0.05))]
    pub tolerance_m: f64,
    /// `summary`: totals, the largest floating groups and the first
    /// crossings. `parts`: a page of mesh parts with their contacts. `full`:
    /// every part, contact and group.
    #[serde(default)]
    pub detail: Detail,
    /// First mesh part of a `parts` page, from zero.
    #[serde(default)]
    pub offset: usize,
    /// Mesh parts per page, 1..=200. Default 25, under 16 KiB on the
    /// largest example.
    #[serde(default = "twenty_five")]
    pub limit: usize,
}

impl Default for Query {
    fn default() -> Self {
        Self {
            tolerance_m: tolerance(),
            detail: Detail::Summary,
            offset: 0,
            limit: twenty_five(),
        }
    }
}

fn tolerance() -> f64 {
    0.002
}

fn twenty_five() -> usize {
    25
}

/// Groups, crossings and IDs shown in a summary.
const SAMPLE: usize = 8;
/// Contact IDs listed per part and kind in `parts` detail.
const PER_PART: usize = 8;
/// Triangle pairs tested across one analysis. Pairs beyond it stay
/// undetermined.
const WORK: usize = 40_000_000;
/// Nearest candidates measured exactly for each floating group.
const NEAREST: usize = 4;

struct Node {
    part: usize,
    surface: Surface,
    lo: DVec3,
    hi: DVec3,
}

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Touch,
    Crossing,
    Undetermined,
}

impl Kind {
    fn name(self) -> &'static str {
        match self {
            Kind::Touch => "touch",
            Kind::Crossing => "crossing",
            Kind::Undetermined => "undetermined",
        }
    }
}

struct Link {
    a: usize,
    b: usize,
    kind: Kind,
    point: Option<DVec3>,
}

fn box_gap(a: &Node, b: &Node) -> f64 {
    (a.lo.max(b.lo) - a.hi.min(b.hi)).max(DVec3::ZERO).length()
}

fn root(parent: &mut [usize], mut i: usize) -> usize {
    while parent[i] != i {
        parent[i] = parent[parent[i]];
        i = parent[i];
    }
    i
}

/// Measure one requested joint separately from the graph tolerance.
/// The same traversal budget covers the graph and the declared joints.
fn check_joint(
    relation: &Relation,
    source: &Node,
    target: &Node,
    work: &mut usize,
) -> (&'static str, &'static str, Option<DVec3>) {
    let (tolerance, support) = match *relation {
        Relation::RestsOn { tolerance_m, .. } => (tolerance_m, true),
        Relation::AttachedTo { tolerance_m, .. } => (tolerance_m, false),
        Relation::InsetInto { .. } => (0., false),
        Relation::Free {} => unreachable!("checked on the component"),
    };
    let (contact, tested) = clearance::contact(
        &source.surface,
        &target.surface,
        tolerance,
        support,
        WORK.saturating_sub(*work),
    );
    *work += tested;
    match contact {
        Contact::Clear if support => ("failed", "no_vertical_support", None),
        Contact::Clear => ("failed", "separated", None),
        Contact::Crossing(p) => ("met", "crossing", Some(p)),
        Contact::Touch(p) if matches!(relation, Relation::InsetInto { .. }) => {
            ("failed", "touch_only", Some(p))
        }
        Contact::Touch(p) if support => ("met", "supported", Some(p)),
        Contact::Touch(p) => ("met", "touch", Some(p)),
        Contact::Undetermined(p) => ("undetermined", "work_limit", p),
    }
}

type Issues<'a> = BTreeMap<(&'a str, Option<&'a str>), &'static str>;

fn joint_report<'a>(scene: &'a Scene, graph: &mut Graph, full: bool) -> (Value, Issues<'a>) {
    let Graph {
        nodes,
        links,
        anchored,
        component,
        work,
        ..
    } = graph;
    let mut issues = Issues::new();
    // A missing contact witness cannot establish that a component is free
    // if unresolved pairs could connect it to ground.
    let mut possible = component.clone();
    for link in links.iter().filter(|l| l.kind == Kind::Undetermined) {
        let (a, b) = (root(&mut possible, link.a), root(&mut possible, link.b));
        possible[a.max(b)] = a.min(b);
    }
    let possible_ground: BTreeSet<_> = (0..nodes.len())
        .filter(|&i| anchored[i])
        .map(|i| root(&mut possible, i))
        .collect();
    let part = |i: usize| &scene.parts[nodes[i].part];
    let index: BTreeMap<_, _> = (0..nodes.len()).map(|i| (part(i).id.as_str(), i)).collect();
    let mut declared = BTreeSet::new();
    let (mut met, mut failed, mut undetermined) = (0, 0, 0);
    let mut by_role = BTreeMap::new();
    let mut findings = Vec::new();
    let mut checks = Vec::new();
    for source in &scene.parts {
        for relation in &source.relations {
            let from = index.get(source.id.as_str()).copied();
            let to = relation.target().and_then(|id| index.get(id)).copied();
            let (status, evidence, point) = match (from, to) {
                (Some(a), Some(b)) => {
                    declared.insert((a.min(b), a.max(b)));
                    check_joint(relation, &nodes[a], &nodes[b], work)
                }
                (Some(a), None) if matches!(relation, Relation::Free {}) => {
                    if anchored[component[a]] {
                        ("failed", "anchored", None)
                    } else if possible_ground.contains(&root(&mut possible, a)) {
                        ("undetermined", "uncertain_path", None)
                    } else {
                        ("met", "floating", None)
                    }
                }
                _ => ("undetermined", "missing_surface", None),
            };
            if status != "met" {
                issues.insert((source.id.as_str(), relation.target()), status);
            }
            if let Some(role) = source.role.as_deref() {
                let counts = by_role.entry(role).or_insert([0usize; 3]);
                counts[match status {
                    "met" => 0,
                    "failed" => 1,
                    _ => 2,
                }] += 1;
            }
            match status {
                "met" => met += 1,
                "failed" => failed += 1,
                _ => undetermined += 1,
            }
            if full || (status != "met" && findings.len() < SAMPLE) {
                let mut item = json!({"part":source.id, "relation":relation, "status":status,
                    "evidence":evidence,"point_m":point.map(|p| p.to_array())});
                if let Some(role) = &source.role {
                    item["role"] = json!(role);
                }
                if matches!(relation, Relation::RestsOn { .. })
                    && let (Some(a), Some(b)) = (from, to)
                {
                    item["vertical_gap_m"] = json!(nodes[a].lo.y - nodes[b].hi.y);
                }
                if status != "met" {
                    findings.push(item.clone());
                }
                if full {
                    checks.push(item);
                }
            }
        }
    }

    // Only flag unlisted pairs incident to a part whose intent is known.
    // These are inspection leads, not proof of an invalid construction.
    let mut unexpected = 0;
    for link in links {
        let (a, b) = (link.a, link.b);
        if link.kind == Kind::Crossing
            && !declared.contains(&(a, b))
            && (!part(a).relations.is_empty() || !part(b).relations.is_empty())
        {
            unexpected += 1;
            if full || findings.len() < SAMPLE {
                findings.push(
                    json!({"a":part(a).id, "b":part(b).id, "status":"undeclared_crossing",
                    "point_m":link.point.map(|p| p.to_array())}),
                );
            }
        }
    }
    let mut report = json!({"declared": met + failed + undetermined, "met":met, "failed":failed,
        "undetermined":undetermined, "undeclared_crossings":unexpected, "findings":findings});
    report["role_count"] = json!(by_role.len());
    report["by_role"] = json!(by_role.iter().take(if full { by_role.len() } else { SAMPLE })
        .map(|(role, [met, failed, undetermined])| json!({"role":role,"met":met,"failed":failed,"undetermined":undetermined})).collect::<Vec<_>>());
    if full {
        report["checks"] = Value::Array(checks);
    }
    (report, issues)
}

struct Graph {
    nodes: Vec<Node>,
    links: Vec<Link>,
    ground: Option<f64>,
    grounded: Vec<bool>,
    anchored: Vec<bool>,
    component: Vec<usize>,
    work: usize,
    skipped: usize,
    candidates: usize,
}

fn measure(scene: &Scene, tolerance: f64) -> Graph {
    match measure_with(scene, tolerance, &Control::new()) {
        Ok(graph) => graph,
        Err(_) => unreachable!("a control nobody holds is never cancelled"),
    }
}

fn measure_with(scene: &Scene, tolerance: f64, control: &Control) -> Result<Graph> {
    let mut skipped = 0;
    let nodes: Vec<Node> = scene
        .parts
        .iter()
        .enumerate()
        .filter_map(|(part, p)| {
            let surface = Surface::new(p.mesh.as_ref()?);
            skipped += surface.skipped;
            let (lo, hi) = surface.bounds();
            (!surface.is_empty()).then_some(Node {
                part,
                surface,
                lo,
                hi,
            })
        })
        .collect();
    let n = nodes.len();
    let ground = nodes.iter().map(|node| node.lo.y).reduce(f64::min);

    // Sweep along X: a pair is a candidate when its boxes are within the
    // tolerance, then its surfaces decide.
    let mut order: Vec<usize> = (0..n).collect();
    order.sort_by(|&a, &b| nodes[a].lo.x.total_cmp(&nodes[b].lo.x).then(a.cmp(&b)));
    let mut links = Vec::new();
    let mut candidates = 0;
    let mut work = 0;
    for (k, &i) in order.iter().enumerate() {
        for &j in &order[k + 1..] {
            if nodes[j].lo.x > nodes[i].hi.x + tolerance {
                break;
            }
            if box_gap(&nodes[i], &nodes[j]) > tolerance {
                continue;
            }
            candidates += 1;
            if candidates % 64 == 0 {
                control.step("contact pairs", candidates as u64, None)?;
            }
            let (a, b) = (i.min(j), i.max(j));
            let (contact, tested) = if work < WORK {
                clearance::contact(
                    &nodes[a].surface,
                    &nodes[b].surface,
                    tolerance,
                    false,
                    WORK - work,
                )
            } else {
                (Contact::Undetermined(None), 0)
            };
            work += tested;
            let (kind, point) = match contact {
                Contact::Clear => continue,
                Contact::Touch(p) => (Kind::Touch, Some(p)),
                Contact::Crossing(p) => (Kind::Crossing, Some(p)),
                Contact::Undetermined(p) => (Kind::Undetermined, p),
            };
            links.push(Link { a, b, kind, point });
        }
    }
    links.sort_by_key(|link| (link.a, link.b));

    // An undetermined pair joins only when a point within the tolerance
    // was found before the limit.
    let mut parent: Vec<usize> = (0..n).collect();
    for link in &links {
        if link.kind != Kind::Undetermined || link.point.is_some() {
            let (ra, rb) = (root(&mut parent, link.a), root(&mut parent, link.b));
            parent[ra.max(rb)] = ra.min(rb);
        }
    }
    let component: Vec<usize> = (0..n).map(|i| root(&mut parent, i)).collect();
    let grounded: Vec<bool> = nodes
        .iter()
        .map(|node| ground.is_some_and(|y| node.lo.y <= y + tolerance))
        .collect();
    let mut anchored = vec![false; n];
    for i in 0..n {
        if grounded[i] {
            anchored[component[i]] = true;
        }
    }
    Ok(Graph {
        nodes,
        links,
        ground,
        grounded,
        anchored,
        component,
        work,
        skipped,
        candidates,
    })
}

/// Preserve each existing contract through artistic repair. Compare by
/// resolved endpoint, so fixing one failure cannot hide a new one.
pub(crate) fn regressions(before: &Scene, after: &Scene) -> Vec<Value> {
    let mut problems = Vec::new();
    let mut note = |id: &str, target: Option<&str>, reason: &str| {
        if problems.len() < SAMPLE {
            problems.push(json!({"part":id,"target":target,"reason":reason}));
        }
    };
    let parts: BTreeMap<_, _> = after.parts.iter().map(|p| (&p.id, p)).collect();
    for part in &before.parts {
        for relation in &part.relations {
            if !parts
                .get(&part.id)
                .is_some_and(|p| p.relations.contains(relation))
            {
                note(&part.id, relation.target(), "joint_changed_or_removed");
            }
        }
    }
    if after.parts.iter().any(|p| !p.relations.is_empty()) {
        let (_, issues) = joint_report(after, &mut measure(after, tolerance()), false);
        if !issues.is_empty() {
            let (_, baseline) = joint_report(before, &mut measure(before, tolerance()), false);
            for ((id, target), status) in issues {
                if status == "undetermined" || baseline.get(&(id, target)) != Some(&"failed") {
                    note(id, target, status);
                }
            }
        }
    }
    problems
}

/// Measure the contact graph of `scene` and report it at the requested
/// detail. Never changes the project.
pub fn analyze(scene: &Scene, query: &Query) -> Result<Value> {
    analyze_with(scene, query, &Control::new())
}

/// [`analyze`], reporting contact pairs to `control` and stopping between
/// pairs once it is cancelled.
pub fn analyze_with(scene: &Scene, query: &Query, control: &Control) -> Result<Value> {
    let tolerance = query.tolerance_m;
    if !(0.0..=0.05).contains(&tolerance) {
        return Err(Error::range("tolerance_m must be from 0 to 0.05 m").with_target("tolerance_m"));
    }
    if !(1..=MAX_LIMIT).contains(&query.limit) {
        return Err(Error::range(format!("limit must be 1..={MAX_LIMIT}")).with_target("limit"));
    }
    let mut graph = measure_with(scene, tolerance, control)?;
    let full = query.detail == Detail::Full;
    let (relations, _) = joint_report(scene, &mut graph, full);
    let Graph {
        nodes,
        links,
        ground,
        grounded,
        anchored,
        component,
        work,
        skipped,
        candidates,
    } = graph;
    let n = nodes.len();
    let id = |i: usize| scene.parts[nodes[i].part].id.as_str();
    let mut roots: Vec<usize> = component.clone();
    roots.sort_unstable();
    roots.dedup();
    let mut groups: Vec<Vec<usize>> = roots
        .iter()
        .filter(|&&r| !anchored[r])
        .map(|&r| (0..n).filter(|&i| component[i] == r).collect())
        .collect();
    groups.sort_by(|a, b| b.len().cmp(&a.len()).then(a[0].cmp(&b[0])));
    let floating: usize = groups.iter().map(Vec::len).sum();

    let intended = |group: &[usize]| {
        group.iter().any(|&i| {
            scene.parts[nodes[i].part]
                .relations
                .iter()
                .any(|r| matches!(r, Relation::Free {}))
        })
    };
    let free_parts: usize = groups.iter().filter(|g| intended(g)).map(Vec::len).sum();
    let free_groups = groups.iter().filter(|g| intended(g)).count();
    // Preserve size order within each class, but show unresolved groups first.
    groups.sort_by_key(|g| intended(g));
    let nearest = |group: &[usize]| -> Value {
        let mut pairs: Vec<(f64, usize, usize)> = Vec::new();
        for &i in group {
            for j in (0..n).filter(|&j| component[j] != component[i]) {
                pairs.push((box_gap(&nodes[i], &nodes[j]), i, j));
            }
        }
        pairs.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)).then(a.2.cmp(&b.2)));
        pairs
            .iter()
            .take(NEAREST)
            .filter_map(|&(_, i, j)| {
                clearance::distance(&nodes[i].surface, &nodes[j].surface).map(|d| (d, i, j))
            })
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map_or(
                Value::Null,
                |(gap, i, j)| json!({"id": id(j), "from": id(i), "gap_m": gap}),
            )
    };
    let group_report = |group: &Vec<usize>| {
        let lo = group.iter().map(|&i| nodes[i].lo).reduce(DVec3::min);
        let hi = group.iter().map(|&i| nodes[i].hi).reduce(DVec3::max);
        let shown = if full { group.len() } else { SAMPLE };
        json!({
            "count": group.len(), "intended_free":intended(group),
            "parts": group.iter().take(shown).map(|&i| id(i)).collect::<Vec<_>>(),
            "bounds": {"min": lo.map(|v| v.to_array()), "max": hi.map(|v| v.to_array())},
            "nearest": nearest(group),
        })
    };
    let link_report = |link: &Link| {
        json!({
            "a": id(link.a), "b": id(link.b), "kind": link.kind.name(),
            "point_m": link.point.map(|v| v.to_array()),
        })
    };
    let count = |kind: Kind| links.iter().filter(|l| l.kind == kind).count();
    let sample = |kind: Kind| -> Vec<Value> {
        let selected = links.iter().filter(|l| l.kind == kind);
        if full {
            selected.map(link_report).collect()
        } else {
            selected.take(SAMPLE).map(link_report).collect()
        }
    };
    let shown_groups = if full { groups.len() } else { SAMPLE };
    let mut report = json!({
        "asset": scene.id,
        "tolerance_m": tolerance,
        "ground_y_m": ground,
        "mesh_parts": n,
        "grounded_parts": grounded.iter().filter(|&&g| g).count(),
        "contacts": {
            "candidates": candidates, "pairs": links.len(),
            "touch": count(Kind::Touch), "crossing": count(Kind::Crossing),
            "undetermined": count(Kind::Undetermined),
        },
        "components": {"count": roots.len(), "anchored": roots.len() - groups.len()},
        "relations":relations,
        "floating": {
            "intended_parts":free_parts, "intended_groups":free_groups,
            "unexplained_parts":floating - free_parts, "unexplained_groups":groups.len() - free_groups,
            "parts": floating, "groups": groups.len(),
            "largest": groups.iter().take(shown_groups).map(group_report).collect::<Vec<_>>(),
        },
        "crossings": sample(Kind::Crossing),
        "undetermined": sample(Kind::Undetermined),
        "skipped_triangles": skipped,
        "work": {"triangle_pairs": work, "limit_reached": work >= WORK},
        "limitations": [
            "The graph uses tolerance_m. Each declared joint has its own check. An undeclared crossing needs inspection.",
            "The ground is the lowest point of the assembly, with +Y up. A hanging or mounted asset reports its lowest parts as grounded.",
            "A crossing means an edge strictly pierces a face. A part wholly inside another has no contact and reports as floating.",
        ],
    });
    if query.detail != Detail::Summary {
        let mut touching: Vec<Vec<(usize, Kind)>> = vec![Vec::new(); n];
        for link in &links {
            touching[link.a].push((link.b, link.kind));
            touching[link.b].push((link.a, link.kind));
        }
        let items: Vec<Value> = (0..n)
            .map(|i| {
                let ids = |kind: Kind| -> Vec<&str> {
                    let list = touching[i].iter().filter(|(_, k)| *k == kind);
                    list.take(if full { usize::MAX } else { PER_PART })
                        .map(|&(j, _)| id(j))
                        .collect()
                };
                json!({
                    "id": id(i), "grounded": grounded[i], "anchored": anchored[component[i]],
                    "contacts": touching[i].len(), "touch": ids(Kind::Touch),
                    "crossing": ids(Kind::Crossing), "undetermined": ids(Kind::Undetermined),
                })
            })
            .collect();
        report["parts"] = if full {
            json!(items)
        } else {
            Page {
                offset: query.offset,
                limit: query.limit,
            }
            .apply(items)?
        };
    }
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;
    use vre_core::{Material, Mesh, Part};

    /// An axis-aligned box from `lo` to `hi`, outward windings.
    fn cube(id: &str, lo: [f32; 3], hi: [f32; 3]) -> Part {
        let [x0, y0, z0] = lo;
        let [x1, y1, z1] = hi;
        let positions = vec![
            [x0, y0, z0],
            [x1, y0, z0],
            [x1, y1, z0],
            [x0, y1, z0],
            [x0, y0, z1],
            [x1, y0, z1],
            [x1, y1, z1],
            [x0, y1, z1],
        ];
        let indices = vec![
            [0, 2, 1],
            [0, 3, 2],
            [4, 5, 6],
            [4, 6, 7],
            [0, 1, 5],
            [0, 5, 4],
            [3, 7, 6],
            [3, 6, 2],
            [0, 4, 7],
            [0, 7, 3],
            [1, 2, 6],
            [1, 6, 5],
        ];
        Part {
            relations: Vec::new(),
            role: None,
            provenance: None,
            id: id.into(),
            name: id.into(),
            parent: None,
            material: Material::default(),
            mesh: Some(Mesh { positions, indices }),
        }
    }

    fn scene(parts: Vec<Part>) -> Scene {
        Scene {
            id: "yard".into(),
            name: "Yard".into(),
            brief: String::new(),
            parts,
        }
    }

    #[test]
    fn floating_groups_are_found_and_crossings_told_from_touches() {
        let yard = scene(vec![
            cube("slab", [-2., 0., -2.], [2., 0.2, 2.]),
            // Planted on the slab: the faces only touch.
            cube("post", [-0.1, 0.2, -0.1], [0.1, 2.0, 0.1]),
            // Pierces the top of the post.
            cube("cap", [-0.3, 1.9, -0.3], [0.3, 2.1, 0.3]),
            // Hovers 3 cm above the cap: a floating pair with its gem.
            cube("lamp", [-0.2, 2.13, -0.2], [0.2, 2.4, 0.2]),
            cube("gem", [-0.05, 2.4, -0.05], [0.05, 2.5, 0.05]),
            // Fully inside the slab: no surface contact.
            cube("core", [-0.5, 0.04, -0.5], [0.5, 0.16, 0.5]),
        ]);
        let report = analyze(&yard, &Query::default()).unwrap();
        assert_eq!(report["mesh_parts"], 6);
        assert_eq!(report["ground_y_m"], 0.0);
        assert_eq!(report["grounded_parts"], 1);
        assert_eq!(report["contacts"]["touch"], 2, "{report}");
        assert_eq!(report["contacts"]["crossing"], 1, "{report}");
        assert_eq!(report["crossings"][0]["a"], "post");
        assert_eq!(report["crossings"][0]["b"], "cap");
        assert_eq!(report["components"]["count"], 3);
        assert_eq!(report["components"]["anchored"], 1);
        let floating = &report["floating"];
        assert_eq!(floating["parts"], 3);
        assert_eq!(floating["groups"], 2);
        let lamp = &floating["largest"][0];
        assert_eq!(lamp["parts"], json!(["lamp", "gem"]));
        assert_eq!(lamp["nearest"]["id"], "cap");
        assert_eq!(lamp["nearest"]["from"], "lamp");
        let gap = lamp["nearest"]["gap_m"].as_f64().unwrap();
        assert!((gap - 0.03).abs() < 1e-6, "{gap}");
        // The enclosed part is reported, as the limitations say.
        assert_eq!(floating["largest"][1]["parts"], json!(["core"]));
        // The widest tolerance closes both gaps.
        let wide = Query {
            tolerance_m: 0.05,
            ..Query::default()
        };
        let report = analyze(&yard, &wide).unwrap();
        assert_eq!(report["floating"]["parts"], 0, "{report}");
        assert_eq!(report["components"]["count"], 1);
    }

    #[test]
    fn pages_list_contacts_per_part_and_bad_arguments_name_their_field() {
        let yard = scene(vec![
            cube("slab", [-2., 0., -2.], [2., 0.2, 2.]),
            cube("post", [-0.1, 0.2, -0.1], [0.1, 2.0, 0.1]),
        ]);
        let query = Query {
            detail: Detail::Parts,
            limit: 1,
            ..Query::default()
        };
        let report = analyze(&yard, &query).unwrap();
        let page = &report["parts"];
        assert_eq!(page["total"], 2);
        assert_eq!(page["next_offset"], 1);
        assert_eq!(page["items"][0]["id"], "slab");
        assert_eq!(page["items"][0]["touch"], json!(["post"]));
        assert_eq!(page["items"][0]["grounded"], true);
        for (query, field) in [
            (
                Query {
                    tolerance_m: -0.001,
                    ..Query::default()
                },
                "tolerance_m",
            ),
            (
                Query {
                    tolerance_m: f64::NAN,
                    ..Query::default()
                },
                "tolerance_m",
            ),
            (
                Query {
                    limit: 0,
                    ..Query::default()
                },
                "limit",
            ),
        ] {
            let error = analyze(&yard, &query).unwrap_err();
            assert_eq!(error.code, vre_core::ErrorCode::OutOfRange);
            assert_eq!(error.target.as_deref(), Some(field));
        }
        let empty = analyze(&scene(vec![]), &Query::default()).unwrap();
        assert_eq!(empty["mesh_parts"], 0);
        assert_eq!(empty["ground_y_m"], Value::Null);
    }
    #[test]
    fn joint_tolerance_and_direction_are_independent_of_the_graph() {
        let floor = cube("floor", [0., 0., 0.], [1., 1., 1.]);
        let mut seat = cube("seat", [0., 1.003, 0.], [0.5, 2., 0.5]);
        let mut ledge = cube("ledge", [1.001, 1., 0.], [2., 2., 1.]);
        let mut low = cube("low", [0.6, 0.7, 0.6], [0.8, 1.1, 0.8]);
        let support = Relation::RestsOn {
            target: "floor".into(),
            tolerance_m: 0.004,
        };
        seat.relations.push(support.clone());
        ledge.relations.push(support.clone());
        low.relations.push(support);
        let mut yard = scene(vec![floor, seat, ledge, low]);
        let query = Query {
            detail: Detail::Full,
            ..Query::default()
        };
        let result = analyze(&yard, &query).unwrap();
        let checks = &result["relations"]["checks"];
        assert_eq!(checks[0]["evidence"], "supported", "{checks}");
        assert_eq!(checks[1]["evidence"], "no_vertical_support");
        assert_eq!(checks[2]["evidence"], "no_vertical_support");
        assert_eq!(result["relations"]["failed"], 2);
        yard.parts[1].relations = vec![Relation::AttachedTo {
            target: "floor".into(),
            tolerance_m: 0.001,
        }];
        yard.parts[2].relations = vec![Relation::AttachedTo {
            target: "floor".into(),
            tolerance_m: 0.002,
        }];
        yard.parts[3].relations = vec![Relation::InsetInto {
            target: "floor".into(),
        }];
        let result = analyze(
            &yard,
            &Query {
                tolerance_m: 0.05,
                ..query
            },
        )
        .unwrap();
        let checks = &result["relations"]["checks"];
        assert_eq!(checks[0]["status"], "failed", "{checks}");
        assert_eq!(checks[1]["status"], "met");
        assert_eq!(checks[2]["evidence"], "crossing");
    }

    #[test]
    fn a_free_marker_covers_its_component_but_detects_a_ground_connection() {
        let floor = cube("floor", [0., 0., 0.], [1., 1., 1.]);
        let mut air = cube("air", [0., 1.03, 0.], [0.5, 2., 0.5]);
        air.relations.push(Relation::Free {});
        let gem = cube("gem", [0.1, 1.8, 0.1], [0.2, 2.1, 0.2]);
        let yard = scene(vec![floor, air, gem]);
        let report = analyze(&yard, &Query::default()).unwrap();
        assert_eq!(report["floating"]["intended_parts"], 2);
        assert_eq!(report["floating"]["unexplained_groups"], 0);
        assert_eq!(report["relations"]["met"], 1);
        assert_eq!(report["relations"]["undeclared_crossings"], 1);
        let report = analyze(
            &yard,
            &Query {
                tolerance_m: 0.05,
                ..Query::default()
            },
        )
        .unwrap();
        assert_eq!(report["relations"]["failed"], 1);
        assert_eq!(report["relations"]["findings"][0]["evidence"], "anchored");
    }

    #[test]
    fn preview_measures_without_committing_and_checks_the_revision() {
        let project =
            vre_core::Project::from_bytes(include_bytes!("../tests/fixtures/assembly-vcl3.json"))
                .unwrap();
        let mut base = json!(project.document().parts[2]);
        base["relations"] = json!([{"kind":"rests_on","target":"floor"}]);
        base["position"][1] = json!(0.02);
        let mut request:Request = serde_json::from_value(json!({"preview":{
            "revision":0,"label":"raise the feet","changes":[{"op":"upgrade","version":4},{"op":"put","part":base}]
        }})).unwrap();
        let report = request.check(&project).unwrap();
        assert_eq!(report["relations"]["failed"], 4, "{report}");
        assert_eq!(project.document().version, 3);
        assert_eq!(project.revision(), 0);
        request.preview.as_mut().unwrap().revision = 1;
        assert!(request.check(&project).is_err());
        assert!(serde_json::from_value::<Request>(json!({"typo":1})).is_err());
    }
}
