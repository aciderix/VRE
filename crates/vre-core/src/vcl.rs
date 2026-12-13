use crate::expr::Expr;
use crate::instances::{Mirror, Repeat};
use crate::{
    Error, ErrorCode, Material, Modifier, Parameter, Part, Result, Scene, Unit, err, geometry,
};
use glam::{EulerRot, Mat4, Quat, Vec3};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

/// Values of numeric controls during evaluation.
pub(crate) type Parameters = BTreeMap<String, f32>;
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
    /// VCL 5 design intent and measurable delivery requirements.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub requirements: Option<crate::Requirements>,
    /// Named controls, each a bare number or a declaration with unit, range and purpose.
    #[serde(default)]
    pub parameters: BTreeMap<String, Parameter>,
    /// Quantities computed from controls, such as `span = opening + 2 * pier`.
    /// Version 2 documents only.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub derived: BTreeMap<String, Derived>,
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

/// A quantity computed from controls and other derived quantities. It cannot
/// be set directly: change its inputs. An optional range makes it a
/// constraint that every compilation checks, for example a clearance that
/// must stay positive.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Derived {
    /// Expression over controls and derived quantities, without a leading `=`,
    /// for example `opening + 2 * pier`.
    pub expr: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unit: Option<Unit>,
    /// Smallest valid value, inclusive.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min: Option<f32>,
    /// Largest valid value, inclusive.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
}

/// Newest VCL version this build reads. Version 2 adds expressions and
/// derived quantities, version 3 repetition, mirroring and the `count`
/// unit, version 4 declared relations and version 5 delivery requirements.
pub const VCL_VERSION: u32 = 5;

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
    /// Instantiate this node and its subtree once per index, optionally
    /// along a curve. Instance k of `stone` is `stone_k`. Version 3.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub repeat: Option<Repeat>,
    /// Also build a reflected twin of this node and its subtree, renaming
    /// their IDs, such as `west_pier` to `east_pier`. Version 3.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mirror: Option<Mirror>,
    /// VCL 4 semantic role, shared by generated copies.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(length(min = 1, max = 80))]
    pub role: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub provenance: Option<crate::PartProvenance>,
    /// VCL 4 mesh joints. Targets follow shared repetitions and mirrors.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[schemars(length(max = 16))]
    pub relations: Vec<crate::Relation>,
}

fn zero() -> [Value; 3] {
    [json!(0), json!(0), json!(0)]
}
fn one() -> [Value; 3] {
    [json!(1), json!(1), json!(1)]
}

