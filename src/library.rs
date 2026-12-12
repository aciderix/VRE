//! Opt-in local memory. No file discovery or background collection.
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use vre_core::{Change, Document, Error, Recipe, Result};

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Library {
    version: u32,
    entries: Vec<Entry>,
}

impl Default for Library {
    fn default() -> Self {
        Self {
            version: 1,
            entries: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Recipe,
    Knowledge,
    Correction,
    Feedback,
    Style,
}

/// Explicit author input. The source should identify the author, version and evidence.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Card {
    pub id: String,
    pub kind: Kind,
    pub note: String,
    pub source: String,
    pub license: String,
    /// Optional component ID. Required for extracting an inline VCL shape as a recipe.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub part: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct Entry {
    project: String,
    card: Card,
    #[serde(skip_serializing_if = "Option::is_none")]
    recipe: Option<Recipe>,
}

fn valid_id(id: &str) -> bool {
    (1..=80).contains(&id.len())
        && id
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_'))
}

impl Entry {
    /// A file is either a reusable collection or one project's private notes.
    fn private_owner(&self) -> Option<&str> {
        match self.card.kind {
            Kind::Recipe | Kind::Knowledge => None,
            _ => Some(&self.project),
        }
    }

    fn validate(&self) -> Result<()> {
        let c = &self.card;
        if !valid_id(&self.project)
            || !valid_id(&c.id)
            || c.part.as_ref().is_some_and(|id| !valid_id(id))
        {
            return Err("invalid library project, card or component ID".into());
        }
        if [&c.source, &c.note, &c.license]
            .iter()
            .any(|s| s.trim().is_empty())
            || c.note.len() > 2048
            || c.source.len() > 512
            || c.license.len() > 128
        {
            return Err(
                "expected nonempty note, source and license within 2048, 512 and 128 bytes".into(),
            );
        }
        if (c.kind == Kind::Recipe) != self.recipe.is_some()
            || (c.kind == Kind::Recipe && c.part.is_none())
        {
            return Err("recipe entries require a part ID and recipe payload".into());
        }
        if serde_json::to_vec(self).map_err(|e| e.to_string())?.len() > 16384 {
            return Err(Error::limit("entry exceeds 16 KiB"));
        }
        Ok(())
    }

    fn changes(&self) -> Result<Vec<Change>> {
        let Some(recipe) = &self.recipe else {
            return Ok(Vec::new());
        };
        // Compile in isolation, including after loading an externally edited library.
        let id = &self.card.id;
        let probe: Document = serde_json::from_value(json!({
            "version":1,"id":"probe","name":"Probe","brief":"",
            "recipes":{(id):recipe},
            "parts":[{"id":"sample","name":"Sample","shape":{"recipe":id}}]
        }))
        .map_err(|e| e.to_string())?;
        probe.compile()?;
        Ok(vec![Change::Recipe {
            id: id.clone(),
            recipe: recipe.clone(),
        }])
    }
}

impl Library {
    fn validate(&self) -> Result<()> {
        if self.version != 1 || self.entries.len() > 256 {
            return Err("expected library v1 with at most 256 entries".into());
        }
        let mut ids = BTreeSet::new();
        for entry in &self.entries {
            entry.validate()?;
            if !ids.insert(&entry.card.id) {
                return Err(vre_core::Error::exists(format!(
                    "duplicate card ID {}",
                    entry.card.id
                ))
                .with_target(entry.card.id.clone()));
            }
            if entry.private_owner() != self.entries[0].private_owner() {
                return Err(vre_core::Error::precondition(
                    "keep private notes for each project in a separate library",
                ));
            }
        }
        Ok(())
    }
}

// Capture *only* control values used by the selected shape. The rest of the
// document, including its private brief and reconstruction evidence, stays local.
fn controls(value: &Value, doc: &Document, used: &mut BTreeMap<String, f32>) -> Result<()> {
    let key = value
        .as_str()
        .and_then(|s| s.strip_prefix('$'))
        .or_else(|| value.get("param").and_then(Value::as_str));
    if let Some(key) = key {
        let v = doc
            .parameters
            .get(key)
            .ok_or_else(|| vre_core::Error::not_found("parameter", key))?;
        used.insert(key.to_owned(), v.value);
    } else {
        match value {
            Value::Object(map) => {
                for v in map.values() {
                    controls(v, doc, used)?
                }
            }
            Value::Array(items) => {
                for v in items {
                    controls(v, doc, used)?
                }
            }
            _ => {}
        }
    }
    Ok(())
}

/// Append only after validating identity, scope, attribution and any recipe.
pub fn remember(doc: &Document, library: &mut Library, card: Card) -> Result<()> {
    let part = card
        .part
        .as_ref()
        .map(|id| {
            doc.parts
                .iter()
                .find(|p| &p.id == id)
                .ok_or_else(|| vre_core::Error::not_found("source part", id))
        })
        .transpose()?;
    let recipe = if card.kind == Kind::Recipe {
        let shape = part
            .and_then(|p| p.shape.as_ref())
            .filter(|s| s.get("kind").is_some())
            .ok_or("select a part with an inline shape")?;
        let mut parameters = BTreeMap::new();
        controls(shape, doc, &mut parameters)?;
        Some(Recipe {
            parameters,
            shape: shape.clone(),
        })
    } else {
        None
    };
    let entry = Entry {
        project: doc.id.clone(),
        card,
        recipe,
    };
    entry.validate()?;
    entry.changes()?;
    library.entries.push(entry);
    if let Err(e) = library.validate() {
        library.entries.pop();
        return Err(e);
    }
    Ok(())
}

/// Case-insensitive terms match across attribution, project, card and notes.
/// Never apply a recalled change without the receiving project's own preview.
pub fn recall(library: &Library, query: &str) -> Result<Value> {
    library.validate()?;
    if query.trim().is_empty() || query.len() > 128 {
        return Err("expected a 1..128 byte search query".into());
    }
    let lower = query.to_lowercase();
    let mut matches = Vec::new();
    let mut truncated = false;
    for entry in &library.entries {
        let card = &entry.card;
        let text = format!(
            "{} {} {:?} {} {} {} {}",
            entry.project,
            card.id,
            card.kind,
            card.part.as_deref().unwrap_or_default(),
            card.source,
            card.license,
            card.note
        )
        .to_lowercase();
        if lower.split_whitespace().all(|term| text.contains(term)) {
            if matches.len() == 8 {
                truncated = true;
                break;
            }
            matches.push(json!({"project":entry.project,"card":card,"changes":entry.changes()?}));
        }
    }
    Ok(json!({"matches":matches,"truncated":truncated}))
}

#[cfg(test)]
mod tests {
    use super::*;
    use vre_core::Project;

