//! Bounded views of large reports. Each read tool answers with a compact
//! summary by default; per-part detail comes in pages, and the complete
//! report only when a caller asks for it explicitly.
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::{Map, Value, json};
use std::collections::{BTreeMap, BTreeSet};
use vre_core::{Error, Project, Result};

/// Largest page of items a caller may request.
pub const MAX_LIMIT: usize = 200;

/// How much of a report to return.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Detail {
    /// Totals, warnings and the most relevant items only.
    #[default]
    Summary,
    /// A page of per-part entries.
    Parts,
    /// The complete report. It can exceed 100,000 tokens on large scenes.
    Full,
}

fn default_limit() -> usize {
    50
}

fn part_limit() -> usize {
    25
}

/// A window over an ordered list.
#[derive(Clone, Copy, Debug)]
pub struct Page {
    pub offset: usize,
    pub limit: usize,
}

impl Default for Page {
    fn default() -> Self {
        Self {
            offset: 0,
            limit: default_limit(),
        }
    }
}

impl Page {
    fn check(self) -> Result<Self> {
        if !(1..=MAX_LIMIT).contains(&self.limit) {
            return Err(Error::range(format!("limit must be 1..={MAX_LIMIT}")));
        }
        Ok(self)
    }
    /// Cut `items` to the page and describe where the next page starts.
    pub fn apply(self, items: Vec<Value>) -> Result<Value> {
        let page = self.check()?;
        let total = items.len();
        let shown: Vec<_> = items
            .into_iter()
            .skip(page.offset)
            .take(page.limit)
            .collect();
        let end = page.offset.saturating_add(shown.len());
        Ok(json!({
            "items": shown, "offset": page.offset, "total": total,
            "next_offset": (end < total).then_some(end)
        }))
    }
}

/// Arguments of `inspect`.
#[derive(Clone, Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct InspectQuery {
    #[serde(default)]
    pub detail: Detail,
    /// Restrict per-part entries to these IDs and their descendants.
    #[serde(default)]
    pub parts: Vec<String>,
    /// First per-part entry to return, from zero.
    #[serde(default)]
    pub offset: usize,
    /// Number of per-part entries, 1..=200. Default 25, about 9 KiB.
    #[serde(default = "part_limit")]
    pub limit: usize,
}

/// Arguments of `critique`.
#[derive(Clone, Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CritiqueQuery {
    /// `summary` lists the first findings of each kind; `parts` pages through
    /// all findings; `full` returns the complete report.
    #[serde(default)]
    pub detail: Detail,
    /// First finding to return in `parts` detail, from zero.
    #[serde(default)]
    pub offset: usize,
    /// Number of findings per section in `parts` detail, 1..=200.
    #[serde(default = "default_limit")]
    pub limit: usize,
}

/// Arguments of `affects`.
#[derive(Clone, Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AffectsQuery {
    /// A control or a derived quantity.
    pub key: String,
    /// First affected part to return, from zero.
    #[serde(default)]
    pub offset: usize,
    /// Number of affected parts, 1..=200.
    #[serde(default = "default_limit")]
    pub limit: usize,
}

/// What changing `key` reaches: derived quantities that read it and the
/// parts that refer to it or to them, with their descendants.
pub fn affects(project: &Project, query: &AffectsQuery) -> Result<Value> {
    let doc = project.document();
    let parts = doc.affected_by(&query.key)?;
    let values = doc.values()?;
    // Scene order, generated parts included.
    let ordered: Vec<Value> = doc
        .instances(&values)?
        .iter()
        .filter(|i| parts.contains(&i.id))
        .map(|i| json!(i.id))
        .collect();
    let (kind, unit) = match doc.derived.get(&query.key) {
        Some(d) => ("derived", d.unit),
        None => ("control", doc.parameters[&query.key].unit),
    };
    let mut report = json!({
        "key": query.key, "kind": kind, "value": values.get(&query.key), "unit": unit,
        "derived": doc.derived_dependents(&query.key),
        "parts": Page { offset: query.offset, limit: query.limit }.apply(ordered)?,
    });
    let counted = doc.counted_by(&query.key)?;
    if !counted.is_empty() {
        // Declarations that can gain or lose instances: new parts appear under these IDs.
        report["repetitions"] = json!(counted.iter().take(50).collect::<Vec<_>>());
        report["repetitions_total"] = json!(counted.len());
    }
    Ok(report)
}