/// Check a VCL identifier before proposing a named part or control.
pub fn identifier(id: &str) -> Result<()> {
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
    } else if let Some(text) = value.as_str().and_then(|s| s.strip_prefix('=')) {
        Expr::parse(text)?.eval(&|name| params.get(name).map(|v| f64::from(*v)))? as f32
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
    if v.get("param").is_some() || v.as_str().is_some_and(|s| s.starts_with(['$', '='])) {
        let x = scalar(v, params)?;
        // A whole result stays an integer, so counts such as `segments`
        // can come from a counted control.
        *v = if x.fract() == 0.0 && x.abs() < 16_777_216.0 {
            json!(x as i64)
        } else {
            json!(x)
        };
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

/// An arc or ellipse given instead of a point list for a `path`: points in
/// the XY plane of `center`, angles in degrees counterclockwise from +X.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ArcPath {
    #[serde(default)]
    radius: Option<f32>,
    /// Radii along X and Y, for an ellipse.
    #[serde(default)]
    radii: Option<[f32; 2]>,
    start: f32,
    end: f32,
    /// Straight spans along the arc, 1 to 1024. Default 72.
    #[serde(default = "seventy_two")]
    segments: u32,
    #[serde(default)]
    center: [f32; 3],
}

fn seventy_two() -> u32 {
    72
}

/// Replace every `"path": {"arc": {...}}` with its points. A full turn
/// omits the repeated end point, so it suits closed sweeps.
fn expand_paths(value: &mut Value) -> Result<()> {
    match value {
        Value::Object(map) => {
            if let Some(path) = map.get_mut("path")
                && let Some(arc) = path.get("arc")
            {
                let ArcPath {
                    radius,
                    radii,
                    start,
                    end,
                    segments,
                    center,
                } = serde_json::from_value(arc.clone())
                    .map_err(|e| Error::document(format!("invalid arc path: {e}")))?;
                let [rx, ry] = match (radius, radii) {
                    (Some(r), None) => [r, r],
                    (None, Some(r)) => r,
                    _ => {
                        return Err(Error::document("an arc path takes either radius or radii"));
                    }
                };
                if !(1..=1024).contains(&segments)
                    || !(rx > 0. && ry > 0.)
                    || !rx.is_finite()
                    || !ry.is_finite()
                    || !start.is_finite()
                    || !end.is_finite()
                    || start == end
                {
                    return Err(Error::range(
                        "an arc path needs positive radii, distinct finite angles and 1 to 1024 segments",
                    ));
                }
                let full = (end - start).abs() >= 360.;
                let count = if full { segments } else { segments + 1 };
                let points: Vec<Value> = (0..count)
                    .map(|k| {
                        let angle =
                            (start + (end - start) * k as f32 / segments as f32).to_radians();
                        json!([
                            center[0] + rx * angle.cos(),
                            center[1] + ry * angle.sin(),
                            center[2]
                        ])
                    })
                    .collect();
                *path = Value::Array(points);
            }
            for item in map.values_mut() {
                expand_paths(item)?;
            }
        }
        Value::Array(items) => {
            for item in items {
                expand_paths(item)?;
            }
        }
        _ => {}
    }
    Ok(())
}

/// Whether a shape uses an arc path, a version 3 feature.
pub(crate) fn has_arc_path(value: &Value) -> bool {
    match value {
        Value::Object(map) => {
            map.get("path").is_some_and(|p| p.get("arc").is_some())
                || map.values().any(has_arc_path)
        }
        Value::Array(items) => items.iter().any(has_arc_path),
        _ => false,
    }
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
    /// Derived quantities in evaluation order, each after the quantities it
    /// reads. A cycle fails with the names involved.
    pub fn derived_order(&self) -> Result<Vec<String>> {
        let mut pending: BTreeMap<&str, BTreeSet<String>> = BTreeMap::new();
        for (key, derived) in &self.derived {
            let mut names = BTreeSet::new();
            Expr::parse(&derived.expr)
                .map_err(|e| e.context(format_args!("derived {key}")).or_target(key))?
                .names(&mut names);
            names.retain(|n| self.derived.contains_key(n));
            pending.insert(key, names);
        }
        let mut order = Vec::with_capacity(pending.len());
        while !pending.is_empty() {
            let ready: Vec<&str> = pending
                .iter()
                .filter(|(_, needs)| needs.is_empty())
                .map(|(key, _)| *key)
                .collect();
            if ready.is_empty() {
                let cycle: Vec<&str> = pending.keys().copied().collect();
                return Err(Error::document(format!(
                    "derived quantities form a cycle: {}",
                    cycle.join(", ")
                ))
                .with_target(cycle[0]));
            }
            for key in ready {
                pending.remove(key);
                for needs in pending.values_mut() {
                    needs.remove(key);
                }
                order.push(key.to_owned());
            }
        }
        Ok(order)
    }

    /// Current values of all controls and derived quantities.
    pub fn values(&self) -> Result<Parameters> {
        let mut values: Parameters = self
            .parameters
            .iter()
            .map(|(key, p)| (key.clone(), p.value))
            .collect();
        for key in self.derived_order()? {
            let derived = &self.derived[&key];
            let value = Expr::parse(&derived.expr)
                .and_then(|e| e.eval(&|name| values.get(name).map(|v| f64::from(*v))))
                .map_err(|e| e.context(format_args!("derived {key}")).or_target(&key))?
                as f32;
            if !value.is_finite() {
                return Err(
                    Error::range(format!("derived {key} is not finite as f32")).with_target(&key)
                );
            }
            values.insert(key, value);
        }
        Ok(values)
    }

    /// The settable control named `key`. A derived quantity fails with
    /// `precondition` and names its inputs; an unknown name with `not_found`.
    pub fn control(&self, key: &str) -> Result<&Parameter> {
        if let Some(derived) = self.derived.get(key) {
            let mut inputs = BTreeSet::new();
            if let Ok(expr) = Expr::parse(&derived.expr) {
                expr.names(&mut inputs);
            }
            return Err(Error::precondition(format!(
                "{key} is derived from {}; change its inputs instead",
                inputs.into_iter().collect::<Vec<_>>().join(", ")
            ))
            .with_target(key));
        }
        self.parameters
            .get(key)
            .ok_or_else(|| Error::not_found("parameter", key))
    }

    /// Check a proposed value against the control's declaration.
    pub fn check_value(&self, key: &str, value: f32) -> Result<()> {
        self.control(key)?.check(key, value)
    }

    /// Set a control after checking its declared range.
    pub fn set_value(&mut self, key: &str, value: f32) -> Result<()> {
        self.check_value(key, value)?;
        if let Some(parameter) = self.parameters.get_mut(key) {
            parameter.value = value;
        }
        Ok(())
    }

    /// Whether the document uses version 2 features.
    pub fn uses_version_2(&self) -> bool {
        !self.derived.is_empty() || crate::dependencies::uses_expressions(self)
    }

    /// Whether the document uses version 3 features: repetition, mirroring
    /// or controls counted in whole numbers.
    pub fn uses_version_3(&self) -> bool {
        crate::instances::generates(self)
            || self
                .parts
                .iter()
                .filter_map(|n| n.shape.as_ref())
                .any(has_arc_path)
            || self.recipes.values().any(|r| has_arc_path(&r.shape))
            || self
                .parameters
                .values()
                .any(|p| p.unit == Some(Unit::Count))
            || self.derived.values().any(|d| d.unit == Some(Unit::Count))
    }

    /// The first version that holds every feature the document uses.
    pub fn required_version(&self) -> u32 {
        if self.requirements.is_some() {
            return 5;
        }
        if self
            .parts
            .iter()
            .any(|n| !n.relations.is_empty() || n.role.is_some() || n.provenance.is_some())
        {
            4
        } else if self.uses_version_3() {
            3
        } else if self.uses_version_2() {
            2
        } else {
            1
        }
    }

    /// A placed node: `parent * pre * local`. Reflections from mirrored twins
    /// make the determinant negative; the compiler then reverses windings.
    fn transform(&self, values: &Parameters, parent: Mat4, pre: Mat4, node: &Node) -> Result<Mat4> {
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
        let world = parent * pre * local;
        let determinant = world.determinant();
        if !world.is_finite() || !determinant.is_finite() || determinant.abs() < f32::MIN_POSITIVE {
            return Err(Error::range("singular or non-finite transform"));
        }
        Ok(world)
    }

    /// The local-to-world transform of a scene part, declared or generated.
    pub fn world_transform(&self, id: &str) -> Result<Mat4> {
        let values = self.values()?;
        let instances = self.instances(&values)?;
        let mut worlds: BTreeMap<&str, Mat4> = BTreeMap::new();
        for instance in &instances {
            let parent = match &instance.parent {
                None => Mat4::IDENTITY,
                Some(p) => *worlds
                    .get(p.as_str())
                    .ok_or_else(|| Error::not_found("parent", p))?,
            };
            let world = self
                .transform(
                    &instance.values(&values),
                    parent,
                    instance.pre,
                    instance.node,
                )
                .map_err(|e| in_node(e, &instance.id))?;
            if instance.id == id {
                return Ok(world);
            }
            worlds.insert(&instance.id, world);
        }
        Err(Error::not_found("part", id))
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
        expand_paths(&mut shape)?;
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
        if !(1..=VCL_VERSION).contains(&self.version) {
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
            || self.derived.len() > 256
            || self.materials.len() > 256
            || self.recipes.len() > 64
        {
            return Err(Error::limit(
                "document exceeds collection limits (1024 parts, 256 parameters, 256 derived quantities, 256 materials, 64 recipes)",
            ));
        }
        let required = self.required_version();
        if self.version < required {
            let feature = if required == 5 {
                "delivery requirements need VCL version 5"
            } else if required == 4 {
                "relations, roles and part provenance need VCL version 4"
            } else if required == 3 {
                "repetition, mirroring and counted controls need VCL version 3"
            } else {
                "expressions and derived quantities need VCL version 2"
            };
            return Err(Error::document(feature).with_hint(format!(
                "add {{\"op\":\"upgrade\",\"version\":{required}}} to the edit, or set \"version\": {required}"
            )));
        }
        for (key, parameter) in &self.parameters {
            identifier(key)?;
            parameter.validate_declaration(key)?;
            parameter.check(key, parameter.value)?;
        }
        for (key, derived) in &self.derived {
            identifier(key)?;
            if self.parameters.contains_key(key) {
                return Err(Error::document(format!(
                    "derived {key} reuses the name of a parameter"
                ))
                .with_target(key));
            }
            // Reuse the parameter checks for the description and bounds.
            Parameter {
                value: 0.0,
                unit: derived.unit,
                min: derived.min,
                max: derived.max,
                description: derived.description.clone(),
            }
            .validate_declaration(key)?;
        }
        let values = self.values()?;
        for (key, derived) in &self.derived {
            let declared = Parameter {
                value: values[key],
                unit: derived.unit,
                min: derived.min,
                max: derived.max,
                description: None,
            };
            declared.check(key, values[key]).map_err(|e| {
                e.with_hint(
                    "a derived quantity left its declared range: change the controls it reads",
                )
            })?;
        }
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
            n.validate_intent()?;
            if !ids.insert(&n.id) || n.id == self.id {
                return Err(Error::document(format!("duplicate id {}", n.id)).with_target(&n.id));
            }
            if n.name.trim().is_empty() || n.name.len() > 256 {
                return Err(
                    Error::document(format!("invalid name for {}", n.id)).with_target(&n.id)
                );
            }
        }
        let instances = self.instances(&values)?;
        let mut worlds: BTreeMap<&str, Mat4> = BTreeMap::new();
        let mut parts = Vec::with_capacity(instances.len());
        let mut triangles = 0;
        let mut vertices = 0;
        let mut budget = 32 * 1024 * 1024;
        for instance in &instances {
            let node = instance.node;
            let result = (|| -> Result<()> {
                let parent = match &instance.parent {
                    None => Mat4::IDENTITY,
                    Some(id) => *worlds
                        .get(id.as_str())
                        .ok_or_else(|| Error::not_found("parent", id))?,
                };
                let scoped = instance.values(&values);
                let world = self.transform(&scoped, parent, instance.pre, node)?;
                let material = match instance.material {
                    None => Material::default(),
                    Some(id) => self
                        .materials
                        .get(id)
                        .ok_or_else(|| Error::not_found("material", id))?
                        .clone(),
                };
                let mesh = if let Some(spec) = &node.shape {
                    let shape = self.shape(&scoped, spec, &mut budget)?;
                    let mut mesh = geometry::build(&shape)?;
                    crate::modifiers::apply(
                        &mut mesh,
                        &node.modifiers,
                        &scoped,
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
                    // A reflection turns faces inside out: restore their winding.
                    if world.determinant() < 0. {
                        for face in &mut mesh.indices {
                            face.swap(1, 2);
                        }
                    }
                    for &[a, b, c] in &mesh.indices {
                        let [a, b, c] =
                            [a, b, c].map(|i| Vec3::from_array(mesh.positions[i as usize]));
                        if (b - a).cross(c - a).length_squared() == 0. {
                            return Err(Error::document("collapsed triangle after deformation"));
                        }
                    }
                    Some(mesh)
                } else {
                    if !node.modifiers.is_empty() {
                        return Err(Error::document("group cannot have modifiers"));
                    }
                    None
                };
                worlds.insert(&instance.id, world);
                parts.push(Part {
                    id: instance.id.clone(),
                    relations: instance.relations.clone(),
                    role: node.role.clone(),
                    provenance: node.provenance.clone(),
                    name: instance.name.clone(),
                    parent: instance.parent.clone(),
                    mesh,
                    material,
                });
                Ok(())
            })();
            result.map_err(|e| in_node(e, &instance.id))?;
        }
        if let Some(requirements) = &self.requirements {
            requirements.validate(&parts)?;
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
