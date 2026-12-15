use super::*;

fn camera(m: &Mesh, eye: Vec3, size: usize) -> View {
    let right = Vec3::Y.cross(eye).normalize();
    let up = eye.cross(right);
    let mut lo = Vec2::splat(f32::INFINITY);
    let mut hi = -lo;
    for &p in &m.p {
        let xy = Vec2::new(right.dot(p), -up.dot(p));
        lo = lo.min(xy);
        hi = hi.max(xy);
    }
    let scale = size as f32 * 0.91 / (hi - lo).max_element();
    let center = Vec2::splat((size - 1) as f32 * 0.5) - (hi + lo) * (scale * 0.5);
    let cam = Camera {
        right,
        up,
        eye,
        center,
        scale,
    };
    View {
        cam,
        w: size,
        h: size,
        frame: 0,
        time: 0.,
        yaw: 0.,
        rgb: vec![],
        grey: vec![],
        sdf: vec![],
        z: vec![f32::INFINITY; size * size],
    }
}

// Orthographic mesh previews with depth testing and a directional shadow map.
pub(super) fn save(
    m: &Mesh,
    labels: &[Label],
    views: &[View],
    dir: &Path,
    shifts: &[[f32; 3]],
    cancel: &AtomicBool,
) -> Result<()> {
    let v = &views[0];
    let exploded = !shifts.is_empty();
    let eye = if exploded {
        (v.cam.eye + v.cam.right * 0.245 + v.cam.up * 0.12).normalize()
    } else {
        v.cam.eye
    };
    let size = 1536;
    let cam = camera(m, eye, size);
    let light = (eye * 0.71 - cam.cam.right * 0.47 + cam.cam.up * 0.55).normalize();
    let mut shadow = camera(m, light, size);
    let mut distances = std::mem::take(&mut shadow.z);
    render::raster(&shadow, m, |i, d, _, _| distances[i] = distances[i].min(d));
    checkpoint(cancel)?;
    let mut z = cam.z.clone();
    let mut pixels = [16, 33, 43].repeat(size * size);
    render::raster(&cam, m, |i, d, f, w| {
        if z[i] <= d {
            return;
        }
        z[i] = d;
        let [a, b, c] = m.t[f];
        let blend = |s: &[Vec3]| s[a] * w.x + s[b] * w.y + s[c] * w.z;
        let n = blend(&m.n).normalize_or_zero();
        let p = blend(&m.p);
        let mut intensity = n.dot(light).max(0.);
        let uv = shadow.cam.project(p);
        if let Some(k) = shadow.index(uv)
            && k > size
            && k + size + 1 < distances.len()
        {
            let shade = [k - size, k + size, k - 1, k + 1, k]
                .iter()
                .filter(|&&l| distances[l] + 0.0025 < shadow.cam.depth(p))
                .count();
            intensity *= 1. - 0.15 * shade as f32;
        }
        let color = if exploded {
            let rgb = labels[f]
                .view
                .and_then(|j| {
                    let q = &views[j];
                    let translation = shifts.get(labels[f].part).copied().unwrap_or_default();
                    let k = q.index(q.cam.project(p - Vec3::from(translation)))?;
                    Some(Vec3::new(
                        q.rgb[3 * k] as f32,
                        q.rgb[3 * k + 1] as f32,
                        q.rgb[3 * k + 2] as f32,
                    ))
                })
                .unwrap_or(Vec3::new(119., 133., 144.));
            rgb * (0.62 + 0.52 * intensity)
        } else {
            Vec3::new(1., 0.985, 0.94) * (55. + 181. * intensity)
        };
        pixels[3 * i..3 * i + 3].copy_from_slice(&color.to_array().map(|x| x.round() as u8));
    });
    let filename = if exploded {
        "exploded.png"
    } else {
        "relief.png"
    };
    fs::write(
        dir.join(filename),
        render::png_bytes(size, size, 3, &pixels)?,
    )?;
    Ok(())
}