/// Arguments of `history`.
#[derive(Clone, Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct HistoryQuery {
    /// Number of most recent journal entries, 1..=256. Default 20.
    #[serde(default = "twenty")]
    pub limit: usize,
}

macro_rules! paged {
    ($($t:ty),*) => {$(
        impl $t {
            pub fn page(&self) -> Page {
                Page { offset: self.offset, limit: self.limit }
            }
        }
        impl Default for $t {
            fn default() -> Self {
                serde_json::from_value(json!({})).expect("all fields have defaults")
            }
        }
    )*};
}
paged!(InspectQuery, CritiqueQuery, SourceQuery);

fn twenty() -> usize {
    20
}

/// Arguments of `reviews`.
#[derive(Clone, Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ReviewsQuery {
    /// Return this stored review in full, with its fixed cameras, grades and
    /// located critiques, and the passes that answered it.
    #[serde(default)]
    pub number: Option<u64>,
    /// Number of latest reviews and passes to list, 1..=32. Default 8.
    #[serde(default = "eight")]
    pub limit: usize,
}

fn eight() -> usize {
    8
}

impl Default for ReviewsQuery {
    fn default() -> Self {
        Self {
            number: None,
            limit: eight(),
        }
    }
}

impl Default for HistoryQuery {
    fn default() -> Self {
        Self { limit: twenty() }
    }
}

/// Arguments of `source`.
#[derive(Clone, Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SourceQuery {
    /// Return the complete VCL declarations of these parts, up to 32.
    #[serde(default)]
    pub parts: Vec<String>,
    /// Return these material definitions, up to 64.
    #[serde(default)]
    pub materials: Vec<String>,
    /// Return these recipe definitions, up to 16.
    #[serde(default)]
    pub recipes: Vec<String>,
    /// First outline entry to return. The outline lists each node's ID, name,
    /// parent, material and shape kind.
    #[serde(default)]
    pub offset: usize,
    /// Number of outline entries, 1..=200.
    #[serde(default = "default_limit")]
    pub limit: usize,
}

/// Scene parts named in `wanted` and all their descendants.
fn scene_subtree(instances: &[vre_core::Instance], wanted: &[String]) -> Result<BTreeSet<String>> {
    let mut children: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for instance in instances {
        if let Some(parent) = &instance.parent {
            children.entry(parent).or_default().push(&instance.id);
        }
    }
    let mut keep = BTreeSet::new();
    let mut pending = Vec::new();
    for id in wanted {
        if !instances.iter().any(|i| &i.id == id) {
            return Err(Error::not_found("part", id));
        }
        pending.push(id.as_str());
    }
    while let Some(id) = pending.pop() {
        if keep.insert(id.to_owned()) {
            pending.extend(children.get(id).into_iter().flatten().copied());
        }
    }
    Ok(keep)
}

fn shape_kind(shape: &Option<Value>) -> Value {
    match shape {
        None => json!("group"),
        Some(s) if s.get("recipe").is_some() => {
            json!(format!("recipe:{}", s["recipe"].as_str().unwrap_or("?")))
        }
        Some(s) => s.get("kind").cloned().unwrap_or(Value::Null),
    }
}

