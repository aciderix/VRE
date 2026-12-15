//! Versioned, replaceable ONNX worker boundary. No executable paths in recipes.
use super::*;
use std::{
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};
use video::View;

pub(crate) const MODEL: &str = "afb6a5c28f3b6bf1618c6e43f02073ef9dfdc70e937502d51603e57b0a1df10c";
const SCRIPT: &str = include_str!("../workers/vision/depth.py");
pub(crate) const N: usize = 518;
pub(crate) const HI: usize = N * 2;
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Device {
    Cpu,
    Cuda,
}
impl Device {
    fn provider(self) -> &'static str {
        match self {
            Self::Cpu => "CPUExecutionProvider",
            Self::Cuda => "CUDAExecutionProvider",
        }
    }
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Prediction {
    pub frame: usize,
    pub crop: [usize; 5],
    pub source_rgb_sha256: String,
    pub sha256: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail_sha256: Option<String>,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Bundle {
    pub schema_version: u8,
    pub operation: String,
    pub source_sha256: String,
    pub settings: Settings,
    pub model_sha256: String,
    pub model: String,
    pub device: Device,
    pub runtime: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail_run: Option<DetailRun>,
    pub predictions: Vec<Prediction>,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct DetailRun {
    pub parent_sha256: String,
    pub device: Device,
    pub runtime: String,
    pub resolution: usize,
}
fn crop(v: &View) -> [usize; 5] {
    // Retain full image height and central subject. Widen for off-centre foliage.
    let mut l = v.w;
    let mut r = 0;
    for row in v.sdf.chunks_exact(v.w) {
        if let Some(x) = row.iter().position(|&s| s > 0.) {
            l = l.min(x)
        }
        if let Some(x) = row.iter().rposition(|&s| s > 0.) {
            r = r.max(x)
        }
    }
    let side = v.h.max((r - l + 1) + v.h / 20).min(v.w.max(v.h));
    let left = ((l + r).saturating_sub(side) / 2).min(v.w.saturating_sub(side));
    [v.w, v.h, left, 0, side]
}
fn rgb_hash(v: &View) -> String {
    Sha256::digest(&v.rgb)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}
#[derive(Deserialize)]
struct Response {
    version: u8,
    provider: String,
    runtime: String,
    frames: usize,
}
fn execute(
    dir: &Path,
    views: &[&View],
    device: Device,
    resolution: usize,
    cancel: &AtomicBool,
) -> Result<Response> {
    let frames: Vec<_> = views.iter().map(|v| (crop(v), v.rgb.as_slice())).collect();
    execute_frames(dir, &frames, device, resolution, cancel)
}

pub(crate) type FrameInput<'a> = ([usize; 5], &'a [u8]);
pub(crate) fn crops(
    dir: &Path,
    frames: &[FrameInput<'_>],
    device: Device,
    cancel: &AtomicBool,
) -> Result<String> {
    Ok(execute_frames(dir, frames, device, N, cancel)?.runtime)
}
fn execute_frames(
    dir: &Path,
    frames: &[FrameInput<'_>],
    device: Device,
    resolution: usize,
    cancel: &AtomicBool,
) -> Result<Response> {
    let model = std::env::var_os("VRE_DEPTH_MODEL").ok_or_else(|| {
        Error::Invalid(
            "set VRE_DEPTH_MODEL to Depth Anything V2 Small ONNX (see docs/phase1.md)".into(),
        )
    })?;
    require(
        digest(Path::new(&model))? == MODEL,
        "unexpected model SHA-256",
    )?;
    let python = std::env::var_os("VRE_PYTHON").unwrap_or_else(|| "python3".into());
    let request = json!({"version":1,"resolution":resolution,"frames":frames.iter().map(|(crop,_)|crop).collect::<Vec<_>>()});
    fs::write(dir.join("request.json"), serde_json::to_vec(&request)?)?;
    for (i, (_, rgb)) in frames.iter().enumerate() {
        checkpoint(cancel)?;
        fs::write(dir.join(format!("{i}.rgb")), rgb)?;
    }
    let mut worker = Command::new(python)
        .args(["-I", "-c", SCRIPT])
        .arg(dir)
        .arg(model)
        .arg(match device {
            Device::Cpu => "cpu",
            Device::Cuda => "cuda",
        })
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .spawn()?;
    let start = Instant::now();
    loop {
        if let Some(status) = worker.try_wait()? {
            require(
                status.success(),
                "depth worker failed, check dependencies and selected device",
            )?;
            break;
        }
        if cancel.load(Ordering::Relaxed) || start.elapsed() > Duration::from_secs(900) {
            let _ = worker.kill();
            let _ = worker.wait();
            checkpoint(cancel)?;
            return Err(Error::Invalid("depth timeout".into()));
        }
        thread::sleep(Duration::from_millis(100));
    }
    let file = dir.join("response.json");
    require(file.metadata()?.len() < 4096, "unexpected worker response")?;
    let resp: Response = serde_json::from_slice(&fs::read(file)?)?;
    require(
        resp.version == 1
            && resp.provider == device.provider()
            && resp.frames == frames.len()
            && resp.runtime.len() < 64,
        "incompatible worker response",
    )?;
    Ok(resp)
}
pub(crate) fn load(path: &Path) -> Result<Vec<f32>> {
    load_size(path, N)
}
fn load_size(path: &Path, n: usize) -> Result<Vec<f32>> {
    require(
        path.metadata()?.len() == (n * n * 4) as u64,
        "bad prediction size",
    )?;
    let buf = fs::read(path)?;
    let data: Vec<_> = buf
        .as_chunks::<4>()
        .0
        .iter()
        .map(|a| f32::from_le_bytes(*a))
        .collect();
    require(
        data.len() == n * n && data.iter().all(|v| v.is_finite() && v.abs() < 1e5),
        "bad prediction values",
    )?;
    Ok(data)
}
/// Infer reusable, independent inverse-depth observations. All paths are local.
pub fn predict(
    input: &Path,
    out: &Path,
    c: &Settings,
    device: Device,
    cancel: &AtomicBool,
) -> Result<Value> {
    c.validate()?;
    transaction(out, cancel, |dir| {
        let meta = video::probe(input)?;
        let poses = video::sample(&meta, c)?;
        let sha = digest(input)?;
        let views = video::decode(input, &meta, c, &poses, cancel)?;
        let tmp = dir.join("worker");
        fs::create_dir(&tmp)?;
        let response = execute(&tmp, &views.iter().collect::<Vec<_>>(), device, N, cancel)?;
        let mut predictions = vec![];
        for (i, v) in views.iter().enumerate() {
            checkpoint(cancel)?;
            let raw = tmp.join(format!("{i}.depth"));
            load(&raw)?;
            let sha256 = digest(&raw)?;
            fs::rename(raw, dir.join(format!("frame-{:06}.f32", v.frame)))?;
            predictions.push(Prediction {
                frame: v.frame,
                crop: crop(v),
                source_rgb_sha256: rgb_hash(v),
                sha256,
                detail_sha256: None,
            });
        }
        fs::remove_dir_all(tmp)?;
        let bundle = Bundle {
            schema_version: 1,
            operation: "depth.v1".into(),
            source_sha256: sha,
            settings: c.clone(),
            model_sha256: MODEL.into(),
            model: "onnx-community/depth-anything-v2-small".into(),
            device,
            runtime: response.runtime,
            predictions,
            detail_run: None,
        };
        fs::write(dir.join("depth.json"), serde_json::to_vec_pretty(&bundle)?)?;
        Ok(
            json!({"operation":"depth.v1","views":views.len(),"device":device,"model":bundle.model,"type":"relative_inverse_depth_f32","size":[N,N]}),
        )
    })
}
impl Bundle {
    pub fn read(dir: &Path) -> Result<Self> {
        let file = dir.join("depth.json");
        require(file.metadata()?.len() < 262144, "oversized depth manifest")?;
        let b: Self = serde_json::from_slice(&fs::read(file)?)?;
        b.settings.validate()?;
        require(
            ((b.schema_version == 1
                && b.operation == "depth.v1"
                && b.detail_run.is_none()
                && b.predictions.iter().all(|p| p.detail_sha256.is_none()))
                || (b.schema_version == 2
                    && b.operation == "depth.v2"
                    && b.detail_run.as_ref().is_some_and(|s| s.resolution == HI)
                    && (1..=4).contains(
                        &b.predictions
                            .iter()
                            .filter(|p| p.detail_sha256.is_some())
                            .count(),
                    )))
                && b.model_sha256 == MODEL
                && b.model == "onnx-community/depth-anything-v2-small"
                && b.predictions.len() == b.settings.views,
            "incompatible depth manifest",
        )?;
        Ok(b)
    }
}
impl Prediction {
    pub fn values(&self, dir: &Path, v: &View) -> Result<Vec<f32>> {
        require(
            v.frame == self.frame && self.source_rgb_sha256 == rgb_hash(v) && self.crop == crop(v),
            "mismatched frame or crop",
        )?;
        let path = dir.join(format!("frame-{:06}.f32", v.frame));
        require(digest(&path)? == self.sha256, "prediction hash mismatch")?;
        load(&path)
    }
}

impl Prediction {
    pub fn detail(&self, dir: &Path) -> Result<Option<Vec<f32>>> {
        let Some(expected) = &self.detail_sha256 else {
            return Ok(None);
        };
        let file = dir.join(format!("frame-{:06}.detail.f32", self.frame));
        require(&digest(&file)? == expected, "detail map hash mismatch")?;
        Ok(Some(load_size(&file, HI)?))
    }
}

/// Enrich cardinal views of a verified depth.v1 bundle without rerunning the others.
pub fn sharpen(
    input: &Path,
    parent: &Path,
    out: &Path,
    device: Device,
    cancel: &AtomicBool,
) -> Result<Value> {
    let mut b = Bundle::read(parent)?;
    require(b.schema_version == 1, "sharpen expects depth.v1")?;
    transaction(out, cancel, |dir| {
        require(
            digest(input)? == b.source_sha256,
            "wrong video for depth bundle",
        )?;
        let meta = video::probe(input)?;
        let poses = video::sample(&meta, &b.settings)?;
        let views = video::decode(input, &meta, &b.settings, &poses, cancel)?;
        let mut keys = vec![];
        for k in 0..4 {
            let target = (90. * k as f32).to_radians();
            let similarity = |v: &View| (v.yaw.to_radians() - target).cos();
            if let Some((i, _)) = views
                .iter()
                .enumerate()
                .filter(|(_, v)| similarity(v) > 0.88)
                .max_by(|(_, a), (_, b)| similarity(a).total_cmp(&similarity(b)))
            {
                keys.push(i);
            }
        }
        require(!keys.is_empty(), "no cardinal frame")?;
        for (pr, v) in b.predictions.iter().zip(&views) {
            checkpoint(cancel)?;
            pr.values(parent, v)?;
            let name = format!("frame-{:06}.f32", v.frame);
            fs::copy(parent.join(&name), dir.join(name))?;
        }
        let tmp = dir.join("worker");
        fs::create_dir(&tmp)?;
        let frames: Vec<_> = keys.iter().map(|&i| &views[i]).collect();
        let resp = execute(&tmp, &frames, device, HI, cancel)?;
        for (i, &k) in keys.iter().enumerate() {
            checkpoint(cancel)?;
            let raw = tmp.join(format!("{i}.depth"));
            load_size(&raw, HI)?;
            b.predictions[k].detail_sha256 = Some(digest(&raw)?);
            fs::rename(
                raw,
                dir.join(format!("frame-{:06}.detail.f32", views[k].frame)),
            )?;
        }
        fs::remove_dir_all(tmp)?;
        b.detail_run = Some(DetailRun {
            device,
            runtime: resp.runtime,
            resolution: HI,
            parent_sha256: digest(&parent.join("depth.json"))?,
        });
        b.schema_version = 2;
        b.operation = "depth.v2".into();
        fs::write(dir.join("depth.json"), serde_json::to_vec_pretty(&b)?)?;
        Ok(
            json!({"operation":"depth.v2","size":[HI,HI],"frames":frames.iter().map(|v|v.frame).collect::<Vec<_>>()}),
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reject_invalid_depth_worker_output() {
        let path = std::env::temp_dir().join(format!("vre-depth-test-{}", std::process::id()));
        fs::write(&path, [0; 4]).unwrap();
        assert!(load(&path).is_err());
        let mut bytes = vec![0; 4 * N * N];
        bytes[..4].copy_from_slice(&f32::NAN.to_le_bytes());
        fs::write(&path, bytes).unwrap();
        assert!(load(&path).is_err());
        fs::remove_file(path).unwrap();
    }
}
