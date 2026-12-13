//! Repetition and symmetry. A VCL version 3 node can `repeat` its subtree
//! once per index, optionally placed along a line, an arc or a path, and can
//! add a `mirror` twin of its subtree. This module expands the declared
//! nodes into the parts of the scene, each with a stable ID:
//!
//! - instance `k` of a repeated node `stone` is `stone_k`, and its
//!   descendants carry the same suffix, so `stone_gem` becomes `stone_gem_k`;
//! - a mirrored twin replaces text in every ID and name of the subtree,
//!   for example `west` with `east`.
//!
//! Index variables are visible to the expressions of the node and of its
//! descendants. Nothing here builds geometry: the compiler evaluates each
//! instance with its index values and its placement.
use crate::vcl::{Parameters, scalar, vector};
use crate::{Axis, Document, Error, Node, Result};
use glam::{Mat4, Vec3, Vec4};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

/// Most instances one repetition creates.
pub const MAX_COUNT: usize = 256;
/// Most parts in a scene, declared and generated.
pub const MAX_PARTS: usize = 1024;
const MAX_POINTS: usize = 256;

/// Instantiate a node and its subtree once per index.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Repeat {
    /// Number of instances, a whole number from 0 to 256: a literal, a
    /// `"$key"` reference or an `"=expression"`.
    pub count: Value,
    /// Name of the index variable, 0 for the first instance. Default `i`.
    /// It must not reuse the name of a control, a derived quantity or an
    /// enclosing index.
    #[serde(default = "default_index")]
    pub index: String,
    /// Place the instances along a curve in the parent frame.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub along: Option<Along>,
    /// Materials taken in turn: instance `k` uses `materials[k % len]`
    /// instead of the node's material. Descendants keep their own.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[schemars(length(max = 16))]
    pub materials: Vec<String>,
}

fn default_index() -> String {
    "i".into()
}

/// Where along a curve the instances sit.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Spacing {
    /// Centred in equal cells: fraction `(k + 0.5) / count`. Suits stones
    /// filling an arch or a closed ring.
    #[default]
    Cells,
    /// From the first end to the last: fraction `k / (count - 1)`, or the
    /// middle for a single instance.
    Ends,
}

fn yes() -> bool {
    true
}
fn front() -> [f32; 3] {
    [0., 0., 1.]
}
fn origin() -> [Value; 3] {
    [Value::from(0), Value::from(0), Value::from(0)]
}

/// A curve in the parent frame. Each instance's local frame sits at its
/// point on the curve before the node's own transform applies.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Along {
    /// A straight segment. Oriented, local X follows the segment and local
    /// Z the `normal`, made perpendicular to it.
    Line {
        from: [Value; 3],
        to: [Value; 3],
        #[serde(default)]
        spacing: Spacing,
        #[serde(default = "yes")]
        orient: bool,
        #[serde(default = "front")]
        normal: [f32; 3],
    },
    /// A circular arc in the parent's XY plane, angles in degrees counter-
    /// clockwise from +X. Oriented, local Y points away from the centre and
    /// local Z along +Z, so a stone modelled upright stands on the arc.
    Arc {
        #[serde(default = "origin")]
        center: [Value; 3],
        radius: Value,
        start: Value,
        end: Value,
        #[serde(default)]
        spacing: Spacing,
        #[serde(default = "yes")]
        orient: bool,
    },
    /// A polyline through 2 to 256 points, measured by arc length.
    /// Oriented, local X follows the segment and local Z the `normal`.
    Path {
        points: Vec<[Value; 3]>,
        #[serde(default)]
        spacing: Spacing,
        #[serde(default = "yes")]
        orient: bool,
        #[serde(default = "front")]
        normal: [f32; 3],
    },
}

/// Add a reflected twin of a node and its subtree.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Mirror {
    /// Axis negated in the parent frame: `x` mirrors across the parent's YZ
    /// plane, so a west pier at x = -2 gets an east twin at x = 2.
    #[serde(default = "x_axis")]
    pub axis: Axis,
    /// Text replaced once in every ID of the twin subtree, which must
    /// contain it, and in names where it appears, also capitalized.
    pub rename: Rename,
    /// Name of a variable that is 1 in the original subtree and -1 in the
    /// twin, for a deliberate asymmetry: a term `s * offset` along the
    /// mirrored axis moves both sides the same way once reflected. Under the
    /// same rules as an index name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub side: Option<String>,
}

