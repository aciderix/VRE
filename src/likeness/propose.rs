//! Turn confirmed part corrections into one revision-bound edit that an
//! agent can preview, measure again and apply.
use crate::Edit;
use glam::Vec3;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use vre_core::{Change, Node, Project, Scene};

/// A measured world-axis move of one scene part.
pub(crate) struct PartMove {
    pub part: usize,
    pub move_m: [Option<f64>; 3],
    /// Two or more views agree on the move.
    pub confirmed: bool,
    /// At least one view fits clearly better shifted than in place.
    pub significant: bool,
    pub impact: f64,
}

/// A world move per axis; `None` where no view constrains it.
type Move = [Option<f64>; 3];

/// A node to move: its ID, the parts measured under it, the move and the
/// disagreement it removes.
struct Selected<'a> {
    id: &'a str,
    parts: Vec<usize>,
    shift: Move,
    impact: f64,
}

/// Moves in one proposal.
const MAX_MOVES: usize = 8;
/// A larger declaration is moved directly rather than copied into the edit.
const MAX_NODE_BYTES: usize = 4096;

/// Group confirmed moves by the declared node that should move, convert
/// each into its parent's axes and check the edit against the project.
///
/// All expanded meshes in a group must independently support its move.
/// Unknown or unselected neighbours veto it. Prefer the deepest group
/// covering the same set. Other confirmed leaves can move alone. Moves shorter than
/// `min_m` are not proposed. `budget` bounds the edit's size in bytes.
pub(crate) fn propose(
    project: &Project,
    scene: &Scene,
    moves: &[PartMove],
    agree_m: f64,
    min_m: f64,
    budget: usize,
) -> Value {
    let doc = project.document();
    let declared: HashMap<&str, &Node> = doc.parts.iter().map(|n| (n.id.as_str(), n)).collect();
    let parent: HashMap<&str, Option<&str>> = scene
        .parts
        .iter()
        .map(|p| (p.id.as_str(), p.parent.as_deref()))
        .collect();
    let confirmed: Vec<&PartMove> = moves
        .iter()
        .filter(|m| m.confirmed && m.significant)
        .collect();
    let by_index: HashMap<_, _> = confirmed.iter().map(|&m| (m.part, m)).collect();
    // Count *all* geometry below a node, including the node's own mesh.
    // A selected subset is evidence, never authority to drag its siblings.
    let mut members: BTreeMap<&str, Vec<&PartMove>> = BTreeMap::new();
    let mut meshes: HashMap<&str, usize> = HashMap::new();
    for (index, part) in scene
        .parts
        .iter()
        .enumerate()
        .filter(|(_, p)| p.mesh.is_some())
    {
        let mut at = Some(part.id.as_str());
        while let Some(id) = at {
            *meshes.entry(id).or_default() += 1;
            if declared.contains_key(id)
                && let Some(&m) = by_index.get(&index)
            {
                members.entry(id).or_default().push(m);
            }
            at = parent.get(id).copied().flatten();
        }
    }
    let depth = |id: &str| {
        let mut n = 0;
        let mut at = parent.get(id).copied().flatten();
        while let Some(ancestor) = at {
            n += 1;
            at = parent.get(ancestor).copied().flatten();
        }
        n
    };
    let agree = |group: &[&PartMove]| -> Option<Move> {
        let mut out = [None; 3];
        for (axis, slot) in out.iter_mut().enumerate() {
            let values: Vec<f64> = group.iter().filter_map(|m| m.move_m[axis]).collect();
            if values.is_empty() {
                continue;
            }
            let mean = values.iter().sum::<f64>() / values.len() as f64;
            if values.iter().any(|v| (v - mean).abs() > agree_m) {
                return None;
            }
            *slot = Some(mean);
        }
        Some(out)
    };
    let mut groups: Vec<(&str, Vec<&PartMove>, Move)> = members
        .into_iter()
        .filter(|(id, g)| g.len() >= 2 && g.len() == meshes[id])
        .filter_map(|(id, g)| agree(&g).map(|m| (id, g, m)))
        .collect();
    // The widest agreeing group wins over the groups inside it.
    groups.sort_by_key(|(id, g, _)| std::cmp::Reverse((g.len(), depth(id))));
    let mut assigned = BTreeSet::new();
    let mut selected: Vec<Selected> = Vec::new();
    for (id, group, shift) in groups {
        if group.iter().any(|p| assigned.contains(&p.part)) {
            continue;
        }
        assigned.extend(group.iter().map(|p| p.part));
        selected.push(Selected {
            id,
            parts: group.iter().map(|p| p.part).collect(),
            shift,
            impact: group.iter().map(|p| p.impact).sum(),
        });
    }
    for m in &confirmed {
        if !assigned.contains(&m.part) {
            selected.push(Selected {
                id: scene.parts[m.part].id.as_str(),
                parts: vec![m.part],
                shift: m.move_m,
                impact: m.impact,
            });
        }
    }
    selected.sort_by(|a, b| b.impact.total_cmp(&a.impact));

    let mut changes = Vec::new();
    let mut rows = Vec::new();
    let mut skipped: Vec<Value> = Vec::new();
    let mut allowed = BTreeSet::new();
    let mut used = 0;
    let round = |v: f64| (v * 1e6).round() / 1e6;
    for Selected {
        id,
        parts,
        shift: m,
        ..
    } in selected
    {
        let length = m.iter().flatten().map(|v| v * v).sum::<f64>().sqrt();
        if length < min_m {
            continue;
        }
        let names: Vec<&str> = parts.iter().map(|&i| scene.parts[i].id.as_str()).collect();
        let mut skip =
            |reason: String| skipped.push(json!({"node": id, "parts": names, "reason": reason}));
        if changes.len() >= MAX_MOVES {
            skip("beyond the first 8 moves: apply these, then compare again".into());
            continue;
        }
        if parts.len() != meshes[id] {
            skip("the move would also affect unconfirmed descendants".into());
            continue;
        }
        let Some(node) = declared.get(id) else {
            skip("generated by a repeat or mirror: move its template".into());
            continue;
        };
        if node.repeat.is_some() || node.mirror.is_some() {
            skip("moving it would also move its generated copies".into());
            continue;
        }
        if !node.position.iter().all(Value::is_number) {
            skip("its position uses expressions: change the controls behind them".into());
            continue;
        }
        let world = Vec3::new(
            m[0].unwrap_or(0.) as f32,
            m[1].unwrap_or(0.) as f32,
            m[2].unwrap_or(0.) as f32,
        );
        let local = match &node.parent {
            None => world,
            Some(p) => match doc.world_transform(p) {
                Ok(frame) => frame.inverse().transform_vector3(world),
                Err(e) => {
                    skip(format!(
                        "its parent's transform is unavailable: {}",
                        e.message
                    ));
                    continue;
                }
            },
        };
        let mut moved = (*node).clone();
        for i in 0..3 {
            let old = node.position[i].as_f64().unwrap_or(0.);
            moved.position[i] = json!(round(old + f64::from(local[i])));
        }
        let change = Change::Put {
            part: Box::new(moved),
        };
        let bytes = serde_json::to_vec(&change).map_or(usize::MAX, |b| b.len());
        if bytes > MAX_NODE_BYTES {
            skip("its declaration exceeds 4 KiB: move it directly".into());
            continue;
        }
        if used + bytes > budget {
            skip("the edit would exceed this detail's size: ask for full detail".into());
            continue;
        }
        used += bytes;
        allowed.extend(names.iter().copied());
        rows.push(json!({
            "node": id,
            "parts": names,
            "group": parts.len() > 1 || node.shape.is_none(),
            "move_m": m.map(|v| v.map(round)),
            "local_move_m": local.to_array().map(|v| round(f64::from(v))),
            "unobserved_axes": (0..3).filter(|&i| m[i].is_none()).map(|i| ["x", "y", "z"][i]).collect::<Vec<_>>(),
        }));
        changes.push(change);
    }
    let skipped_count = skipped.len();
    skipped.truncate(if budget <= 8 * 1024 { 4 } else { usize::MAX });
    if changes.is_empty() {
        return json!({"edit": null, "moves": rows, "skipped": skipped, "skipped_count": skipped_count,
            "note": "no confirmed correction above the tolerance can be applied as a move"});
    }
    let edit = Edit {
        revision: project.revision(),
        label: format!("Move {} parts toward the reference views", changes.len()),
        changes,
    };
    match edit.preview(project) {
        Ok(preview) => {
            // Expansion, expressions or future constraints can introduce
            // dependencies outside the hierarchy. Check the actual result.
            let by_id: HashMap<_, _> = preview.parts.iter().map(|p| (p.id.as_str(), p)).collect();
            if by_id.len() != scene.parts.len()
                || scene.parts.iter().any(|p| {
                    let key = p.id.as_str();
                    by_id
                        .get(key)
                        .is_none_or(|after| !allowed.contains(key) && *after != p)
                })
            {
                return json!({"edit": null, "moves": [], "skipped": skipped, "skipped_count": skipped_count,
                    "note": "compiled preview changes geometry outside the confirmed selection"});
            }
            json!({"edit": edit, "moves": rows, "skipped": skipped, "skipped_count": skipped_count,
            "note": "Preview it with compare_views and keep it only if the score improves. Run assembly on the preview: a part moved alone can leave its neighbours."})
        }
        Err(e) => {
            json!({"edit": null, "moves": rows, "skipped": skipped, "skipped_count": skipped_count, "error": e})
        }
    }
}
