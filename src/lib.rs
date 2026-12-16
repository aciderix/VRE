//! CPU turntable reconstruction. Project space is relative, right-handed, Y up.
mod align;
pub mod components;
mod depth;
pub use depth::{Device, predict, sharpen};
mod export;
mod fusion;
mod motion;
pub use motion::calibrate;
mod render;
mod stereo;
mod surface;
mod video;
use glam::{Vec2, Vec3};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    fs, io,
    path::Path,
    sync::atomic::{AtomicBool, Ordering},
};

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("I/O: {0}")]
    Io(#[from] io::Error),
    #[error("JSON: {0}")]
    Json(#[from] serde_json::Error),
    #[error("PNG: {0}")]
    Png(#[from] png::EncodingError),
    #[error("Invalid input: {0}")]
    Invalid(String),
    #[error("Video: {0}")]
    Video(String),
    #[error("PNG read: {0}")]
    Decode(#[from] png::DecodingError),
    #[error("Cancelled")]
    Cancelled,
}
pub type Result<T> = std::result::Result<T, Error>;
fn require(ok: bool, msg: &str) -> Result<()> {
    if ok {
        Ok(())
    } else {
        Err(Error::Invalid(msg.into()))
    }
}
fn checkpoint(cancel: &AtomicBool) -> Result<()> {
    if cancel.load(Ordering::Relaxed) {
        Err(Error::Cancelled)
    } else {
        Ok(())
    }
}
#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct Region {
    pub id: String,
    pub min: [f32; 3],
    pub max: [f32; 3],
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub outline_xy: Vec<[f32; 2]>,
}
impl Region {
    // Winding-independent polygon selection clipped by a 3D bounding box.
    fn contains(&self, p: Vec3) -> bool {
        if !p.cmpge(self.min.into()).all() || !p.cmple(self.max.into()).all() {
            return false;
        }
        let Some(&start) = self.outline_xy.last() else {
            return true;
        };
        let [mut x0, mut y0] = start;
        let mut inside = false;
        for &[x1, y1] in &self.outline_xy {
            if (y1 > p.y) != (y0 > p.y) && p.x < x0 + (p.y - y0) * (x1 - x0) / (y1 - y0) {
                inside = !inside;
            }
            (x0, y0) = (x1, y1);
        }
        inside
    }
}
#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(default, deny_unknown_fields)]
pub struct Settings {
    pub name: String,
    pub grid: usize,
    pub height: usize,
    pub views: usize,
    pub anchors: Vec<[f32; 2]>,
    pub elevation: f32,
    pub center: [f32; 2],
    pub threshold: u8,
    pub closing: usize,
    pub trim: usize,
    pub stereo: bool,
    pub align: bool,
    pub solid_rows: bool,
    pub floor_y: f32,
    pub parts: Vec<Region>,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            name: "subject".into(),
            grid: 176,
            height: 720,
            views: 24,
            anchors: vec![],
            elevation: 0.,
            center: [0.5, 0.5],
            threshold: 38,
            closing: 2,
            trim: 1,
            stereo: true,
            align: true,
            solid_rows: false,
            floor_y: 1.,
            parts: vec![],
        }
    }
}
fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 64
        && id
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"_-".contains(&c))
}
impl Settings {
    pub fn validate(&self) -> Result<()> {
        require((0.2..=1.0).contains(&self.floor_y), "floor_y 0.2..1")?;
        require(
            self.name != "body" && valid_id(&self.name),
            "invalid asset id",
        )?;
        require(
            (48..=352).contains(&self.grid)
                && (128..=1080).contains(&self.height)
                && (8..=48).contains(&self.views),
            "grid 48..352, height 128..1080, views 8..48",
        )?;
        require(
            self.threshold > 0 && self.closing <= 12 && self.trim <= self.views / 6,
            "threshold 1..255, closing <=12, trim <= views/6",
        )?;
        require(
            self.elevation.abs() <= 40. && self.center.iter().all(|x| (0.1..=0.9).contains(x)),
            "invalid elevation or center",
        )?;
        if !self.anchors.is_empty() {
            require(
                (2..=128).contains(&self.anchors.len())
                    && self.anchors.iter().all(|[f, a]| {
                        (0.0..=99999.).contains(f) && f.fract() == 0. && a.abs() <= 360.
                    }),
                "anchors require integer frame and yaw in degrees",
            )?;
            let span = self.anchors.last().unwrap()[1] - self.anchors[0][1];
            require(
                (150.0..=360.0).contains(&span.abs())
                    && self
                        .anchors
                        .windows(2)
                        .all(|p| p[1][0] > p[0][0] && (p[1][1] - p[0][1]) * span > 0.),
                "expected a monotone 150..360 degree turn",
            )?;
        }
        require(self.parts.len() <= 32, "too many regions")?;
        for (i, r) in self.parts.iter().enumerate() {
            require(
                (r.outline_xy.is_empty()
                    || ((3..=128).contains(&r.outline_xy.len())
                        && r.outline_xy.iter().flatten().all(|x| x.abs() <= 1.)))
                    && valid_id(&r.id)
                    && r.id != "body"
                    && r.id != self.name
                    && self.parts[..i].iter().all(|q| q.id != r.id)
                    && (0..3).all(|j| r.min[j] >= -1. && r.max[j] <= 1. && r.min[j] < r.max[j]),
                "invalid region or duplicate id",
            )?;
        }
        Ok(())
    }
}
fn digest(p: &Path) -> Result<String> {
    let mut h = Sha256::new();
    use std::io::Read;
    let mut file = fs::File::open(p)?;
    let mut buf = [0; 65536];
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    Ok(h.finalize().iter().map(|b| format!("{b:02x}")).collect())
}
/// Accept a plain recipe or a calibration response bound to this video.
pub fn settings_from_json(input: &Path, data: &[u8]) -> Result<Settings> {
    let value: Value = serde_json::from_slice(data)?;
    let c: Settings = if value["operation"] == "calibrate.v1" {
        require(
            value["source_sha256"] == digest(input)?,
            "calibration belongs to another video",
        )?;
        serde_json::from_value(value["settings"].clone())?
    } else {
        serde_json::from_slice(data)?
    };
    c.validate()?;
    Ok(c)
}
/// Validate a job without decoding the video or writing any artifacts.
pub fn plan(input: &Path, c: &Settings) -> Result<Value> {
    c.validate()?;
    let video = video::probe(input)?;
    let poses = video::sample(&video, c)?;
    Ok(
        json!({"operation":"reconstruct.v1","video":video,"settings":c,"frame_yaw":poses,"grid_samples":c.grid.pow(3),"effect":"create new project directory","scale":"relative"}),
    )
}
/// Publish a new immutable reconstruction. Never replace an existing project.
pub fn reconstruct(
    input: &Path,
    output: &Path,
    c: &Settings,
    cancel: &AtomicBool,
) -> Result<Value> {
    checkpoint(cancel)?;
    c.validate()?;
    transaction(output, cancel, |stage| {
        run(input, stage, c, cancel, None, false)
    })
}
fn transaction(
    output: &Path,
    cancel: &AtomicBool,
    apply: impl FnOnce(&Path) -> Result<Value>,
) -> Result<Value> {
    checkpoint(cancel)?;
    require(!output.try_exists()?, "destination exists")?;
    let parent = output.parent().unwrap_or(Path::new("."));
    let stage = parent.join(format!(
        ".vre-{}-{}.tmp",
        std::process::id(),
        output.file_name().unwrap_or_default().to_string_lossy()
    ));
    fs::create_dir(&stage)?;
    let result = apply(&stage).and_then(|summary| {
        checkpoint(cancel)?;
        require(!output.try_exists()?, "destination exists")?;
        fs::rename(&stage, output)?;
        Ok(summary)
    });
    if result.is_err() {
        let _ = fs::remove_dir_all(stage);
    }
    result
}
/// Fuse a verified bundle into a fresh reconstruction of its source video.
pub fn fuse(input: &Path, bundle: &Path, output: &Path, cancel: &AtomicBool) -> Result<Value> {
    let b = depth::Bundle::read(bundle)?;
    transaction(output, cancel, |dir| {
        run(input, dir, &b.settings, cancel, Some((&b, bundle)), false)
    })
}
/// Projective TSDF fusion with a multiresolution normal lattice.
pub fn tsdf(input: &Path, bundle: &Path, output: &Path, cancel: &AtomicBool) -> Result<Value> {
    let b = depth::Bundle::read(bundle)?;
    transaction(output, cancel, |dir| {
        run(input, dir, &b.settings, cancel, Some((&b, bundle)), true)
    })
}
fn run(
    input: &Path,
    dir: &Path,
    c: &Settings,
    cancel: &AtomicBool,
    prior: Option<(&depth::Bundle, &Path)>,
    hq: bool,
) -> Result<Value> {
    let meta = video::probe(input)?;
    let poses = video::sample(&meta, c)?;
    let sha = digest(input)?;
    if let Some((b, _)) = prior {
        require(sha == b.source_sha256, "wrong video for depth bundle")?;
    }
    let mut views = video::decode(input, &meta, c, &poses, cancel)?;
    checkpoint(cancel)?;
    if c.align {
        align::fit(&mut views, c, cancel)?;
    }
    let mut mesh = surface::carve(&views, c, cancel)?;
    let mut stereo_hits = 0;
    if c.stereo {
        render::depths(&mut views, &mesh, cancel)?;
        stereo_hits = stereo::refine(&mut mesh, &views, c.grid, cancel)?;
    }
    render::depths(&mut views, &mesh, cancel)?;
    let fusion = if let Some((b, path)) = prior {
        let f = if hq {
            fusion::tsdf::apply(&mut mesh, &mut views, b, path, dir, cancel)?
        } else {
            fusion::apply(&mut mesh, &views, b, path, dir, cancel)?
        };
        render::depths(&mut views, &mesh, cancel)?;
        Some(f)
    } else {
        None
    };
    let labels = export::assign(&mesh, &views, c, cancel)?;
    export::ply(dir, &mesh, &labels)?;
    let parts = export::glb(dir, &mesh, &views, &labels, c, cancel)?;
    let reports: Vec<_> = views
        .par_iter()
        .map(|view| {
            checkpoint(cancel)?;
            render::maps(dir, view, &mesh, &views, &labels, c, fusion.as_ref())
        })
        .collect::<Result<_>>()?;
    let mean = reports.iter().map(|r| r.iou).sum::<f32>() / views.len() as f32;
    let mut warnings = vec![
        "relative_scale",
        "uncalibrated_orthographic",
        "silhouette_concavities_unknown",
        "generated_view_drift_and_reflections_possible",
        "inspect_top_and_underside",
    ];
    if (poses.last().unwrap().1 - poses[0].1).abs() < 300. {
        warnings.push("partial_rotation");
    }
    if reports.iter().any(|r| r.iou < 0.85) {
        warnings.push("weak_silhouette_fit");
    }
    if reports.iter().any(|r| r.clipped) {
        warnings.push("check_frame_boundary");
    }
    if c.stereo && stereo_hits * 20 < mesh.p.len() {
        warnings.push("sparse_stereo_matches");
    }
    let unsupported = labels.iter().filter(|l| l.view.is_none()).count();
    if unsupported > 0 {
        warnings.push("untextured_faces");
    }
    let topology = mesh.topology();
    if topology["irregular_edges"] != 0 || topology["degenerate"] != 0 {
        warnings.push("check_topology");
    }
    if parts.iter().any(|part| part["triangles"] == 0) {
        warnings.push("empty_selection");
    }
    if let Some(f) = &fusion {
        if f.stats["aligned_maps"] != views.len() {
            warnings.push("neural_views_rejected");
        }
        if f.stats["adjusted_vertices"] == 0 {
            warnings.push("no_neural_consensus");
        }
        if f.stats["held_out_relief"]
            .as_array()
            .unwrap()
            .iter()
            .any(|r| r["mae_after"].as_f64() > r["mae_before"].as_f64())
        {
            warnings.push("check_held_out_relief");
        }
    }
    let mut summary = json!({"asset":c.name,"surface_topology":topology,"views":views.len(),"vertices":mesh.p.len(),"triangles":mesh.t.len(),"mean_mask_iou":mean,"stereo_matches":stereo_hits,"untextured_faces":unsupported,"parts":parts,"warnings":warnings});
    if let Some(f) = &fusion {
        summary["fusion"] = f.stats.clone();
    }
    let mut manifest = json!({"schema_version":1,"engine":env!("CARGO_PKG_VERSION"),"summary":summary,
 "history":[{"id":"op-1","operation":"reconstruct.v1","settings":c,"source_sha256":sha}],
 "source":{"id":"video-1","filename":input.file_name().unwrap_or_default().to_string_lossy(),"sha256":sha,"metadata":meta},
 "camera":{"projection":"orthographic","calibration":"assumed","scale":"relative_frame_height","axes":"RH Y up +Z toward camera at yaw 0","eye_distance":1.5,"pixel_origin":"top left pixel center"},
 "scene":{"id":"scene-1","geometry":"inferred","parts":"designed face selections","surface":"surface.ply","surface_sha256":digest(&dir.join("surface.ply"))?,"mesh":"model.glb","sha256":digest(&dir.join("model.glb"))?},
 "maps":{"part":"1-based summary.parts index, 0 background","texture_view":"1-based views index, 0 unsupported or background","depth":"relative z distance to camera = PNG16/20000, 0 background","normal":"world xyz = RGB/127.5 - 1","support":"number of visible foreground source views, raw uint8","stereo":"interpolated accepted-match indicator, 0..255"},
 "views":reports});
    if let Some(f) = fusion {
        if hq {
            manifest["maps"]["influence"] = json!(
                "R=primary view index+1 from largest barycentric vertex, G=weight share x255, B=foreground"
            );
            manifest["maps"]["offset"] =
                json!("signed displacement=(PNG16-32768)/500000, 0 background");
            manifest["camera"]["calibration"] = json!("orthographic prior, see camera_updates");
        }
        manifest["history"].as_array_mut().unwrap().push(f.history);
        manifest["maps"]["neural"] = json!(
            "relative inverse depth 1..65535, 0 background. See alignment.json for raw range."
        );
        manifest["maps"]["fusion"] = json!(
            "R=interpolated inlier views, G=conflict weight x255, B=128 + signed normal offset x5000"
        );
    }
    fs::write(
        dir.join("project.json"),
        serde_json::to_vec_pretty(&manifest)?,
    )?;
    Ok(summary)
}
fn open_project(dir: &Path) -> Result<Value> {
    let path = dir.join("project.json");
    require(path.metadata()?.len() < 2_000_000, "oversized manifest")?;
    let doc: Value = serde_json::from_slice(&fs::read(path)?)?;
    require(
        doc["schema_version"] == 1 && doc["history"][0]["operation"] == "reconstruct.v1",
        "unsupported schema or history",
    )?;
    let c: Settings = serde_json::from_value(doc["history"][0]["settings"].clone())?;
    c.validate()?;
    require(
        doc["scene"]["sha256"] == digest(&dir.join("model.glb"))?,
        "GLB hash mismatch",
    )?;
    require(
        doc["scene"]["surface_sha256"] == digest(&dir.join("surface.ply"))?,
        "PLY hash mismatch",
    )?;
    require(
        doc["summary"].is_object() && doc["views"].as_array().is_some_and(|v| v.len() == c.views),
        "incomplete manifest",
    )?;
    Ok(doc)
}