/// Shape the geometry report of `delivery::inspect`.
pub fn inspect(project: &Project, report: Value, query: &InspectQuery) -> Result<Value> {
    let doc = project.document();
    let page = query.page().check()?;
    if query.detail == Detail::Full {
        let mut report = report;
        report["project"] = crate::summary(project);
        report["provenance"] = json!(doc.provenance);
        return Ok(report);
    }
    let Value::Object(mut report) = report else {
        return Err(Error::internal("inspection report is not an object"));
    };
    let parts = match report.remove("parts") {
        Some(Value::Array(parts)) => parts,
        _ => Vec::new(),
    };
    // Scene parts, generated ones included, with their materials.
    let instances = doc.instances(&doc.values()?)?;
    let material_of: BTreeMap<&str, Option<&str>> = instances
        .iter()
        .map(|i| (i.id.as_str(), i.material))
        .collect();
    let keep = if query.parts.is_empty() {
        None
    } else {
        Some(scene_subtree(&instances, &query.parts)?)
    };
    let mut out = Map::new();
    out.insert("project".into(), crate::summary(project));
    if query.detail == Detail::Parts {
        let entries: Vec<Value> = parts
            .into_iter()
            .filter(|p| {
                keep.as_ref()
                    .is_none_or(|k| p["id"].as_str().is_some_and(|id| k.contains(id)))
            })
            .map(|mut p| {
                // Name the material instead of repeating its definition.
                let id = p["id"].as_str().unwrap_or_default().to_owned();
                if let Value::Object(map) = &mut p {
                    map.remove("material");
                    map.insert(
                        "material".into(),
                        json!(material_of.get(id.as_str()).copied().flatten()),
                    );
                }
                p
            })
            .collect();
        out.insert("parts".into(), page.apply(entries)?);
        out.insert("units".into(), json!("m"));
        return Ok(Value::Object(out));
    }
    // Summary: totals, open or conflicting topology, an outline of the roots.
    for key in [
        "valid",
        "error",
        "id",
        "name",
        "units",
        "up",
        "part_count",
        "vertices",
        "triangles",
        "bounds",
        "contact_count",
        "limitations",
    ] {
        if let Some(v) = report.remove(key) {
            out.insert(key.into(), v);
        }
    }
    let contacts = match report.remove("contacts") {
        Some(Value::Array(c)) => c,
        _ => Vec::new(),
    };
    out.insert(
        "contacts_sample".into(),
        json!(contacts.iter().take(8).collect::<Vec<_>>()),
    );
    // Aggregate the same topology signals by authored role. The per-part
    // pages retain all IDs, evidence and resolved joints.
    let mut roles = BTreeMap::new();
    for p in &parts {
        if let Some(role) = p["role"].as_str() {
            let counts = roles.entry(role).or_insert((0usize, 0usize));
            counts.0 += 1;
            if ["boundary_edges", "winding_conflicts", "non_manifold_edges"]
                .iter()
                .any(|k| p["topology"][k].as_u64().unwrap_or(0) > 0)
            {
                counts.1 += 1;
            }
        }
    }
    out.insert("role_count".into(), json!(roles.len()));
    out.insert(
        "roles".into(),
        json!(roles.iter().take(8).map(|(role,(parts,flags))|
        json!({"role":role,"parts":parts,"topology_flags":flags})).collect::<Vec<_>>()),
    );
    let mut issues: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
    for p in &parts {
        let t = &p["topology"];
        let id = p["id"].as_str().unwrap_or_default();
        for (key, label) in [
            ("non_manifold_edges", "non_manifold"),
            ("winding_conflicts", "winding_conflict"),
            ("boundary_edges", "open_surface"),
        ] {
            if t[key].as_u64().unwrap_or(0) > 0 {
                *counts.entry(label).or_default() += 1;
                let list = issues.entry(label).or_default();
                if list.len() < 16 {
                    list.push(id);
                }
            }
        }
    }
    out.insert(
        "topology".into(),
        json!(
            counts
                .iter()
                .map(|(k, n)| (k.to_string(), json!({"parts": n, "examples": issues[k]})))
                .collect::<Map<_, _>>()
        ),
    );
    let triangles: BTreeMap<&str, u64> = parts
        .iter()
        .map(|p| {
            (
                p["id"].as_str().unwrap_or_default(),
                p["triangles"].as_u64().unwrap_or(0),
            )
        })
        .collect();
    let mut subtree_triangles: BTreeMap<&str, (u64, usize)> = BTreeMap::new();
    for node in &doc.parts {
        // Attribute every part to its root.
        let mut root = node;
        let mut guard = 0;
        while let Some(parent) = root.parent.as_deref() {
            match doc.parts.iter().find(|n| n.id == parent) {
                Some(next) if guard < doc.parts.len() => {
                    root = next;
                    guard += 1;
                }
                _ => break,
            }
        }
        let entry = subtree_triangles.entry(root.id.as_str()).or_default();
        entry.0 += triangles.get(node.id.as_str()).copied().unwrap_or(0);
        entry.1 += 1;
    }
    let roots: Vec<Value> = doc
        .parts
        .iter()
        .filter(|n| n.parent.is_none())
        .map(|n| {
            let (tris, nodes) = subtree_triangles.get(n.id.as_str()).copied().unwrap_or_default();
            json!({"id": n.id, "name": n.name, "kind": shape_kind(&n.shape), "nodes": nodes, "triangles": tris})
        })
        .collect();
    out.insert(
        "roots".into(),
        Page {
            offset: 0,
            limit: 64,
        }
        .apply(roots)?,
    );
    out.insert(
        "materials".into(),
        json!({"count": doc.materials.len(), "ids": doc.materials.keys().take(64).collect::<Vec<_>>()}),
    );
    out.insert(
        "provenance_kind".into(),
        doc.provenance
            .as_ref()
            .and_then(|p| p.get("kind"))
            .cloned()
            .unwrap_or(Value::Null),
    );
    out.insert(
        "more".into(),
        json!("Use detail \"parts\" with parts, offset and limit for per-part bounds, topology and materials, or detail \"full\" for everything."),
    );
    Ok(Value::Object(out))
}