fn x_axis() -> Axis {
    Axis::X
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Rename {
    pub from: String,
    pub to: String,
}

/// One part of the scene and the declaration it comes from.
#[derive(Debug, Clone)]
pub struct Instance<'a> {
    /// The part's ID in the scene.
    pub id: String,
    pub name: String,
    pub parent: Option<String>,
    /// The declared node it was generated from.
    pub node: &'a Node,
    /// Targets resolved against the shared generator frames.
    pub relations: Vec<crate::Relation>,
    /// Index variables in scope, outermost first.
    pub locals: Vec<(&'a str, f32)>,
    /// Material after any rotation of the repetition.
    pub material: Option<&'a str>,
    /// Placement before the node's own transform: a reflection at the root
    /// of a mirrored twin, then the frame on a curve.
    pub pre: Mat4,
}

impl Instance<'_> {
    /// The document values extended with this instance's index variables.
    pub(crate) fn values<'v>(&self, values: &'v Parameters) -> std::borrow::Cow<'v, Parameters> {
        if self.locals.is_empty() {
            return std::borrow::Cow::Borrowed(values);
        }
        let mut scoped = values.clone();
        for (name, value) in &self.locals {
            scoped.insert((*name).to_owned(), *value);
        }
        std::borrow::Cow::Owned(scoped)
    }
}

