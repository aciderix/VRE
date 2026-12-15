use super::*;
use std::io::Read;
use std::process::{Command, Stdio};
#[derive(Serialize, Debug)]
pub struct Meta {
    pub width: usize,
    pub height: usize,
    pub frames: usize,
    pub fps: f64,
}
pub fn probe(input: &Path) -> Result<Meta> {
    require(input.is_file(), "expected local video")?;
    let o = Command::new("ffprobe")
        .args([
            "-v",
            "error",
            "-protocol_whitelist",
            "file",
            "-select_streams",
            "v:0",
            "-show_entries",
            "stream=width,height,nb_frames,avg_frame_rate",
            "-of",
            "json",
            "-i",
        ])
        .arg(input)
        .output()?;
    if !o.status.success() {
        return Err(Error::Video(String::from_utf8_lossy(&o.stderr).into()));
    }
    let s = &serde_json::from_slice::<Value>(&o.stdout)?["streams"][0];
    let num = |key: &str| s[key].as_u64().unwrap_or(0) as usize;
    let (n, d) = s["avg_frame_rate"]
        .as_str()
        .and_then(|r| r.split_once('/'))
        .unwrap_or(("0", "1"));
    let m = Meta {
        width: num("width"),
        height: num("height"),
        frames: s["nb_frames"].as_str().unwrap_or("").parse().unwrap_or(0),
        fps: n.parse::<f64>().unwrap_or(0.) / d.parse::<f64>().unwrap_or(0.),
    };
    require(
        (16..=8192).contains(&m.width)
            && (16..=8192).contains(&m.height)
            && (0.5..=2.5).contains(&(m.width as f32 / m.height as f32))
            && (8..=100000).contains(&m.frames)
            && (1.0..=240.).contains(&m.fps),
        "expected CFR video with frame count, aspect 0.5..2.5, <=8192px, <=100000 frames",
    )?;
    Ok(m)
}
/// Invert the piecewise-linear yaw curve. Avoid double-counting the loop endpoint.
pub fn sample(m: &Meta, c: &Settings) -> Result<Vec<(usize, f32)>> {
    let default = [[0., 0.], [(m.frames - 1) as f32, 360.]];
    let a = if c.anchors.is_empty() {
        &default[..]
    } else {
        &c.anchors
    };
    let end = a.last().unwrap();
    require((end[0] as usize) < m.frames, "anchor past video end")?;
    let span = end[1] - a[0][1];
    let count = if span.abs() > 359.9 {
        c.views
    } else {
        c.views - 1
    };
    let mut out = vec![];
    for i in 0..c.views {
        let yaw = a[0][1] + span * i as f32 / count as f32;
        let pair = a
            .windows(2)
            .find(|p| (p[1][1] - yaw) * span >= 0.)
            .unwrap_or(&a[a.len() - 2..]);
        let [f0, y0] = pair[0];
        let [f1, y1] = pair[1];
        let frame = (f0 + (f1 - f0) * (yaw - y0) / (y1 - y0)).round() as usize;
        require(
            out.last().is_none_or(|&(f, _)| frame > f),
            "duplicate frames, reduce views",
        )?;
        out.push((frame, y0 + (frame as f32 - f0) * (y1 - y0) / (f1 - f0)));
    }
    Ok(out)
}

