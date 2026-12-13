//! Which parts each control drives, read from the declarations without
//! compiling geometry.
//!
//! A part depends on a control when its position, rotation, scale, shape,
//! recipe arguments or modifiers refer to it, directly or through derived
//! quantities, or when the transform of one of its ancestors does: a
//! parent's transform moves its descendants, but its shape does not.
//! Recipe bodies refer only to their own local parameters, so a call
//! depends on the document controls named in its arguments. A repetition's
//! count and curve decide which instances exist and where, so they act
//! like a transform. Results name scene parts, generated ones included.
use crate::expr::Expr;
use crate::{Document, Error, Node, Result};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

/// Collect the names read by `"$key"` strings, `"=expression"` strings and
/// `{"param": key}` objects. Malformed expressions are reported by the
/// compiler, not here.
pub(crate) fn collect(value: &Value, out: &mut BTreeSet<String>) {
    match value {
        Value::String(text) => {
            if let Some(key) = text.strip_prefix('$') {
                out.insert(key.to_owned());
            } else if let Some(expr) = text.strip_prefix('=')
                && let Ok(expr) = Expr::parse(expr)
            {
                expr.names(out);
            }
        }
        Value::Object(map) => {
            if let Some(Value::String(key)) = map.get("param") {
                out.insert(key.clone());
            }
            map.values().for_each(|v| collect(v, out));
        }
        Value::Array(items) => items.iter().for_each(|v| collect(v, out)),
        _ => {}
    }
}

/// Names read by a node's position, rotation and scale. Its descendants
/// inherit them.
fn transform_references(node: &Node) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    for field in [&node.position, &node.rotation, &node.scale] {
        field.iter().for_each(|v| collect(v, &mut out));
    }
    out
}

/// Names read by a node's repetition: its count and curve.
fn repeat_references(node: &Node) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    if let Some(repeat) = &node.repeat
        && let Ok(value) = serde_json::to_value(repeat)
    {
        collect(&value, &mut out);
    }
    out
}

/// Names that move a node and its descendants: its transform and repetition.
fn placement_references(node: &Node) -> BTreeSet<String> {
    let mut out = transform_references(node);
    out.extend(repeat_references(node));
    out
}

/// Names read by one node: its transform, repetition, shape, recipe
/// arguments and modifiers.
pub(crate) fn node_references(node: &Node) -> BTreeSet<String> {
    let mut out = placement_references(node);
    match &node.shape {
        // A recipe call reaches document controls only through its arguments.
        Some(shape) if shape.get("recipe").is_some() => {
            if let Some(args) = shape.get("args") {
                collect(args, &mut out);
            }
        }
        Some(shape) => collect(shape, &mut out),
        None => {}
    }
    if !node.modifiers.is_empty()
        && let Ok(modifiers) = serde_json::to_value(&node.modifiers)
    {
        collect(&modifiers, &mut out);
    }
    out
}

fn has_expression(value: &Value) -> bool {
    match value {
        Value::String(text) => text.starts_with('='),
        Value::Object(map) => map.values().any(has_expression),
        Value::Array(items) => items.iter().any(has_expression),
        _ => false,
    }
}

/// Whether any node, modifier or recipe uses an `=` expression.
pub(crate) fn uses_expressions(doc: &Document) -> bool {
    doc.parts.iter().any(|node| {
        [&node.position, &node.rotation, &node.scale]
            .iter()
            .any(|f| f.iter().any(has_expression))
            || node.shape.as_ref().is_some_and(has_expression)
            || serde_json::to_value(&node.modifiers).is_ok_and(|m| has_expression(&m))
    }) || doc.recipes.values().any(|r| has_expression(&r.shape))
}

impl Document {
    /// Derived quantities that read `key`, directly or through other
    /// derived quantities, in no particular order.
    pub fn derived_dependents(&self, key: &str) -> BTreeSet<String> {
        let reads: BTreeMap<&str, BTreeSet<String>> = self
            .derived
            .iter()
            .map(|(name, d)| {
                let mut names = BTreeSet::new();
                if let Ok(expr) = Expr::parse(&d.expr) {
                    expr.names(&mut names);
                }
                (name.as_str(), names)
            })
            .collect();
        let mut found = BTreeSet::new();
        let mut frontier = vec![key.to_owned()];
        while let Some(current) = frontier.pop() {
            for (name, names) in &reads {
                if names.contains(&current) && found.insert((*name).to_owned()) {
                    frontier.push((*name).to_owned());
                }
            }
        }
        found
    }

    /// Controls named directly by each node, keyed by node ID.
    pub fn references(&self) -> BTreeMap<String, BTreeSet<String>> {
        self.parts
            .iter()
            .map(|node| (node.id.clone(), node_references(node)))
            .collect()
    }

    /// `seeds` and all their descendants.
    fn with_descendants(&self, seeds: BTreeSet<String>) -> BTreeSet<String> {
        let mut children: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
        for node in &self.parts {
            if let Some(parent) = &node.parent {
                children.entry(parent).or_default().push(&node.id);
            }
        }
        let mut out = seeds;
        let mut pending: Vec<String> = out.iter().cloned().collect();
        while let Some(id) = pending.pop() {
            for child in children.get(id.as_str()).into_iter().flatten() {
                if out.insert((*child).to_owned()) {
                    pending.push((*child).to_owned());
                }
            }
        }
        out
    }

