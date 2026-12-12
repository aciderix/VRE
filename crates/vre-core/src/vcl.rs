use crate::{Error, ErrorCode, Material, Modifier, Parameter, Part, Result, Scene, err, geometry};
use glam::{EulerRot, Mat4, Quat, Vec3};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

/// Values of numeric controls during evaluation.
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
    /// Named controls, each a bare number or a declaration with unit, range and purpose.
    #[serde(default)]
    pub parameters: BTreeMap<String, Parameter>,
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

fn identifier(id: &str) -> Result<()> {
    if id.is_empty()
        || id.len() > 80
        || !id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
    {
        return Err(Error::document(format!(
            "invalid identifier {id:.80} (expected 1..80 ASCII letters, digits, - or _)"
        ))
        .with_target(id.chars().take(80).collect::<String>()));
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

pub(crate) fn scalar(value: &Value, params: &Parameters) -> Result<f32> {
    let lookup = |id: &str| {
        params
            .get(id)
            .copied()
            .ok_or_else(|| Error::not_found("parameter", id))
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
        .ok_or_else(|| Error::range("non-finite scalar"))
}

pub(crate) fn vector(expr: &[Value; 3], p: &Parameters) -> Result<Vec3> {
    Ok(Vec3::new(
        scalar(&expr[0], p)?,
        scalar(&expr[1], p)?,
        scalar(&expr[2], p)?,
    ))
}

fn check_parameters(p: &Parameters) -> Result<()> {
    for (name, value) in p {
        identifier(name)?;
        if !value.is_finite() {
            return Err(Error::range(format!("non-finite value for {name}")).with_target(name));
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
fn substitute(v: &mut Value, params: &Parameters, depth: usize) -> Result<()> {
    if depth > MAX_DEPTH {
        return Err(Error::limit("expression nesting too deep"));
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

/// Attribute an error raised while compiling one node. Generic validation
/// failures become document errors; precise codes survive.
fn in_node(error: Error, id: &str) -> Error {
    let code = match error.code {
        ErrorCode::InvalidInput => ErrorCode::InvalidDocument,
        code => code,
    };
    error.with_code(code).context(id).or_target(id)
}

impl Document {
    /// Current values of all controls.
    pub fn values(&self) -> Parameters {
        self.parameters
            .iter()
            .map(|(key, p)| (key.clone(), p.value))
            .collect()
    }

    /// Check a proposed value against the control's declaration.
    pub fn check_value(&self, key: &str, value: f32) -> Result<()> {
        self.parameters
            .get(key)
            .ok_or_else(|| Error::not_found("parameter", key))?
            .check(key, value)
    }

    fn transform(&self, values: &Parameters, parent: Mat4, node: &Node) -> Result<Mat4> {
        let scale = vector(&node.scale, values)?;
        if scale.min_element() <= 0. {
            return Err(Error::range("scale must be positive"));
        }
        let r = vector(&node.rotation, values)? * std::f32::consts::PI / 180.;
        let local = Mat4::from_scale_rotation_translation(
            scale,
            Quat::from_euler(EulerRot::XYZ, r.x, r.y, r.z),
            vector(&node.position, values)?,
        );
        let world = parent * local;
        let determinant = world.determinant();
        if !world.is_finite() || !determinant.is_finite() || determinant <= 0. {
            return Err(Error::range("singular or non-finite transform"));
        }
        Ok(world)
    }

    /// The local-to-world transform of an evaluated component.
    pub fn world_transform(&self, id: &str) -> Result<Mat4> {
        let mut chain = Vec::new();
        let mut next = Some(id);
        while let Some(current) = next {
            if chain.len() >= self.parts.len() {
                return Err(Error::document("missing part or parent cycle").with_target(id));
            }
            let node = self
                .parts
                .iter()
                .find(|n| n.id == current)
                .ok_or_else(|| Error::not_found("part", current))?;
            next = node.parent.as_deref();
            chain.push(node);
        }
        let values = self.values();
        chain
            .into_iter()
            .rev()
            .try_fold(Mat4::IDENTITY, |parent, n| {
                self.transform(&values, parent, n)
            })
    }

    fn shape(
        &self,
        values: &Parameters,
        template: &Value,
        budget: &mut usize,
    ) -> Result<geometry::Shape> {
        let mut params = None;
        let mut template = template;
        let mut seen = BTreeSet::new();
        while template.get("recipe").is_some() {
            let Call { recipe, args } =
                serde_json::from_value(template.clone()).map_err(|e| e.to_string())?;
            if !seen.insert(recipe.clone()) || seen.len() > MAX_DEPTH {
                return Err(
                    Error::document(format!("recursive or too deep recipe {recipe}"))
                        .with_target(recipe),
                );
            }
            let recipe = self
                .recipes
                .get(&recipe)
                .ok_or_else(|| Error::not_found("recipe", &recipe))?;
            let mut local = recipe.parameters.clone();
            for (name, value) in args {
                *local
                    .get_mut(&name)
                    .ok_or_else(|| Error::not_found("recipe argument", &name))? =
                    scalar(&value, params.as_ref().unwrap_or(values))?;
            }
            params = Some(local);
            template = &recipe.shape;
        }
        let bytes = serde_json::to_vec(template)
            .map_err(|e| e.to_string())?
            .len();
        *budget = budget
            .checked_sub(bytes)
            .ok_or_else(|| Error::limit("expanded shape budget exceeded (32 MiB)"))?;
        let mut shape = template.clone();
        substitute(&mut shape, params.as_ref().unwrap_or(values), 0)?;
        serde_json::from_value(shape).map_err(|e| err!("invalid shape: {e}"))
    }

    /// Compiles all dependencies, including forward references. No partial scene escapes.
    pub fn compile(&self) -> Result<Scene> {
        let start = std::time::Instant::now();
        let scene = self.compile_inner();
        if let Ok(scene) = &scene {
            tracing::debug!(
                target: "vre::compile",
                asset = %self.id,
                parts = scene.parts.len(),
                triangles = scene.parts.iter().filter_map(|p| p.mesh.as_ref()).map(|m| m.indices.len()).sum::<usize>(),
                ms = start.elapsed().as_secs_f64() * 1000.0,
                "compiled"
            );
        }
        scene
    }

    fn compile_inner(&self) -> Result<Scene> {
        if self.version != 1 {
            return Err(Error::unsupported(format!(
                "unsupported VCL version {}",
                self.version
            )));
        }
        identifier(&self.id)?;
        if self.name.trim().is_empty() || self.name.len() > 256 || self.brief.len() > 8192 {
            return Err(Error::document("invalid asset name or brief"));
        }
        if self.parts.len() > 1024
            || self.parameters.len() > 256
            || self.materials.len() > 256
            || self.recipes.len() > 64
        {
            return Err(Error::limit(
                "document exceeds collection limits (1024 parts, 256 parameters, 256 materials, 64 recipes)",
            ));
        }
        for (key, parameter) in &self.parameters {
            identifier(key)?;
            parameter.validate_declaration(key)?;
            parameter.check(key, parameter.value)?;
        }
        let values = self.values();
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
                return Err(
                    Error::range(format!("material {id} values must be in [0,1]")).with_target(id),
                );
            }
        }
        for (key, recipe) in &self.recipes {
            identifier(key)?;
            if recipe.parameters.len() > 64 {
                return Err(Error::limit(format!("too many parameters in {key}")).with_target(key));
            }
            check_parameters(&recipe.parameters)?;
        }
        let mut ids = BTreeSet::new();
        for n in &self.parts {
            identifier(&n.id)?;
            if !ids.insert(&n.id) || n.id == self.id {
                return Err(Error::document(format!("duplicate id {}", n.id)).with_target(&n.id));
            }
            if n.name.trim().is_empty() || n.name.len() > 256 {
                return Err(
                    Error::document(format!("invalid name for {}", n.id)).with_target(&n.id)
                );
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
                        return Err(Error::not_found("parent", id).context(&node.id));
                    }
                    Some(id) => match worlds.get(id) {
                        Some(m) => *m,
                        None => continue,
                    },
                };
                let result = (|| -> Result<()> {
                    let world = self.transform(&values, parent, node)?;
                    let material = match &node.material {
                        None => Material::default(),
                        Some(id) => self
                            .materials
                            .get(id)
                            .ok_or_else(|| Error::not_found("material", id))?
                            .clone(),
                    };
                    let mesh = if let Some(spec) = &node.shape {
                        let shape = self.shape(&values, spec, &mut budget)?;
                        let mut mesh = geometry::build(&shape)?;
                        crate::modifiers::apply(
                            &mut mesh,
                            &node.modifiers,
                            &values,
                            MAX_ELEMENTS - vertices,
                            MAX_ELEMENTS - triangles,
                        )?;
                        triangles += mesh.indices.len();
                        vertices += mesh.positions.len();
                        if triangles > MAX_ELEMENTS || vertices > MAX_ELEMENTS {
                            return Err(Error::limit("scene exceeds 500000 triangles or vertices"));
                        }
                        for point in &mut mesh.positions {
                            let p = world.transform_point3(Vec3::from_array(*point));
                            if !p.is_finite() || p.abs().max_element() > 1e6 {
                                return Err(Error::range("world position out of range"));
                            }
                            *point = p.into();
                        }
                        for &[a, b, c] in &mesh.indices {
                            let [a, b, c] =
                                [a, b, c].map(|i| Vec3::from_array(mesh.positions[i as usize]));
                            if (b - a).cross(c - a).length_squared() == 0. {
                                return Err(Error::document(
                                    "collapsed triangle after deformation",
                                ));
                            }
                        }
                        Some(mesh)
                    } else {
                        if !node.modifiers.is_empty() {
                            return Err(Error::document("group cannot have modifiers"));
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
                result.map_err(|e| in_node(e, &node.id))?;
            }
            if parts.len() == start {
                return Err(Error::document("cycle in part hierarchy"));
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
        assert!(doc.compile().unwrap_err().message.contains("child"));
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
        assert!(doc.compile().unwrap_err().message.contains("1024 parts"));
    }
}