#[derive(Clone, Default)]
struct Scope<'a> {
    repeats: Vec<(&'a str, usize)>,
    locals: Vec<(&'a str, f32)>,
    renames: Vec<(&'a str, &'a Rename)>,
}

struct Expander<'a, 'v> {
    doc: &'a Document,
    parents: BTreeMap<&'a str, Option<&'a str>>,
    values: &'v Parameters,
    children: BTreeMap<&'a str, Vec<&'a Node>>,
    out: Vec<Instance<'a>>,
}

fn reflection(axis: Axis) -> Mat4 {
    Mat4::from_scale(match axis {
        Axis::X => Vec3::new(-1., 1., 1.),
        Axis::Y => Vec3::new(1., -1., 1.),
        Axis::Z => Vec3::new(1., 1., -1.),
    })
}

fn frame(x: Vec3, y: Vec3, z: Vec3, point: Vec3) -> Mat4 {
    Mat4::from_cols(
        Vec4::from((x, 0.)),
        Vec4::from((y, 0.)),
        Vec4::from((z, 0.)),
        Vec4::from((point, 1.)),
    )
}

/// Local X along `tangent`, Z toward `normal`, Y completing a right-handed frame.
fn along_tangent(tangent: Vec3, normal: [f32; 3], point: Vec3) -> Result<Mat4> {
    let x = tangent
        .try_normalize()
        .ok_or_else(|| Error::document("a curve segment has zero length"))?;
    let n = Vec3::from_array(normal);
    let z = (n - x * n.dot(x))
        .try_normalize()
        .ok_or_else(|| Error::document("the curve runs along its normal; choose another normal"))?;
    Ok(frame(x, z.cross(x), z, point))
}

impl Spacing {
    fn fraction(self, k: usize, count: usize) -> f32 {
        match self {
            Spacing::Cells => (k as f32 + 0.5) / count as f32,
            Spacing::Ends if count == 1 => 0.5,
            Spacing::Ends => k as f32 / (count - 1) as f32,
        }
    }
}

impl Along {
    fn spacing(&self) -> Spacing {
        match self {
            Along::Line { spacing, .. }
            | Along::Arc { spacing, .. }
            | Along::Path { spacing, .. } => *spacing,
        }
    }

    /// The local frame at fraction `t` of the curve.
    fn frame(&self, t: f32, values: &Parameters) -> Result<Mat4> {
        match self {
            Along::Line {
                from,
                to,
                orient,
                normal,
                ..
            } => {
                let (a, b) = (vector(from, values)?, vector(to, values)?);
                let point = a.lerp(b, t);
                if *orient {
                    along_tangent(b - a, *normal, point)
                } else {
                    Ok(Mat4::from_translation(point))
                }
            }
            Along::Arc {
                center,
                radius,
                start,
                end,
                orient,
                ..
            } => {
                let r = scalar(radius, values)?;
                if r <= 0. {
                    return Err(Error::range("arc radius must be positive"));
                }
                let (a, b) = (scalar(start, values)?, scalar(end, values)?);
                let angle = (a + t * (b - a)).to_radians();
                let outward = Vec3::new(angle.cos(), angle.sin(), 0.);
                let point = vector(center, values)? + outward * r;
                if *orient {
                    Ok(frame(outward.cross(Vec3::Z), outward, Vec3::Z, point))
                } else {
                    Ok(Mat4::from_translation(point))
                }
            }
            Along::Path {
                points,
                orient,
                normal,
                ..
            } => {
                if !(2..=MAX_POINTS).contains(&points.len()) {
                    return Err(Error::range("a path needs 2 to 256 points"));
                }
                let points: Vec<Vec3> = points
                    .iter()
                    .map(|p| vector(p, values))
                    .collect::<Result<_>>()?;
                let lengths: Vec<f32> = points.windows(2).map(|w| w[0].distance(w[1])).collect();
                if lengths.iter().any(|l| *l <= 0.) {
                    return Err(Error::document("a path repeats a point"));
                }
                let total: f32 = lengths.iter().sum();
                let mut at = t * total;
                let mut segment = lengths.len() - 1;
                for (i, length) in lengths.iter().enumerate() {
                    if at <= *length || i == lengths.len() - 1 {
                        segment = i;
                        break;
                    }
                    at -= length;
                }
                let (a, b) = (points[segment], points[segment + 1]);
                let point = a.lerp(b, (at / lengths[segment]).clamp(0., 1.));
                if *orient {
                    along_tangent(b - a, *normal, point)
                } else {
                    Ok(Mat4::from_translation(point))
                }
            }
        }
    }
}

/// Replace the first `from` with `to`, also in the capitalized form.
fn rename_name(name: &str, rename: &Rename) -> String {
    if name.contains(&rename.from) {
        return name.replacen(&rename.from, &rename.to, 1);
    }
    let capital = |s: &str| {
        let mut chars = s.chars();
        chars.next().map_or(String::new(), |c| {
            c.to_uppercase().chain(chars).collect::<String>()
        })
    };
    let (from, to) = (capital(&rename.from), capital(&rename.to));
    if !from.is_empty() && name.contains(&from) {
        name.replacen(&from, &to, 1)
    } else {
        name.to_owned()
    }
}

impl<'a, 'v> Expander<'a, 'v> {
    fn scoped(&self, scope: &Scope<'a>) -> std::borrow::Cow<'v, Parameters> {
        if scope.locals.is_empty() {
            return std::borrow::Cow::Borrowed(self.values);
        }
        let mut values = self.values.clone();
        for (name, value) in &scope.locals {
            values.insert((*name).to_owned(), *value);
        }
        std::borrow::Cow::Owned(values)
    }

    /// A node, then its mirrored twin if it declares one.
    fn visit(&mut self, node: &'a Node, parent: Option<&str>, scope: &Scope<'a>) -> Result<()> {
        let Some(mirror) = &node.mirror else {
            return self.place(node, parent, scope, None);
        };
        if mirror.rename.from.is_empty() || mirror.rename.from == mirror.rename.to {
            return Err(Error::document(
                "mirror rename needs a nonempty `from` different from `to`",
            )
            .with_target(&node.id));
        }
        let mut original = scope.clone();
        let mut twin = scope.clone();
        twin.renames.push((&node.id, &mirror.rename));
        if let Some(side) = &mirror.side {
            self.check_local(side, scope, &node.id)?;
            original.locals.push((side.as_str(), 1.0));
            twin.locals.push((side.as_str(), -1.0));
        }
        self.place(node, parent, &original, None)?;
        self.place(node, parent, &twin, Some(mirror.axis))
    }

    /// A local variable name must be an identifier that hides no control,
    /// derived quantity or enclosing variable.
    fn check_local(&self, name: &str, scope: &Scope<'a>, node: &str) -> Result<()> {
        crate::vcl::identifier(name)?;
        if self.doc.parameters.contains_key(name)
            || self.doc.derived.contains_key(name)
            || scope.locals.iter().any(|(outer, _)| *outer == name)
        {
            return Err(Error::document(format!(
                "{name} reuses the name of a control, a derived quantity or an enclosing variable"
            ))
            .with_target(node));
        }
        Ok(())
    }

    /// The instances of a node, each followed by its subtree.
    fn place(
        &mut self,
        node: &'a Node,
        parent: Option<&str>,
        scope: &Scope<'a>,
        reflect: Option<Axis>,
    ) -> Result<()> {
        let pre = reflect.map_or(Mat4::IDENTITY, reflection);
        let Some(repeat) = &node.repeat else {
            return self.emit(node, parent, scope, pre, node.material.as_deref());
        };
        let values = self.scoped(scope);
        let count = scalar(&repeat.count, &values).map_err(|e| e.context("repeat count"))?;
        if count.fract() != 0.0 || !(0.0..=MAX_COUNT as f32).contains(&count) {
            return Err(Error::range(format!(
                "repeat count must be a whole number from 0 to {MAX_COUNT}, not {count}"
            ))
            .with_target(&node.id));
        }
        let count = count as usize;
        let name = repeat.index.as_str();
        self.check_local(name, scope, &node.id)?;
        for k in 0..count {
            let placed = match &repeat.along {
                Some(curve) => pre * curve.frame(curve.spacing().fraction(k, count), &values)?,
                None => pre,
            };
            let material = if repeat.materials.is_empty() {
                node.material.as_deref()
            } else {
                Some(repeat.materials[k % repeat.materials.len()].as_str())
            };
            let mut inner = scope.clone();
            inner.repeats.push((&node.id, k));
            inner.locals.push((name, k as f32));
            self.emit(node, parent, &inner, placed, material)?;
        }
        Ok(())
    }

    fn emit(
        &mut self,
        node: &'a Node,
        parent: Option<&str>,
        scope: &Scope<'a>,
        pre: Mat4,
        material: Option<&'a str>,
    ) -> Result<()> {
        let suffix: String = scope.repeats.iter().map(|(_, k)| format!("_{k}")).collect();
        let mut id = format!("{}{suffix}", node.id);
        // Generated parts are told apart by name too: `Voussoir 3`.
        let mut name = format!("{}{}", node.name, suffix.replace('_', " "));
        for (_, rename) in &scope.renames {
            if !id.contains(&rename.from) {
                return Err(Error::document(format!(
                    "the mirrored ID {id} does not contain `{}`; every ID in a mirrored subtree must",
                    rename.from
                ))
                .with_target(&node.id));
            }
            id = id.replacen(&rename.from, &rename.to, 1);
            name = rename_name(&name, rename);
        }
        crate::vcl::identifier(&id)
            .map_err(|e| e.context(format_args!("generated from {}", node.id)))?;
        if self.out.len() >= MAX_PARTS {
            return Err(Error::limit(format!(
                "repetition and mirroring would create more than {MAX_PARTS} parts"
            ))
            .with_target(&node.id));
        }
        let mut relations = node.relations.clone();
        for relation in &mut relations {
            relation.resolve(|target| {
                // A literal generated ID is already absolute. For a template
                // apply only frames whose subtree contains both endpoints.
                let mut ancestors = BTreeSet::new();
                let mut current = target;
                while let Some(parent) = self.parents.get(current) {
                    ancestors.insert(current);
                    let Some(parent) = parent else { break };
                    current = parent;
                }
                let mut resolved = target.to_owned();
                for (root, k) in &scope.repeats {
                    if ancestors.contains(root) {
                        resolved.push_str(&format!("_{k}"));
                    }
                }
                for (root, rename) in &scope.renames {
                    if ancestors.contains(root) {
                        resolved = resolved.replacen(&rename.from, &rename.to, 1);
                    }
                }
                resolved
            });
        }
        self.out.push(Instance {
            relations,
            id: id.clone(),
            name,
            parent: parent.map(str::to_owned),
            node,
            locals: scope.locals.clone(),
            material,
            pre,
        });
        let children = self
            .children
            .get(node.id.as_str())
            .cloned()
            .unwrap_or_default();
        for child in children {
            self.visit(child, Some(&id), scope)?;
        }
        Ok(())
    }
}

/// Whether a document needs the expansion at all.
pub(crate) fn generates(doc: &Document) -> bool {
    doc.parts
        .iter()
        .any(|n| n.repeat.is_some() || n.mirror.is_some())
}

impl Document {
    /// The parts this document declares after repetition and mirroring, in
    /// order, each after its parent. `values` are the document's values, as
    /// [`Document::values`] returns them.
    ///
    /// A node whose parent names a generated part, such as `stone_3`, is
    /// attached to that part alone.
    pub fn instances(&self, values: &Parameters) -> Result<Vec<Instance<'_>>> {
        let declared: BTreeSet<&str> = self.parts.iter().map(|n| n.id.as_str()).collect();
        let mut children: BTreeMap<&str, Vec<&Node>> = BTreeMap::new();
        let mut roots = Vec::new();
        let mut attached = Vec::new();
        for node in &self.parts {
            match node.parent.as_deref() {
                None => roots.push(node),
                Some(parent) if declared.contains(parent) => {
                    children.entry(parent).or_default().push(node)
                }
                Some(_) => attached.push(node),
            }
        }
        // Every declared node hangs from a root or from a generated part;
        // the others form a parent cycle.
        let mut reached: BTreeSet<&str> = BTreeSet::new();
        let mut pending: Vec<&str> = roots
            .iter()
            .chain(&attached)
            .map(|n| n.id.as_str())
            .collect();
        while let Some(id) = pending.pop() {
            if reached.insert(id) {
                pending.extend(
                    children
                        .get(id)
                        .into_iter()
                        .flatten()
                        .map(|n| n.id.as_str()),
                );
            }
        }
        if let Some(node) = self.parts.iter().find(|n| !reached.contains(n.id.as_str())) {
            return Err(Error::document("cycle in part hierarchy").with_target(&node.id));
        }
        let mut expander = Expander {
            doc: self,
            parents: self
                .parts
                .iter()
                .map(|n| (n.id.as_str(), n.parent.as_deref()))
                .collect(),
            values,
            children,
            out: Vec::new(),
        };
        for root in roots {
            expander.visit(root, None, &Scope::default())?;
        }
        // Nodes attached to generated parts, possibly to each other.
        while !attached.is_empty() {
            let before = attached.len();
            let mut pending = Vec::new();
            for node in attached {
                let parent = node.parent.as_deref().unwrap_or_default();
                if expander.out.iter().any(|i| i.id == parent) {
                    expander.visit(node, Some(parent), &Scope::default())?;
                } else {
                    pending.push(node);
                }
            }
            if pending.len() == before {
                let node = pending[0];
                return Err(
                    Error::not_found("parent", node.parent.as_deref().unwrap_or_default())
                        .context(&node.id),
                );
            }
            attached = pending;
        }
        let mut seen = BTreeSet::new();
        for instance in &expander.out {
            if !seen.insert(instance.id.as_str()) || instance.id == self.id {
                return Err(Error::document(format!("duplicate id {}", instance.id))
                    .with_target(&instance.id));
            }
        }
        let meshes: BTreeMap<_, _> = expander
            .out
            .iter()
            .map(|part| (part.id.as_str(), part.node.shape.is_some()))
            .collect();
        for part in &expander.out {
            let mut targets = BTreeSet::new();
            for target in part.relations.iter().filter_map(crate::Relation::target) {
                if target == part.id || !targets.insert(target) {
                    return Err(Error::document("self or duplicate expanded relation")
                        .with_target(&part.id));
                }
                match meshes.get(target) {
                    Some(true) => {}
                    Some(false) => {
                        return Err(
                            Error::document("relation target must have a mesh").with_target(target)
                        );
                    }
                    None => {
                        return Err(Error::not_found("relation target", target).context(&part.id));
                    }
                }
            }
        }
        Ok(expander.out)
    }

    /// The declared node a scene part comes from: its own ID, or the node a
    /// repetition or mirror generated it from.
    pub fn template_of(&self, id: &str) -> Option<String> {
        if self.parts.iter().any(|n| n.id == id) {
            return Some(id.to_owned());
        }
        let values = self.values().ok()?;
        self.instances(&values)
            .ok()?
            .into_iter()
            .find(|i| i.id == id)
            .map(|i| i.node.id.clone())
    }
}