    fn affected(
        &self,
        key: &str,
        references: &BTreeMap<String, BTreeSet<String>>,
    ) -> BTreeSet<String> {
        let mut names = self.derived_dependents(key);
        names.insert(key.to_owned());
        let direct: BTreeSet<String> = references
            .iter()
            .filter(|(_, keys)| !keys.is_disjoint(&names))
            .map(|(id, _)| id.clone())
            .collect();
        // Only a transform or a repetition carries a change to the descendants.
        let moved: BTreeSet<String> = self
            .parts
            .iter()
            .filter(|node| !placement_references(node).is_disjoint(&names))
            .map(|node| node.id.clone())
            .collect();
        if !crate::instances::generates(self) {
            let mut out = self.with_descendants(moved);
            out.extend(direct);
            return out;
        }
        // Name the generated parts of each affected declaration.
        let Ok(values) = self.values() else {
            let mut out = self.with_descendants(moved);
            out.extend(direct);
            return out;
        };
        let Ok(instances) = self.instances(&values) else {
            let mut out = self.with_descendants(moved);
            out.extend(direct);
            return out;
        };
        let mut children: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
        for instance in &instances {
            if let Some(parent) = &instance.parent {
                children.entry(parent).or_default().push(&instance.id);
            }
        }
        let mut out: BTreeSet<String> = instances
            .iter()
            .filter(|i| moved.contains(&i.node.id))
            .map(|i| i.id.clone())
            .collect();
        let mut pending: Vec<String> = out.iter().cloned().collect();
        while let Some(id) = pending.pop() {
            for child in children.get(id.as_str()).into_iter().flatten() {
                if out.insert((*child).to_owned()) {
                    pending.push((*child).to_owned());
                }
            }
        }
        out.extend(
            instances
                .iter()
                .filter(|i| direct.contains(&i.node.id))
                .map(|i| i.id.clone()),
        );
        out
    }

    /// Parts that a change of `key` can move or reshape: the nodes that
    /// refer to it, directly or through derived quantities, and the
    /// descendants of those whose transform does. `key` may name a control
    /// or a derived quantity. Fails with `not_found` for an unknown name.
    pub fn affected_by(&self, key: &str) -> Result<BTreeSet<String>> {
        if !self.parameters.contains_key(key) && !self.derived.contains_key(key) {
            return Err(Error::not_found("parameter", key));
        }
        Ok(self.affected(key, &self.references()))
    }

    /// Declared nodes whose number of instances depends on `key`, directly
    /// or through derived quantities, and their declared descendants. A
    /// change of `key` can add or remove instances of these declarations,
    /// which [`Document::affected_by`] cannot name before they exist.
    pub fn counted_by(&self, key: &str) -> Result<BTreeSet<String>> {
        if !self.parameters.contains_key(key) && !self.derived.contains_key(key) {
            return Err(Error::not_found("parameter", key));
        }
        let mut names = self.derived_dependents(key);
        names.insert(key.to_owned());
        let counted: BTreeSet<String> = self
            .parts
            .iter()
            .filter(|node| {
                node.repeat.as_ref().is_some_and(|repeat| {
                    let mut read = BTreeSet::new();
                    collect(&repeat.count, &mut read);
                    !read.is_disjoint(&names)
                })
            })
            .map(|node| node.id.clone())
            .collect();
        Ok(self.with_descendants(counted))
    }

    /// For every control, the parts it affects. Controls that affect
    /// nothing map to an empty set.
    pub fn dependencies(&self) -> BTreeMap<String, BTreeSet<String>> {
        let references = self.references();
        self.parameters
            .keys()
            .map(|key| (key.clone(), self.affected(key, &references)))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn doc() -> Document {
        serde_json::from_value(json!({
            "version":1,"id":"lamp","name":"Lamp","brief":"",
            "parameters":{"height":0.3,"lean":5,"ring":0.01,"unused":1},
            "recipes":{"bead":{"parameters":{"r":0.01},"shape":{"kind":"gem","radius":"$r","depth":0.01}}},
            "parts":[
                {"id":"stand","name":"Stand","rotation":[0,0,"$lean"]},
                {"id":"pole","name":"Pole","parent":"stand","shape":{"kind":"sweep",
                    "path":[[0,0,0],[0,{"param":"height","scale":1},0]],"radius":0.01}},
                {"id":"cap","name":"Cap","parent":"pole","shape":{"recipe":"bead","args":{"r":"$ring"}}},
                {"id":"base","name":"Base","shape":{"kind":"gem","radius":0.05,"depth":0.02},
                    "modifiers":[{"kind":"taper","axis":"z","start":0,"end":0.02,"factor":{"param":"ring","scale":10}}]},
                {"id":"loose","name":"Loose","shape":{"recipe":"bead"}}
            ]
        }))
        .unwrap()
    }

    #[test]
    fn references_follow_fields_arguments_and_modifiers() {
        let refs = doc().references();
        assert_eq!(refs["stand"], BTreeSet::from(["lean".to_owned()]));
        assert_eq!(refs["pole"], BTreeSet::from(["height".to_owned()]));
        assert_eq!(refs["cap"], BTreeSet::from(["ring".to_owned()]));
        assert_eq!(refs["base"], BTreeSet::from(["ring".to_owned()]));
        // A recipe's own local parameters are not document controls.
        assert!(refs["loose"].is_empty());
    }

    #[test]
    fn a_parent_transform_drives_every_descendant() {
        let doc = doc();
        let lean = doc.affected_by("lean").unwrap();
        assert_eq!(
            lean,
            BTreeSet::from(["stand", "pole", "cap"].map(String::from))
        );
        // The pole's shape reads `height`; its child keeps its place.
        assert_eq!(
            doc.affected_by("height").unwrap(),
            BTreeSet::from(["pole".to_owned()])
        );
        let deps = doc.dependencies();
        assert!(deps["unused"].is_empty());
        assert_eq!(
            deps["ring"],
            BTreeSet::from(["cap", "base"].map(String::from))
        );
        assert_eq!(
            doc.affected_by("missing").unwrap_err().code,
            crate::ErrorCode::NotFound
        );
    }
}
