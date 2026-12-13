//! Which parts each control drives, read from the declarations without
//! compiling geometry.
//!
//! A part depends on a control when its position, rotation, scale, shape,
//! recipe arguments or modifiers refer to it, or when one of its ancestors
//! does, because a parent's transform moves its descendants. Recipe bodies
//! refer only to their own local parameters, so a call depends on the
//! document controls named in its arguments.
use crate::{Document, Error, Node, Result};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

/// Collect the controls named by `"$key"` strings and `{"param": key}` objects.
pub(crate) fn collect(value: &Value, out: &mut BTreeSet<String>) {
    match value {
        Value::String(text) => {
            if let Some(key) = text.strip_prefix('$') {
                out.insert(key.to_owned());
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

/// Controls named directly by one node.
pub(crate) fn node_references(node: &Node) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    for field in [&node.position, &node.rotation, &node.scale] {
        field.iter().for_each(|v| collect(v, &mut out));
    }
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

impl Document {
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

    /// Parts that a change of `key` can move or reshape: the nodes that
    /// refer to it and their descendants. Fails with `not_found` for an
    /// unknown control.
    pub fn affected_by(&self, key: &str) -> Result<BTreeSet<String>> {
        if !self.parameters.contains_key(key) {
            return Err(Error::not_found("parameter", key));
        }
        let direct = self
            .parts
            .iter()
            .filter(|node| node_references(node).contains(key))
            .map(|node| node.id.clone())
            .collect();
        Ok(self.with_descendants(direct))
    }

    /// For every control, the parts it affects. Controls that affect
    /// nothing map to an empty set.
    pub fn dependencies(&self) -> BTreeMap<String, BTreeSet<String>> {
        let references = self.references();
        self.parameters
            .keys()
            .map(|key| {
                let direct = references
                    .iter()
                    .filter(|(_, keys)| keys.contains(key))
                    .map(|(id, _)| id.clone())
                    .collect();
                (key.clone(), self.with_descendants(direct))
            })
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
        assert_eq!(doc.affected_by("height").unwrap().len(), 2);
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