    fn recipe_card() -> Card {
        serde_json::from_value(json!({"kind":"recipe","id":"orbit","part":"descending",
            "source":"VRE relic example v1","license":"private","note":"Descending orbit in gold"}))
        .unwrap()
    }

    #[test]
    fn recipe_survives_transfer_and_keeps_only_referenced_controls() {
        let src = crate::relic().unwrap();
        let mut library = Library::default();
        remember(src.document(), &mut library, recipe_card()).unwrap();
        let saved = serde_json::to_string(&library).unwrap();
        assert!(!saved.contains("jewel"));
        let restored: Library = serde_json::from_str(&saved).unwrap();
        let found = recall(&restored, "Orbit GOLD").unwrap();
        let mut changes: Vec<Change> =
            serde_json::from_value(found["matches"][0]["changes"].clone()).unwrap();
        changes.push(
            serde_json::from_value(json!({"op":"put","part":{"id":"band","name":"Band",
            "shape":{"recipe":"orbit","args":{"wire":0.001}}}}))
            .unwrap(),
        );
        let target = Project::new(
            serde_json::from_value(json!({
                "version":1,"id":"target","name":"Target","brief":"","parts":[]
            }))
            .unwrap(),
        )
        .unwrap();
        let preview = target.preview(&changes).unwrap();
        assert_eq!(preview.recipes["orbit"].parameters.len(), 2);
        assert!(preview.compile().unwrap().parts[0].mesh.is_some());
        assert_eq!(target.revision(), 0);
    }

    #[test]
    fn private_feedback_isolated_and_failures_leave_library_unchanged() {
        let src = crate::relic().unwrap();
        let mut other = src.document().clone();
        other.id = "other".into();
        let mut lib = Library::default();
        let mut feedback = recipe_card();
        feedback.kind = Kind::Feedback;
        remember(src.document(), &mut lib, feedback.clone()).unwrap();
        let before = serde_json::to_value(&lib).unwrap();
        assert!(remember(src.document(), &mut lib, feedback.clone()).is_err());
        feedback.id = "new".into();
        assert!(remember(&other, &mut lib, feedback.clone()).is_err());
        feedback.kind = Kind::Knowledge;
        assert!(remember(src.document(), &mut lib, feedback.clone()).is_err());
        feedback.license.clear();
        assert!(remember(src.document(), &mut Library::default(), feedback).is_err());
        assert_eq!(serde_json::to_value(lib).unwrap(), before);
    }

    #[test]
    fn imported_cards_are_checked_and_responses_are_limited() {
        let mut library: Library =
            serde_json::from_str(include_str!("../examples/library.json")).unwrap();
        library.entries[0].recipe.as_mut().unwrap().shape = json!({"recipe":"orbit"});
        assert!(recall(&library, "orbit").is_err());
        let advice = library.entries.pop().unwrap();
        library.entries.clear();
        for index in 0..9 {
            let mut item = advice.clone();
            item.card.id = format!("rule_{index}");
            library.entries.push(item);
        }
        let result = recall(&library, "rule").unwrap();
        assert_eq!(result["truncated"], true);
        assert_eq!(result["matches"].as_array().unwrap().len(), 8);
        assert_eq!(recall(&library, "rule_8").unwrap()["truncated"], false);
        library.version = 2;
        assert!(recall(&library, "rule").is_err());
    }

    #[test]
    fn checked_examples_and_bounded_queries() {
        let library: Library =
            serde_json::from_str(include_str!("../examples/library.json")).unwrap();
        let result = recall(&library, "recipe").unwrap();
        assert_eq!(result["matches"][0]["changes"][0]["op"], "recipe");
        assert!(recall(&library, "").is_err());
        assert!(recall(&library, "x".repeat(129).as_str()).is_err());
        let advice = recall(&library, "silhouette").unwrap();
        assert!(advice["matches"][0]["card"]["source"].is_string());
    }
}