#[derive(Clone, Copy)]
pub struct Camera {
    pub right: Vec3,
    pub up: Vec3,
    pub eye: Vec3,
    pub center: Vec2,
    pub scale: f32,
}
impl Camera {
    pub fn new(w: usize, h: usize, yaw: f32, c: &Settings) -> Self {
        let (s, k) = yaw.to_radians().sin_cos();
        let (se, ce) = c.elevation.to_radians().sin_cos();
        let right = Vec3::new(k, 0., s);
        let eye = Vec3::new(-s * ce, se, k * ce);
        Self {
            right,
            up: eye.cross(right),
            eye,
            center: Vec2::from(c.center) * Vec2::new(w as f32, h as f32) - Vec2::splat(0.5),
            scale: h as f32,
        }
    }
    #[inline]
    pub fn project(self, p: Vec3) -> Vec2 {
        self.center + Vec2::new(p.dot(self.right), -p.dot(self.up)) * self.scale
    }
    #[inline]
    pub fn depth(self, p: Vec3) -> f32 {
        1.5 - self.eye.dot(p)
    }
}
pub struct View {
    pub frame: usize,
    pub time: f64,
    pub yaw: f32,
    pub w: usize,
    pub h: usize,
    pub cam: Camera,
    pub rgb: Vec<u8>,
    pub grey: Vec<u8>,
    pub sdf: Vec<f32>,
    pub z: Vec<f32>,
}
impl View {
    #[inline]
    pub fn index(&self, uv: Vec2) -> Option<usize> {
        let [x, y] = (uv + Vec2::splat(0.5)).floor().to_array();
        if x >= 0. && y >= 0. && x < self.w as f32 && y < self.h as f32 {
            Some(y as usize * self.w + x as usize)
        } else {
            None
        }
    }
    #[inline]
    pub fn visible(&self, p: Vec3, tol: f32) -> Option<usize> {
        let i = self.index(self.cam.project(p))?;
        (self.sdf[i] > 0. && self.z[i].is_finite() && self.cam.depth(p) <= self.z[i] + tol)
            .then_some(i)
    }
    #[inline]
    pub fn distance(&self, uv: Vec2) -> f32 {
        if uv.x < 0. || uv.y < 0. || uv.x >= (self.w - 1) as f32 || uv.y >= (self.h - 1) as f32 {
            return -10000.;
        }
        let i = uv.y as usize * self.w + uv.x as usize;
        let f = uv.fract();
        let row = |i: usize| self.sdf[i] + (self.sdf[i + 1] - self.sdf[i]) * f.x;
        row(i) * (1. - f.y) + row(i + self.w) * f.y
    }
}
pub fn decode(
    input: &Path,
    m: &Meta,
    c: &Settings,
    poses: &[(usize, f32)],
    cancel: &AtomicBool,
) -> Result<Vec<View>> {
    let h = c.height;
    let w = (m.width * h + m.height / 2) / m.height;
    let select = poses
        .chunks(24)
        .map(|chunk| {
            let group = chunk
                .iter()
                .map(|(f, _)| format!("eq(n\\,{f})"))
                .collect::<Vec<_>>()
                .join("+");
            format!("({group})")
        })
        .collect::<Vec<_>>()
        .join("+");
    let mut child = Command::new("ffmpeg")
        .args([
            "-v",
            "error",
            "-nostdin",
            "-noautorotate",
            "-protocol_whitelist",
            "file",
            "-i",
        ])
        .arg(input)
        .args([
            "-map",
            "0:v:0",
            "-vf",
            &format!("select={select},scale={w}:{h}:flags=lanczos"),
            "-fps_mode",
            "vfr",
            "-pix_fmt",
            "rgb24",
            "-f",
            "rawvideo",
            "pipe:1",
        ])
        .stdout(Stdio::piped())
        .spawn()?;
    let mut stream = child.stdout.take().unwrap();
    let result: Result<Vec<View>> = (|| {
        let mut views = Vec::new();
        for &(frame, yaw) in poses {
            checkpoint(cancel)?;
            let mut rgb = vec![0; w * h * 3];
            stream
                .read_exact(&mut rgb)
                .map_err(|e| Error::Video(format!("frame {frame}: {e}")))?;
            let grey = rgb
                .as_chunks::<3>()
                .0
                .iter()
                .map(|p| ((77 * p[0] as u32 + 150 * p[1] as u32 + 29 * p[2] as u32) >> 8) as u8)
                .collect();
            let sdf = segment(&rgb, w, h, c);
            let area = sdf.iter().filter(|&&d| d > 0.).count();
            require(
                area > w * h / 1000 && area < w * h * 9 / 10,
                &format!("implausible foreground frame {frame}, check threshold"),
            )?;
            views.push(View {
                frame,
                yaw,
                time: frame as f64 / m.fps,
                w,
                h,
                rgb,
                grey,
                sdf,
                z: vec![],
                cam: Camera::new(w, h, yaw, c),
            });
        }
        Ok(views)
    })();
    drop(stream);
    if result.is_err() {
        let _ = child.kill();
    }
    let status = child.wait()?;
    let views = result?;
    if !status.success() {
        return Err(Error::Video(format!("decoder {status}")));
    }
    Ok(views)
}
fn segment(rgb: &[u8], w: usize, h: usize, c: &Settings) -> Vec<f32> {
    let mut mask = vec![false; w * h];
    let n = w / 20;
    for y in 0..h {
        let row = &rgb[3 * y * w..3 * (y + 1) * w];
        let edge = |x: usize| -> Vec3 {
            row[3 * x..3 * (x + n)]
                .as_chunks::<3>()
                .0
                .iter()
                .map(|v| Vec3::new(v[0] as f32, v[1] as f32, v[2] as f32))
                .sum::<Vec3>()
                / n as f32
        };
        let left = edge(0);
        let right = edge(w - n);
        for (x, p) in row.as_chunks::<3>().0.iter().enumerate() {
            let color = Vec3::new(p[0] as f32, p[1] as f32, p[2] as f32);
            let delta = (color - left.lerp(right, x as f32 / w as f32))
                .abs()
                .max_element();
            mask[y * w + x] = delta >= c.threshold as f32;
        }
    }
    // Square closing via separable sliding sums. Retains through holes larger than the kernel.
    let r = c.closing;
    if r > 0 {
        let mut tmp = vec![false; w * h];
        let pass = |a: &[bool], b: &mut [bool], lines: usize, len: usize, mode: bool| {
            for line in 0..lines {
                let src = &a[line * len..(line + 1) * len];
                let mut count = src[..r].iter().filter(|&&v| v == mode).count();
                for i in 0..len {
                    if i + r < len {
                        count += usize::from(src[i + r] == mode);
                    }
                    if i > r {
                        count -= usize::from(src[i - r - 1] == mode);
                    }
                    b[i * lines + line] = (count > 0) == mode;
                }
            }
        };
        for mode in [true, false] {
            pass(&mask, &mut tmp, h, w, mode);
            pass(&tmp, &mut mask, w, h, mode);
        }
    }
    for (y, row) in mask.chunks_mut(w).enumerate() {
        if y as f32 >= c.floor_y * h as f32 {
            row.fill(false)
        } else if c.solid_rows
            && let (Some(a), Some(b)) = (row.iter().position(|&x| x), row.iter().rposition(|&x| x))
        {
            row[a..=b].fill(true);
        }
    }
    signed_distance(&mask, w, h)
}
pub fn signed_distance(mask: &[bool], w: usize, h: usize) -> Vec<f32> {
    debug_assert_eq!(w * h, mask.len());
    let mut d = vec![1e4f32; mask.len()];
    for rev in [false, true] {
        for j in 0..mask.len() {
            let i = if rev { mask.len() - 1 - j } else { j };
            let x = j % w;
            let mut best = d[i];
            let mut relax = |delta: usize, cost: f32| {
                let k = if rev { i + delta } else { i - delta };
                best = best.min(if mask[i] != mask[k] {
                    cost * 0.5
                } else {
                    d[k] + cost
                });
            };
            if x > 0 {
                relax(1, 1.)
            }
            if j >= w {
                relax(w, 1.);
                if x > 0 {
                    relax(w + 1, std::f32::consts::SQRT_2)
                }
                if x + 1 < w {
                    relax(w - 1, std::f32::consts::SQRT_2)
                }
            }
            d[i] = best;
        }
    }
    for (v, &inside) in d.iter_mut().zip(mask) {
        if !inside {
            *v = -*v
        }
    }
    d
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn signs_and_boundaries() {
        let field = signed_distance(&[false, false, true, true, false, false, true, true], 4, 2);
        assert_eq!(field, [-1.5, -0.5, 0.5, 1.5, -1.5, -0.5, 0.5, 1.5]);
    }
    #[test]
    fn pose_inversion() {
        let mut cfg = Settings {
            views: 8,
            anchors: vec![[5., 0.], [15., -90.], [75., -360.]],
            ..Settings::default()
        };
        let meta = Meta {
            frames: 80,
            width: 128,
            height: 128,
            fps: 24.,
        };
        let seq = sample(&meta, &cfg).unwrap();
        assert_eq!(seq[2], (15, -90.));
        assert_eq!(seq.last().unwrap().0, 65);
        cfg.views = 48;
        assert!(sample(&meta, &cfg).is_err());
    }
    #[test]
    fn camera_roundtrip() {
        let c = Camera::new(
            1920,
            1080,
            -79.,
            &Settings {
                elevation: 12.,
                ..Settings::default()
            },
        );
        let p = Vec3::new(0.31, -0.11, 0.21);
        let uv = (c.project(p) - c.center) / c.scale;
        let back = c.right * uv.x - c.up * uv.y + c.eye * (1.5 - c.depth(p));
        assert!(p.distance(back) < 1e-6);
        assert!(c.right.cross(c.up).dot(c.eye) > 0.99999);
    }
}
