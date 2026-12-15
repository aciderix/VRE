//! Recover repeated component outlines using one seed and a symmetry axis.
//! Registration uses the reference RGB only. Oblique views are reserved for depth.
use super::*;

#[derive(Clone, Copy, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "lowercase")]
enum Kind {
    Rotation,
    Mirror,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Pattern {
    seed: String,
    kind: Kind,
    pivot: [f32; 2],
    #[serde(default)]
    presentation: Vec<Placement>,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Placement {
    id: String,
    explode: [f32; 3],
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Study {
    pub recipe: Recipe,
    pub patterns: Vec<Pattern>,
}

#[derive(Clone, Copy)]
pub(super) struct Transform {
    pub id: usize,
    pivot: Vec2,
    basis: glam::Mat2,
    delta: Vec2,
}
impl Transform {
    pub fn to(self, p: Vec2) -> Vec2 {
        self.pivot + self.basis * (p - self.pivot) + self.delta
    }
    pub fn inverse(self, p: Vec2) -> Vec2 {
        self.pivot + self.basis.transpose() * (p - self.pivot - self.delta)
    }
}
pub(super) struct Found {
    pub job: Recipe,
    pub groups: Vec<Vec<Transform>>,
    pub report: Value,
}
fn gray(v: &View, i: usize) -> f32 {
    let c = &v.rgb[3 * i..3 * i + 3];
    0.299 * c[0] as f32 + 0.587 * c[1] as f32 + 0.114 * c[2] as f32
}
struct Template {
    samples: Vec<(Vec2, f32)>,
    energy: f32,
    center: Vec2,
    radius: f32,
}
impl Template {
    fn new(v: &View, seed: &Piece) -> Result<Self> {
        let [a, b, c, d] = bounds(seed);
        let center = Vec2::new((a + c) as f32, (b + d) as f32) * 0.5;
        let size = (c - a).max(d - b);
        require(
            (6..=384).contains(&size),
            "choose a compact pattern seed of 6..384 pixels",
        )?;
        let halo = (size / 7).clamp(4, 16);
        let stride = ((size + 2 * halo) / 23).max(1);
        let mut samples = vec![];
        for y in (b.saturating_sub(halo)..(d + halo).min(v.h)).step_by(stride) {
            for x in (a.saturating_sub(halo)..(c + halo).min(v.w)).step_by(stride) {
                samples.push((Vec2::new(x as f32, y as f32), gray(v, y * v.w + x)));
            }
        }
        let avg = samples.iter().map(|p| p.1).sum::<f32>() / samples.len() as f32;
        for q in &mut samples {
            q.1 -= avg;
        }
        let energy = samples.iter().map(|p| p.1 * p.1).sum::<f32>();
        Ok(Self {
            samples,
            energy,
            center,
            radius: size as f32 * 0.39,
        })
    }
    fn score(&self, v: &View, t: Transform) -> f32 {
        if self.energy < self.samples.len() as f32 * 36. {
            return -1.;
        }
        let (mut y, mut yy, mut xy) = (0., 0., 0.);
        for &(p, x) in &self.samples {
            let Some(k) = v.index(t.to(p)) else {
                return -1.;
            };
            let b = gray(v, k);
            y += b;
            yy += b * b;
            xy += b * x;
        }
        let var = yy - y * y / self.samples.len() as f32;
        if var < self.samples.len() as f32 * 36. {
            return -1.;
        }
        (xy / (var * self.energy).sqrt()).clamp(-1., 1.)
    }
    fn register(&self, v: &View, mut t: Transform) -> (Transform, f32) {
        let mut best = (t, -1.);
        for stride in [3, 1] {
            let origin = best.0.delta;
            let r = if stride == 3 { 4 } else { 2 };
            for y in -r..=r {
                for x in -r..=r {
                    t.delta = origin + Vec2::new((x * stride) as f32, (y * stride) as f32);
                    let score = self.score(v, t) - 0.00042 * t.delta.length_squared();
                    if score > best.1 {
                        best = (t, score);
                    }
                }
            }
        }
        (best.0, self.score(v, best.0))
    }
}
fn discover(
    seed: &Piece,
    rule: &Pattern,
    v: &View,
    cancel: &AtomicBool,
) -> Result<Vec<(Transform, f32)>> {
    let pivot = Vec2::from(rule.pivot);
    require(v.index(pivot).is_some(), "pattern pivot outside reference")?;
    let template = Template::new(v, seed)?;
    let identity = Transform {
        id: 0,
        pivot,
        basis: glam::Mat2::IDENTITY,
        delta: Vec2::ZERO,
    };
    let mut best = vec![(identity, 1.)];
    let last = if rule.kind == Kind::Mirror { 2 } else { 8 };
    for n in 2..=last {
        checkpoint(cancel)?;
        let mut candidate = vec![(identity, 1.)];
        for i in 1..n {
            let basis = if rule.kind == Kind::Mirror {
                glam::Mat2::from_diagonal(Vec2::new(-1., 1.))
            } else {
                glam::Mat2::from_angle(std::f32::consts::TAU * i as f32 / n as f32)
            };
            let (t, s) = template.register(v, Transform { basis, ..identity });
            if s < 0.44
                || candidate.iter().any(|(q, _)| {
                    q.to(template.center).distance(t.to(template.center)) < template.radius * 2.
                })
            {
                break;
            }
            candidate.push((t, s));
        }
        // Prefer a complete orbit. A four-fold motif is also two-fold.
        if candidate.len() == n {
            best = candidate;
        }
    }
    Ok(best)
}

pub(super) fn expand(v: &View, study: &Study, cancel: &AtomicBool) -> Result<Found> {
    let mut job = study.recipe.clone();
    job.validate(v.w, v.h)?;
    require(study.patterns.len() <= 8, "at most eight patterns")?;
    job.pieces.clear();
    let mut groups = vec![];
    let mut matches = vec![];
    for seed in &study.recipe.pieces {
        let Some(rule) = study.patterns.iter().find(|r| r.seed == seed.id) else {
            job.pieces.push(seed.clone());
            continue;
        };
        let orbit = discover(seed, rule, v, cancel)?;
        let mut group = vec![];
        let mut instances = vec![];
        for (i, (mut t, score)) in orbit.into_iter().enumerate() {
            let mut part = seed.clone();
            if i > 0 {
                part.id = format!("{}-{}", part.id, i + 1);
                if let Some(slot) = rule.presentation.get(i - 1) {
                    part.id = slot.id.clone();
                    part.explode = slot.explode;
                }
                for p in part
                    .outline
                    .iter_mut()
                    .chain(part.holes.iter_mut().flatten())
                {
                    *p = t.to((*p).into()).to_array();
                }
            }
            t.id = job.pieces.len() + 1;
            instances.push(json!({"id":part.id,"correlation":score,"translation_px":t.delta.to_array(),"matrix_columns":t.basis.to_cols_array()}));
            job.pieces.push(part);
            group.push(t);
        }
        matches.push(json!({"seed":rule.seed,"kind":rule.kind,"pivot":rule.pivot,"order":group.len(),"instances":instances}));
        if group.len() > 1 {
            groups.push(group);
        }
    }
    require(
        matches.len() == study.patterns.len(),
        "missing or duplicate pattern seed",
    )?;
    job.validate(v.w, v.h)?;
    let report = json!({"operation":"patterns.v1","groups":matches,"recipe":job});
    Ok(Found {
        job,
        groups,
        report,
    })
}
pub fn patterns(parent: &Path, study: &Study, cancel: &AtomicBool) -> Result<Value> {
    checkpoint(cancel)?;
    let doc = open_project(parent)?;
    require(
        doc["source"]["sha256"] == study.recipe.source_sha256
            && doc["summary"]["asset"] == study.recipe.asset,
        "wrong pattern source",
    )?;
    let views: Vec<Report> = serde_json::from_value(doc["views"].clone())?;
    let r = views
        .iter()
        .find(|r| r.frame == study.recipe.frame)
        .ok_or_else(|| Error::Invalid("unknown reference".into()))?;
    Ok(expand(&load(parent, r)?, study, cancel)?.report)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn fixture() -> (View, Piece, Pattern) {
        let size = 160;
        let v = View {
            frame: 0,
            time: 0.,
            yaw: 0.,
            cam: Camera::new(size, size, 0., &Settings::default()),
            w: size,
            h: size,
            rgb: vec![10; size * size * 3],
            grey: vec![],
            z: vec![],
            sdf: vec![],
        };
        let seed = Piece {
            id: "gem".into(),
            outline: vec![[116., 72.], [132., 72.], [132., 88.], [116., 88.]],
            holes: vec![],
            detail: 0.8,
            max_thickness: None,
            inset: Some(0.01),
            explode: [0.; 3],
        };
        let rule = Pattern {
            seed: "gem".into(),
            kind: Kind::Rotation,
            pivot: [80., 80.],
            presentation: vec![],
        };
        (v, seed, rule)
    }
    #[test]
    fn fourfold_orbit_and_rejection_of_textureless_seed() {
        let (mut v, s, r) = fixture();
        let stop = AtomicBool::new(false);
        assert_eq!(discover(&s, &r, &v, &stop).unwrap().len(), 1);
        for x in 116..133 {
            for y in 72..89 {
                let c = ((x * 43 + y * 67 + x * y * 3) % 251) as u8;
                let (mut a, mut b) = (x, y);
                for _ in 0..4 {
                    let i = 3 * (b * v.w + a);
                    v.rgb[i..i + 3].fill(c);
                    (a, b) = (160 - b, a);
                }
            }
        }
        let matches = discover(&s, &r, &v, &stop).unwrap();
        assert_eq!(matches.len(), 4);
        for (t, c) in matches {
            assert!(c > 0.999);
            let u = Vec2::new(119., 78.);
            assert!(t.inverse(t.to(u)).distance(u) < 1e-4);
        }
    }
    #[test]
    fn studies_round_trip() {
        for file in fs::read_dir("experiments").unwrap() {
            let s: Study =
                serde_json::from_slice(&fs::read(file.unwrap().path()).unwrap()).unwrap();
            let copy: Study = serde_json::from_value(serde_json::to_value(&s).unwrap()).unwrap();
            assert_eq!(copy.patterns.len(), s.patterns.len());
            copy.recipe.validate(1920, 1080).unwrap();
        }
    }
}