/// Shape the report of `review::critique`.
pub fn critique(report: Value, query: &CritiqueQuery) -> Result<Value> {
    let page = query.page().check()?;
    if query.detail == Detail::Full {
        return Ok(report);
    }
    let mut report = report;
    for section in ["technical", "visibility"] {
        let findings = match report[section]["findings"].take() {
            Value::Array(f) => f,
            _ => Vec::new(),
        };
        let mut kinds: BTreeMap<String, usize> = BTreeMap::new();
        for f in &findings {
            *kinds
                .entry(f["kind"].as_str().unwrap_or("other").to_owned())
                .or_default() += 1;
        }
        let findings = if query.detail == Detail::Parts {
            page.apply(findings)?
        } else {
            // Summary: the first findings of each kind.
            let mut shown: BTreeMap<String, usize> = BTreeMap::new();
            let sample: Vec<Value> = findings
                .into_iter()
                .filter(|f| {
                    let n = shown
                        .entry(f["kind"].as_str().unwrap_or("other").to_owned())
                        .or_default();
                    *n += 1;
                    *n <= 4
                })
                .collect();
            json!({"sample": sample})
        };
        report[section]["findings"] = findings;
        report[section]["counts"] = json!(kinds);
    }
    report["more"] = json!(
        "Use detail \"parts\" with offset and limit to page through all findings, or detail \"full\"."
    );
    Ok(report)
}

/// Shape a render report: by default only the parts covering most pixels.
pub fn render(mut report: Value, detail: Detail) -> Value {
    if detail == Detail::Full {
        return report;
    }
    let parts = match report["parts"].take() {
        Value::Array(p) => p,
        _ => Vec::new(),
    };
    let mut visible: Vec<Value> = parts
        .into_iter()
        .filter(|p| p["visible_pixels"].as_u64().unwrap_or(0) > 0)
        .collect();
    let total = visible.len();
    visible.sort_by_key(|p| std::cmp::Reverse(p["visible_pixels"].as_u64().unwrap_or(0)));
    visible.truncate(24);
    report["parts"] = json!(visible);
    report["visible_part_count"] = json!(total);
    report["parts_truncated"] = json!(total > 24);
    report
}

/// The retained states and the latest journal entries.
pub fn history(project: &Project, query: &HistoryQuery) -> Result<Value> {
    if !(1..=256).contains(&query.limit) {
        return Err(Error::range("limit must be 1..=256"));
    }
    let journal = project.journal();
    let shown = &journal[journal.len().saturating_sub(query.limit)..];
    Ok(json!({
        "revision": project.revision(),
        "states": project.history().map(|(number, label, active)| {
            json!({"number":number,"label":label,"active":active})
        }).collect::<Vec<_>>(),
        "dropped_states": project.dropped_states(),
        "journal": shown,
        "journal_total": journal.len(),
        "dropped_events": project.dropped_events(),
    }))
}

