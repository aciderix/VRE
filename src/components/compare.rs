//! Compare two versioned assemblies on the same rays and source frames.
use super::*;
use refine::{error, rgb, sample, visible, xy};
struct Input {
    ids: Vec<u8>,
    z: Vec<f32>,
    names: Vec<String>,
    used: Vec<String>,
    digest: String,
}
impl Input {
    fn new(dir: &Path, project_hash: &str, r: &Report) -> Result<Self> {
        let doc = open(dir)?;
        require(
            doc["history"][0]["parent_project_sha256"] == project_hash
                && doc["reference"]["frame"] == r.frame
                && doc["reference"]["size"] == json!(r.size),
            "different reconstruction or anchor",
        )?;
        let ids = image(&dir.join("part.png"), r.size, 1)?;
        let z = image(&dir.join("depth.png"), r.size, 2)?
            .as_chunks::<2>()
            .0
            .iter()
            .map(|&s| u16::from_be_bytes(s) as f32 / 20000.)
            .collect();
        let names: Vec<_> = doc["summary"]["parts"]
            .as_array()
            .unwrap()
            .iter()
            .map(|p| p["id"].as_str().unwrap().to_owned())
            .collect();
        require(
            ids.iter().all(|&id| id as usize <= names.len()),
            "invalid component map",
        )?;
        let used = doc["inputs"]
            .as_array()
            .ok_or_else(|| Error::Invalid("missing inputs".into()))?
            .iter()
            .map(|q| q["id"].as_str().unwrap_or_default().to_owned())
            .collect();
        Ok(Self {
            ids,
            z,
            names,
            used,
            digest: digest(&dir.join("assembly.json"))?,
        })
    }
}
#[derive(Clone, Copy, Default)]
struct Errors {
    n: usize,
    d: [f64; 2],
    c: [f64; 2],
}
impl Errors {
    fn add(&mut self, values: [(f32, f32); 2]) {
        self.n += 1;
        for (i, (d, c)) in values.into_iter().enumerate() {
            self.d[i] += d as f64;
            self.c[i] += c as f64;
        }
    }
    fn report(self) -> Value {
        let mean = |x: f64| (self.n > 0).then(|| x / self.n as f64);
        json!({"samples":self.n,"depth_before":mean(self.d[0]),"depth_after":mean(self.d[1]),"rgb_before":mean(self.c[0]),"rgb_after":mean(self.c[1])})
    }
}
/// Validate the same front samples against frames unused by either assembly stage.
pub fn compare(parent: &Path, before: &Path, after: &Path, cancel: &AtomicBool) -> Result<Value> {
    checkpoint(cancel)?;
    let doc = open_project(parent)?;
    let hash = digest(&parent.join("project.json"))?;
    let target = open(after)?;
    let anchor: Report = serde_json::from_value(target["reference"].clone())?;
    let frames: Vec<Report> = serde_json::from_value(doc["views"].clone())?;
    let r = frames
        .iter()
        .find(|r| r.id == anchor.id)
        .ok_or_else(|| Error::Invalid("unknown reference".into()))?;
    let a = Input::new(before, &hash, r)?;
    let b = Input::new(after, &hash, r)?;
    let v = load(parent, r)?;
    let mut total = Errors::default();
    let mut components = vec![Errors::default(); b.names.len()];
    let mut reports = vec![];
    for frame in &frames {
        checkpoint(cancel)?;
        if frame.id == r.id
            || a.used.contains(&frame.id)
            || b.used.contains(&frame.id)
            || !(0.43..0.98).contains(&frame.camera()?.eye.dot(v.cam.eye))
        {
            continue;
        }
        require(frame.size == r.size, "comparison size mismatch")?;
        let q = load(parent, frame)?;
        let mut stats = Errors::default();
        for (i, &id) in b.ids.iter().enumerate() {
            if id == 0 || a.ids[i] == 0 {
                continue;
            }
            let metrics = |z: f32| -> Option<(f32, f32)> {
                let p = unproject(v.cam, xy(i, v.w), z);
                if !visible(&q, p) {
                    return None;
                }
                let uv = q.cam.project(p);
                let d = (q.cam.depth(p) - q.z[q.index(uv)?]).abs();
                Some((d, error(rgb(&v, i), sample(&q, uv)?)))
            };
            if let (Some(left), Some(right)) = (metrics(a.z[i]), metrics(b.z[i])) {
                for entry in [&mut total, &mut stats, &mut components[id as usize - 1]] {
                    entry.add([left, right]);
                }
            }
        }
        reports.push(json!({"frame":frame.frame,"yaw_deg":frame.yaw_deg,"errors":stats.report()}));
    }
    let parts: Vec<_> = b
        .names
        .iter()
        .enumerate()
        .map(|(i, id)| {
            let old = a.names.iter().position(|name| name == id);
            let overlap = old.map(|j| {
                let (mut union, mut intersection) = (0, 0);
                for (&u, &v) in a.ids.iter().zip(&b.ids) {
                    let (l, r) = (u as usize == j + 1, v as usize == i + 1);
                    union += usize::from(l || r);
                    intersection += usize::from(l && r);
                }
                intersection as f64 / union.max(1) as f64
            });
            json!({"id":id,"mask_iou":overlap,"errors":components[i].report()})
        })
        .collect();
    Ok(
        json!({"operation":"compare.v1","asset":doc["summary"]["asset"],"before_sha256":a.digest,"after_sha256":b.digest,"views":reports,"parts":parts,"total":total.report(),"scope":"paired visible pixels, shared parent, oblique views omitted by both component stages"}),
    )
}
