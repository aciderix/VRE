use crate::{Material, Modifier, Part, Scene, geometry};
use glam::{EulerRot, Mat4, Quat, Vec3};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

type Parameters = BTreeMap<String, f32>;
const MAX_ELEMENTS: usize = 500_000;
const MAX_DEPTH: usize = 32;

/// A single-asset VCL program. IDs are local to the document and stable across edits.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Document {
    pub version: u32,
    pub id: String,
    pub name: String,
    pub brief: String,
    #[serde(default)]
    pub parameters: Parameters,
    #[serde(default)]
    pub materials: BTreeMap<String, Material>,
    #[serde(default)]
    pub recipes: BTreeMap<String, Recipe>,
    /// Source observations and generation metadata.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub provenance: Option<Value>,
    #[schemars(length(max = 1024))]
    pub parts: Vec<Node>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Recipe {
    /// Local parameter defaults. A call may override declared names only.
    pub parameters: Parameters,
    pub shape: Value,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Node {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub parent: Option<String>,
    /// Local XYZ metres. Each component accepts a number or a scalar expression.
    #[serde(default = "zero")]
    pub position: [Value; 3],
    /// Local XYZ Euler angles in degrees.
    #[serde(default = "zero")]
    pub rotation: [Value; 3],
    #[serde(default = "one")]
    pub scale: [Value; 3],
    #[serde(default)]
    pub material: Option<String>,
    /// A geometry::Shape, or a call with recipe and args. Omit for a group.
    #[serde(default)]
    pub shape: Option<Value>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[schemars(length(max = 32))]
    pub modifiers: Vec<Modifier>,
}

fn zero() -> [Value; 3] {
    [json!(0), json!(0), json!(0)]
}
fn one() -> [Value; 3] {
    [json!(1), json!(1), json!(1)]
}

fn identifier(id: &str) -> Result<(), String> {
    if id.is_empty()
        || id.len() > 80
        || !id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
    {
        return Err(format!(
            "invalid identifier {id:.80} (expected 1..80 ASCII letters, digits, - or _)"
        ));
    }
    Ok(())
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Linear {
    param: String,
    #[serde(default = "unit")]
    scale: f32,
    #[serde(default)]
    offset: f32,
}
fn unit() -> f32 {
    1.
}

pub(crate) fn scalar(value: &Value, params: &Parameters) -> Result<f32, String> {
    let lookup = |id: &str| {
        params
            .get(id)
            .copied()
            .ok_or_else(|| format!("unknown parameter {id}"))
    };
    let number = if let Some(v) = value.as_f64() {
        v as f32
    } else if let Some(id) = value.as_str().and_then(|s| s.strip_prefix('$')) {
        lookup(id)?
    } else {
        let expr: Linear =
            serde_json::from_value(value.clone()).map_err(|e| format!("invalid scalar: {e}"))?;
        lookup(&expr.param)? * expr.scale + expr.offset
    };
    number
        .is_finite()
        .then_some(number)
        .ok_or("non-finite scalar".into())
}

pub(crate) fn vector(expr: &[Value; 3], p: &Parameters) -> Result<Vec3, String> {
    Ok(Vec3::new(
        scalar(&expr[0], p)?,
        scalar(&expr[1], p)?,
        scalar(&expr[2], p)?,
    ))
}

fn check_parameters(p: &Parameters) -> Result<(), String> {
    for (name, value) in p {
        identifier(name)?;
        if !value.is_finite() {
            return Err(format!("non-finite value for {name}"));
        }
    }
    Ok(())
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Call {
    recipe: String,
    #[serde(default)]
    args: BTreeMap<String, Value>,
}

// No scripting runtime or I/O. Evaluate a bounded tree, preserving integer literals.
fn substitute(v: &mut Value, params: &Parameters, depth: usize) -> Result<(), String> {
    if depth > MAX_DEPTH {
        return Err("expression nesting too deep".into());
    }
    if v.get("param").is_some() || v.as_str().is_some_and(|s| s.starts_with('$')) {
        *v = json!(scalar(v, params)?);
    } else {
        match v {
            Value::Object(map) => {
                for item in map.values_mut() {
                    substitute(item, params, depth + 1)?
                }
            }
            Value::Array(arr) => {
                for item in arr {
                    substitute(item, params, depth + 1)?
                }
            }
            _ => {}
        }
    }
    Ok(())
}

impl Document {
    fn transform(&self, parent: Mat4, node: &Node) -> Result<Mat4, String> {
        let scale = vector(&node.scale, &self.parameters)?;
        if scale.min_element() <= 0. {
            return Err("scale must be positive".into());
        }
        let r = vector(&node.rotation, &self.parameters)? * std::f32::consts::PI / 180.;
        let local = Mat4::from_scale_rotation_translation(
            scale,
            Quat::from_euler(EulerRot::XYZ, r.x, r.y, r.z),
            vector(&node.position, &self.parameters)?,
        );
        let world = parent * local;
        let determinant = world.determinant();
        if !world.is_finite() || !determinant.is_finite() || determinant <= 0. {
            return Err("singular or non-finite transform".into());
        }
        Ok(world)
    }

    /// The local-to-world transform of an evaluated component.
    pub fn world_transform(&self, id: &str) -> Result<Mat4, String> {
        let mut chain = Vec::new();
        let mut next = Some(id);
        while let Some(current) = next {
            if chain.len() >= self.parts.len() {
                return Err("missing part or parent cycle".into());
            }
            let node = self
                .parts
                .iter()
                .find(|n| n.id == current)
                .ok_or_else(|| format!("unknown part {current}"))?;
            next = node.parent.as_deref();
            chain.push(node);
        }
        chain
            .into_iter()
            .rev()
            .try_fold(Mat4::IDENTITY, |parent, n| self.transform(parent, n))
    }

    fn shape(&self, template: &Value, budget: &mut usize) -> Result<geometry::Shape, String> {
        let mut params = None;
        let mut template = template;
        let mut seen = BTreeSet::new();
        while template.get("recipe").is_some() {
            let Call { recipe, args } =
                serde_json::from_value(template.clone()).map_err(|e| e.to_string())?;
            if !seen.insert(recipe.clone()) || seen.len() > MAX_DEPTH {
                return Err(format!("recursive or too deep recipe {recipe}"));
            }
            let recipe = self
                .recipes
                .get(&recipe)
                .ok_or_else(|| format!("unknown recipe {recipe}"))?;
            let mut local = recipe.parameters.clone();
            for (name, value) in args {
                *local
                    .get_mut(&name)
                    .ok_or_else(|| format!("unknown recipe argument {name}"))? =
                    scalar(&value, params.as_ref().unwrap_or(&self.parameters))?;
            }
            params = Some(local);
            template = &recipe.shape;
        }
        let bytes = serde_json::to_vec(template)
            .map_err(|e| e.to_string())?
            .len();
        *budget = budget
            .checked_sub(bytes)
            .ok_or("expanded shape budget exceeded (32 MiB)")?;
        let mut shape = template.clone();
        substitute(&mut shape, params.as_ref().unwrap_or(&self.parameters), 0)?;
        serde_json::from_value(shape).map_err(|e| format!("invalid shape: {e}"))
    }

    /// Compiles all dependencies, including forward references. No partial scene escapes.
    pub fn compile(&self) -> Result<Scene, String> {
        if self.version != 1 {
            return Err(format!("unsupported VCL version {}", self.version));
        }
        identifier(&self.id)?;
        if self.name.trim().is_empty() || self.name.len() > 256 || self.brief.len() > 8192 {
            return Err("invalid asset name or brief".into());
        }
        if self.parts.len() > 1024
            || self.parameters.len() > 256
            || self.materials.len() > 256
            || self.recipes.len() > 64
        {
            return Err("document exceeds collection limits (1024 parts, 256 parameters, 256 materials, 64 recipes)".into());
        }
        check_parameters(&self.parameters)?;
        for (id, m) in &self.materials {
            identifier(id)?;
            if !m
                .color
                .iter()
                .chain([
                    &m.metallic,
                    &m.roughness,
                    &m.transmission,
                    &m.emission,
                    &m.grain,
                ])
                .all(|x| (0.0..=1.0).contains(x))
            {
                return Err(format!("material {id} values must be in [0,1]"));
            }
        }
        for (key, recipe) in &self.recipes {
            identifier(key)?;
            if recipe.parameters.len() > 64 {
                return Err(format!("too many parameters in {key}"));
            }
            check_parameters(&recipe.parameters)?;
        }
        let mut ids = BTreeSet::new();
        for n in &self.parts {
            identifier(&n.id)?;
            if !ids.insert(&n.id) || n.id == self.id {
                return Err(format!("duplicate id {}", n.id));
            }
            if n.name.trim().is_empty() || n.name.len() > 256 {
                return Err(format!("invalid name for {}", n.id));
            }
        }
        let mut worlds = BTreeMap::new();
        let mut parts = Vec::new();
        let mut triangles = 0;
        let mut vertices = 0;
        let mut budget = 32 * 1024 * 1024;
        while parts.len() < self.parts.len() {
            let start = parts.len();
            for node in &self.parts {
                if worlds.contains_key(&node.id) {
                    continue;
                }
                let parent = match &node.parent {
                    None => Mat4::IDENTITY,
                    Some(id) if !ids.contains(id) => {
                        return Err(format!("{}: unknown parent {id}", node.id));
                    }
                    Some(id) => match worlds.get(id) {
                        Some(m) => *m,
                        None => continue,
                    },
                };
                let result = (|| -> Result<(), String> {
                    let world = self.transform(parent, node)?;
                    let material = match &node.material {
                        None => Material::default(),
                        Some(id) => self
                            .materials
                            .get(id)
                            .ok_or_else(|| format!("unknown material {id}"))?
                            .clone(),
                    };
                    let mesh = if let Some(spec) = &node.shape {
                        let shape = self.shape(spec, &mut budget)?;
                        let mut mesh = geometry::build(&shape)?;
                        crate::modifiers::apply(
                            &mut mesh,
                            &node.modifiers,
                            &self.parameters,
                            MAX_ELEMENTS - vertices,
                            MAX_ELEMENTS - triangles,
                        )?;
                        triangles += mesh.indices.len();
                        vertices += mesh.positions.len();
                        if triangles > MAX_ELEMENTS || vertices > MAX_ELEMENTS {
                            return Err("scene exceeds 500000 triangles or vertices".into());
                        }
                        for point in &mut mesh.positions {
                            let p = world.transform_point3(Vec3::from_array(*point));
                            if !p.is_finite() || p.abs().max_element() > 1e6 {
                                return Err("world position out of range".into());
                            }
                            *point = p.into();
                        }
                        for &[a, b, c] in &mesh.indices {
                            let [a, b, c] =
                                [a, b, c].map(|i| Vec3::from_array(mesh.positions[i as usize]));
                            if (b - a).cross(c - a).length_squared() == 0. {
                                return Err("collapsed triangle after deformation".into());
                            }
                        }
                        Some(mesh)
                    } else {
                        if !node.modifiers.is_empty() {
                            return Err("group cannot have modifiers".into());
                        }
                        None
                    };
                    worlds.insert(&node.id, world);
                    parts.push(Part {
                        id: node.id.clone(),
                        name: node.name.clone(),
                        parent: node.parent.clone(),
                        mesh,
                        material,
                    });
                    Ok(())
                })();
                result.map_err(|e| format!("{}: {e}", node.id))?;
            }
            if parts.len() == start {
                return Err("cycle in part hierarchy".into());
            }
        }
        Ok(Scene {
            id: self.id.clone(),
            name: self.name.clone(),
            brief: self.brief.clone(),
            parts,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn transform_lookup_and_compilation_both_reject_overflowing_determinants() {
        let doc: Document = serde_json::from_value(json!({
            "version":1,"id":"assembly","name":"Assembly","brief":"",
            "parts":[
                {"id":"base","name":"Base","scale":[1e8,1e8,1e8]},
                {"id":"child","name":"Child","parent":"base","scale":[1e8,1e8,1e8]}
            ]
        }))
        .unwrap();
        assert!(doc.world_transform("base").is_ok());
        assert!(doc.world_transform("child").is_err());
        assert!(doc.compile().unwrap_err().contains("child"));
    }

    #[test]
    fn node_budget_includes_groups_and_matches_schema() {
        let mut doc: Document = serde_json::from_value(json!({
            "version":1,"id":"scene","name":"Scene","brief":"","parts":[]
        }))
        .unwrap();
        for i in 0..1024 {
            doc.parts.push(
                serde_json::from_value(json!({
                    "id":format!("g{i}"),"name":"Group"
                }))
                .unwrap(),
            );
        }
        let schema = schemars::schema_for!(Document);
        assert_eq!(
            schema.as_value()["properties"]["parts"]["maxItems"],
            doc.parts.len()
        );
        assert_eq!(doc.compile().unwrap().parts.len(), 1024);
        doc.parts
            .push(serde_json::from_value(json!({"id":"extra","name":"Extra"})).unwrap());
        assert!(doc.compile().unwrap_err().contains("1024 parts"));
    }
}