/// Stored reviews, repair passes and the accepted baseline.
pub fn reviews(project: &Project, query: &ReviewsQuery) -> Result<Value> {
    if !(1..=32).contains(&query.limit) {
        return Err(Error::range("limit must be 1..=32").with_target("limit"));
    }
    let pass = |p: &vre_core::review::Pass| {
        json!({"number":p.number,"review":p.review,"feature":p.feature,"criterion":p.criterion,
            "hypothesis":p.hypothesis,"operations":p.operations,"base":p.base,
            "revision":p.revision,"failed":p.failed,"actor":p.actor,"time":p.time})
    };
    if let Some(number) = query.number {
        let review = project
            .reviews()
            .iter()
            .find(|r| r.number == number)
            .ok_or_else(|| Error::not_found("review", &number.to_string()))?;
        let passes: Vec<_> = project
            .passes()
            .iter()
            .filter(|p| p.review == number)
            .map(pass)
            .collect();
        return Ok(json!({"review": review, "passes": passes}));
    }
    let latest = |n: usize| n.saturating_sub(query.limit);
    let reviews: Vec<_> = project.reviews()[latest(project.reviews().len())..]
        .iter()
        .map(|r| {
            let blocked = r
                .features
                .iter()
                .flat_map(|f| {
                    vre_core::review::Criterion::ALL
                        .iter()
                        .filter(|&&c| f.shortfall(r.standard, c).is_some_and(|gap| gap > 0))
                })
                .count();
            json!({"number":r.number,"revision":r.revision,"reference_id":r.reference_id,
                "status":r.status,"verdict":r.comparison.verdict,"accepted":r.accepted,
                "blocked_cells":blocked,"unseen":r.unseen,
                "regressions":r.comparison.regressions.len(),
                "improvements":r.comparison.improvements.len(),
                "passes_allowed":r.passes,"actor":r.actor,"time":r.time})
        })
        .collect();
    let passes: Vec<_> = project.passes()[latest(project.passes().len())..]
        .iter()
        .map(pass)
        .collect();
    Ok(json!({
        "revision": project.revision(),
        "baseline": project.baseline().map(|b| json!({
            "review": b.review, "revision": b.revision,
            "current": b.document == *project.document()
        })),
        "budget": project.reviews().last().zip(project.pass_budget()).map(|(r, (used, allowed))| {
            json!({"review": r.number, "used": used, "allowed": allowed})
        }),
        "reviews": reviews,
        "reviews_total": project.reviews().len(),
        "dropped_reviews": project.dropped_reviews(),
        "passes": passes,
        "passes_total": project.passes().len(),
        "dropped_passes": project.dropped_passes(),
    }))
}

/// Selected VCL declarations and a page of the outline.
pub fn source(project: &Project, query: &SourceQuery) -> Result<Value> {
    let doc = project.document();
    if query.parts.len() > 32 || query.materials.len() > 64 || query.recipes.len() > 16 {
        return Err(Error::limit(
            "request at most 32 parts, 64 materials and 16 recipes",
        ));
    }
    let mut parts = Map::new();
    for id in &query.parts {
        let node = doc.parts.iter().find(|n| &n.id == id).ok_or_else(|| {
            let error = Error::not_found("part", id);
            match doc.template_of(id) {
                Some(template) => error.with_hint(format!(
                    "{id} is generated from {template} by a repeat or mirror; read and edit {template}"
                )),
                None => error,
            }
        })?;
        parts.insert(id.clone(), json!(node));
    }
    let mut materials = Map::new();
    for id in &query.materials {
        let material = doc
            .materials
            .get(id)
            .ok_or_else(|| Error::not_found("material", id))?;
        materials.insert(id.clone(), json!(material));
    }
    let mut recipes = Map::new();
    for id in &query.recipes {
        let recipe = doc
            .recipes
            .get(id)
            .ok_or_else(|| Error::not_found("recipe", id))?;
        recipes.insert(id.clone(), json!(recipe));
    }
    let outline: Vec<Value> = doc
        .parts
        .iter()
        .map(|n| json!({"id":n.id,"name":n.name,"parent":n.parent,"material":n.material,"shape":shape_kind(&n.shape)}))
        .collect();
    Ok(json!({
        "revision": project.revision(),
        "id": doc.id, "name": doc.name, "version": doc.version, "brief": doc.brief,
        "requirements":doc.requirements,
        "parameters": doc.parameters,
        "derived": doc.derived,
        "material_ids": doc.materials.keys().collect::<Vec<_>>(),
        "recipe_ids": doc.recipes.keys().collect::<Vec<_>>(),
        "outline": query.page().apply(outline)?,
        "parts": parts, "materials": materials, "recipes": recipes,
    }))
}