/// Check the version and mesh hash, then return a compact reconstruction report.
pub fn inspect(dir: &Path) -> Result<Value> {
    if dir.join("binding.json").is_file() || dir.join("morph.json").is_file() {
        return components::volume::facets::bind::inspect(dir);
    }
    if dir.join("facets.json").is_file() {
        return components::volume::facets::inspect(dir);
    }
    if dir.join("filigree.json").is_file() {
        return components::volume::inspect_layer(dir);
    }
    if dir.join("volume.json").is_file() {
        return components::volume::inspect(dir);
    }
    if dir.join("assembly.json").is_file() {
        return Ok(components::open(dir)?["summary"].take());
    }
    Ok(open_project(dir)?["summary"].take())
}

/// Unproject a selected image pixel into the scene and identify its evidence.
pub fn point(dir: &Path, frame: usize, x: usize, y: usize) -> Result<Value> {
    if dir.join("facets.json").is_file() {
        return components::volume::facets::query(dir, frame, x, y);
    }
    if dir.join("volume.json").is_file() {
        return components::volume::query(dir, frame, x, y);
    }
    if dir.join("assembly.json").is_file() {
        return components::query(dir, frame, x, y);
    }
    let project = open_project(dir)?;
    render::query(dir, &project, frame, x, y)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bounded_concave_region() {
        let mut region = Region {
            id: "corner".into(),
            min: [-1.; 3],
            max: [1.; 3],
            outline_xy: vec![
                [0., 0.],
                [1., 0.],
                [1., 0.5],
                [0.5, 0.5],
                [0.5, 1.],
                [0., 1.],
            ],
        };
        for _ in 0..2 {
            assert!(region.contains(Vec3::new(0.1, 0.8, 0.1)));
            assert!(!region.contains(Vec3::new(0.8, 0.8, 0.1)));
            assert!(!region.contains(Vec3::new(0.1, 0.8, 1.1)));
            region.outline_xy.reverse();
        }
    }
}
