//! Orthogonal estimates of pairwise intersection on the actual exported parts.
use super::*;

const OFFSET: Vec2 = Vec2::new(0.173, 0.319);
const EPS: f32 = 1e-5;
const AXES: [&str; 3] = ["front", "right", "top"];

pub(super) struct Solid {
    pub(super) mesh: Mesh,
    volume: f64,
    info: Value,
}

// Only accept our exact little-endian layout. Keep the GLB node id separate
// from the per-face material id, which can differ on the main surface.
pub(super) fn load(path: &Path, part: &Value, cancel: &AtomicBool) -> Result<Solid> {
    require(path.metadata()?.len() <= 140_000_000, "oversized PLY")?;
    let data = fs::read(path)?;
    let bad = || Error::Invalid("invalid VRE PLY".into());
    let prefix = &data[..data.len().min(512)];
    let count = |key: &str| -> Result<usize> {
        let i = prefix
            .windows(key.len())
            .position(|q| q == key.as_bytes())
            .ok_or_else(bad)?
            + key.len();
        let n = prefix[i..]
            .iter()
            .position(|&b| b == b'\n')
            .ok_or_else(bad)?;
        std::str::from_utf8(&prefix[i..i + n])
            .ok()
            .and_then(|s| s.parse().ok())
            .ok_or_else(bad)
    };
    let nv = count("element vertex ")?;
    let nt = count("element face ")?;
    let header = export::ply_header(nv, nt);
    require(
        (4..=3_000_000).contains(&nv)
            && (4..=5_000_000).contains(&nt)
            && part["triangles"] == nt
            && data.starts_with(header.as_bytes())
            && data.len() == header.len() + 25 * nv + 15 * nt,
        "mismatched PLY layout or triangle count",
    )?;
    let (verts, faces) = data[header.len()..].split_at(nv * 25);
    let mut m = Mesh::default();
    let mut lo = Vec3::splat(f32::INFINITY);
    let mut hi = -lo;
    m.p.reserve(nv);
    for v in verts.as_chunks::<25>().0 {
        let p = Vec3::from_array(
            [0, 4, 8].map(|i| f32::from_le_bytes(v[i..i + 4].try_into().unwrap())),
        );
        require(
            p.is_finite() && p.abs().max_element() <= 4.,
            "invalid PLY coordinates",
        )?;
        lo = lo.min(p);
        hi = hi.max(p);
        m.p.push(p);
    }
    let (mut volume, mut area, mut textured) = (0., 0., 0.);
    m.t.reserve(nt);
    for (k, f) in faces.as_chunks::<15>().0.iter().enumerate() {
        if k % 32768 == 0 {
            checkpoint(cancel)?;
        }
        let tri = [1, 5, 9].map(|i| u32::from_le_bytes(f[i..i + 4].try_into().unwrap()) as usize);
        require(
            f[0] == 3 && tri.iter().all(|&i| i < nv),
            "invalid PLY triangle",
        )?;
        let [a, b, c] = tri.map(|i| m.p[i].as_dvec3());
        let normal = (b - a).cross(c - a);
        let da = normal.length() * 0.5;
        area += da;
        if f[14] != 0 {
            textured += da;
        }
        volume += a.dot(normal) / 6.;
        m.t.push(tri);
    }
    require(volume > 0. && area > 0., "expected positive oriented solid")?;
    m.normals();
    Ok(Solid {
        mesh: m,
        volume,
        info: json!({"id":part["id"],"node":part["node"],"triangles":nt,"vertices":nv,"bounds":[lo.to_array(),hi.to_array()],"area":area,"assigned_texture_area_fraction":textured/area,"volume":volume}),
    })
}

#[derive(Default, Clone, Copy)]
struct Estimate {
    length: f64,
    count: usize,
    peak: f32,
    witness: Option<[f32; 3]>,
}

#[derive(Clone, Copy)]
struct Segment {
    part: usize,
    near: f32,
    far: f32,
}

impl Segment {
    fn intersect(self, b: Self) -> Option<(f32, f32)> {
        let start = self.near.max(b.near);
        let end = self.far.min(b.far);
        (self.part != b.part && end - start > EPS).then_some((end - start, (end + start) * 0.5))
    }
}

fn frame(solids: &[Solid], mut cam: Camera) -> Result<View> {
    cam.center = Vec2::ZERO;
    let mut lo = Vec2::splat(f32::INFINITY);
    let mut hi = -lo;
    for s in solids {
        for &p in &s.mesh.p {
            let uv = cam.project(p);
            lo = lo.min(uv);
            hi = hi.max(uv);
        }
    }
    cam.center = Vec2::splat(2.) - lo;
    let [w, h] = (hi - lo).ceil().to_array().map(|v| v as usize + 5);
    require(
        w <= 8192 && h <= 8192 && w * h <= 5_000_000,
        "audit grid too large",
    )?;
    Ok(View {
        frame: 0,
        time: 0.,
        yaw: 0.,
        w,
        h,
        cam,
        rgb: vec![],
        grey: vec![],
        z: vec![],
        sdf: vec![],
    })
}

fn scan(
    solids: &[Solid],
    cam: Camera,
    path: &Path,
    cancel: &AtomicBool,
) -> Result<(Vec<Estimate>, Value)> {
    let v = frame(solids, cam)?;
    let n = v.w * v.h;
    let mut pairs = vec![Estimate::default(); solids.len() * solids.len()];
    let mut hits = vec![Vec::<(f32, bool)>::new(); n];
    let mut previous = vec![Vec::<Segment>::new(); n];
    let mut touched = vec![];
    let mut rgb = vec![[18u8, 24, 33]; n];
    let mut zbuf = vec![f32::INFINITY; n];
    let mut peak = vec![0f32; n];
    let mut ambiguous = 0;
    let mut total = 0usize;
    let light = (cam.eye + cam.up * 0.65 - cam.right * 0.55).normalize();
    let mut volumes = vec![];
    for (part, s) in solids.iter().enumerate() {
        checkpoint(cancel)?;
        let m = &s.mesh;
        render::raster_offset(&v, m, OFFSET, |i, z, f, bary| {
            total += 1;
            if total > 16_000_000 || hits[i].len() >= 128 {
                return;
            }
            if hits[i].is_empty() {
                touched.push(i);
            }
            let [a, b, c] = m.t[f].map(|k| m.p[k]);
            let entry = (b - a).cross(c - a).dot(cam.eye) > 0.;
            hits[i].push((z, entry));
            if entry && z < zbuf[i] {
                zbuf[i] = z;
                let [a, b, c] = m.t[f].map(|k| m.n[k]);
                let normal = (a * bary.x + b * bary.y + c * bary.z).normalize_or_zero();
                let l = (51. + 143. * normal.dot(light).max(0.)) as u8;
                rgb[i] = [l, l + 7, l + 15];
            }
        });
        require(total <= 16_000_000, "audit hit budget exceeded")?;
        let mut length = 0.;
        for (k, i) in touched.drain(..).enumerate() {
            if k % 32768 == 0 {
                checkpoint(cancel)?;
            }
            let spans = rays::spans(&mut hits[i], 0.);
            hits[i].clear();
            let Some(spans) = spans else {
                ambiguous += 1;
                continue;
            };
            let old = previous[i].len();
            require(old + spans.len() <= 256, "too many layers on audit ray")?;
            for span in spans {
                let seg = Segment {
                    part,
                    near: span.near,
                    far: span.far,
                };
                length += (seg.far - seg.near) as f64;
                for &other in &previous[i][..old] {
                    if let Some((width, mid)) = seg.intersect(other) {
                        let est = &mut pairs[other.part * solids.len() + part];
                        est.length += width as f64;
                        est.count += 1;
                        peak[i] = peak[i].max(width);
                        if width > est.peak {
                            est.peak = width;
                            let uv = Vec2::new((i % v.w) as f32, (i / v.w) as f32) + OFFSET;
                            est.witness = Some(unproject(v.cam, uv, mid).to_array());
                        }
                    }
                }
                previous[i].push(seg);
            }
        }
        volumes.push(length / (cam.scale as f64).powi(2));
    }
    let mut marked = 0;
    for (p, t) in rgb.iter_mut().zip(peak) {
        if t > 0. {
            marked += 1;
            *p = if t * cam.scale >= 1.5 {
                [255, 79, 78]
            } else {
                [255, 187, 52]
            };
        }
    }
    fs::write(path, render::png_bytes(v.w, v.h, 3, rgb.as_flattened())?)?;
    Ok((
        pairs,
        json!({"size":[v.w,v.h],"center":v.cam.center.to_array(),"eye":cam.eye.to_array(),"right":cam.right.to_array(),"up":cam.up.to_array(),"rejected_part_rays":ambiguous,"marked_pixels":marked,"sampled_volumes":volumes,"png_sha256":digest(path)?}),
    ))
}

/// Read-only with respect to the sculpted parent. Units are frame heights.
pub fn overlap(dir: &Path, out: &Path, cancel: &AtomicBool) -> Result<Value> {
    transaction(out, cancel, |stage| {
        let doc = rays::read(dir)?;
        require(
            doc["history"][1]["operation"] == "sculpt.v1",
            "expected sculpt.v1 with exported parts",
        )?;
        let reference: Report = serde_json::from_value(doc["reference"].clone())?;
        let c = reference.camera()?;
        let scale = c.scale * 1.5;
        let cam = Camera { scale, ..c };
        let cameras = [
            cam,
            Camera {
                right: -c.eye,
                eye: c.right,
                ..cam
            },
            Camera {
                up: -c.eye,
                eye: c.up,
                ..cam
            },
        ];
        let parts = doc["summary"]["parts"].as_array().unwrap();
        let mut solids = vec![];
        let mut triangles = 0;
        for (i, p) in parts.iter().enumerate() {
            checkpoint(cancel)?;
            let id = p["id"].as_str().unwrap_or_default();
            require(
                valid_id(id)
                    && parts[..i].iter().all(|other| other["id"] != id)
                    && p["node"] == i + 1,
                "invalid piece or node id",
            )?;
            let path = if i + 1 == parts.len() {
                require(doc["summary"]["target"] == id, "wrong support id")?;
                dir.join("surface.ply")
            } else {
                dir.join("parts").join(format!("{id}.ply"))
            };
            let solid = load(&path, p, cancel)?;
            triangles += solid.mesh.t.len();
            require(triangles <= 5_000_000, "triangle budget exceeded")?;
            solids.push(solid);
        }
        let mut estimates = vec![];
        let mut axes = json!({});
        for (name, camera) in AXES.into_iter().zip(cameras) {
            let (stats, info) = scan(&solids, camera, &stage.join(format!("{name}.png")), cancel)?;
            estimates.push(stats);
            axes[name] = info;
        }
        let mut pairs = vec![];
        let mut supported = 0;
        for (i, a) in solids.iter().enumerate() {
            for (j, b) in solids.iter().enumerate().skip(i + 1) {
                let mut samples = json!({});
                let mut mean = 0.;
                let mut seen = 0;
                for (name, stats) in AXES.into_iter().zip(&estimates) {
                    let e = stats[i * solids.len() + j];
                    let vol = e.length / (scale as f64).powi(2);
                    mean += vol / 3.;
                    if e.count > 0 {
                        seen += 1;
                    }
                    samples[name] = json!({"volume":vol,"segments":e.count,"peak_px":e.peak*c.scale,"witness":e.witness});
                }
                if seen == 3 {
                    supported += 1;
                }
                if seen > 0 {
                    pairs.push(json!({"a":a.info["id"],"b":b.info["id"],"axes":samples,"axes_seen":seen,"mean_volume":mean,"fraction_smaller":mean/a.volume.min(b.volume)}));
                }
            }
        }
        pairs.sort_by(|a, b| {
            b["fraction_smaller"]
                .as_f64()
                .unwrap()
                .total_cmp(&a["fraction_smaller"].as_f64().unwrap())
        });
        let summary = json!({"operation":"overlap.v1","asset":doc["summary"]["asset"],"parent_sha256":digest(&dir.join("volume.json"))?,"piece_count":parts.len(),"pair_count":parts.len()*(parts.len()-1)/2,"detected":pairs.len(),"three_axes":supported});
        let mut report = summary.clone();
        report["sampling"] = json!({"scale":scale,"offset":OFFSET.to_array(),"epsilon":EPS,"reference_scale":c.scale,"units":"frame_height","method":"orthographic_intervals","warning":"Sampled pairwise estimates. May miss thin features. Not a union or clearance certificate."});
        report["pieces"] = Value::Array(solids.into_iter().map(|s| s.info).collect());
        report["pairs"] = Value::Array(pairs);
        report["axes"] = axes;
        fs::write(
            stage.join("report.json"),
            serde_json::to_vec_pretty(&report)?,
        )?;
        Ok(summary)
    })
}

pub fn piece(dir: &Path, id: &str) -> Result<Value> {
    let path = dir.join("report.json");
    require(
        valid_id(id) && path.metadata()?.len() <= 2_000_000,
        "invalid id or oversized report",
    )?;
    let doc: Value = serde_json::from_slice(&fs::read(path)?)?;
    require(doc["operation"] == "overlap.v1", "unknown audit format")?;
    let info = doc["pieces"]
        .as_array()
        .and_then(|ps| ps.iter().find(|p| p["id"] == id))
        .ok_or_else(|| Error::Invalid("unknown piece".into()))?;
    let pairs = doc["pairs"]
        .as_array()
        .ok_or_else(|| Error::Invalid("missing pairs".into()))?
        .iter()
        .filter(|p| p["a"] == id || p["b"] == id)
        .collect::<Vec<_>>();
    Ok(
        json!({"asset":doc["asset"],"parent_sha256":doc["parent_sha256"],"piece":info,"sampling":doc["sampling"],"pairs":pairs}),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn voids_and_touching_surfaces_are_not_overlap() {
        let a = Segment {
            part: 0,
            near: 1.,
            far: 2.,
        };
        let b = Segment {
            part: 1,
            near: 2.,
            far: 3.,
        };
        assert_eq!(a.intersect(b), None);
        assert_eq!(a.intersect(Segment { near: 1.5, ..b }), Some((0.5, 1.75)));
        let gaps =
            rays::spans(&mut [(4., false), (1., true), (2., false), (3., true)], 0.).unwrap();
        for g in gaps {
            assert!(
                b.intersect(Segment {
                    near: g.near,
                    far: g.far,
                    ..a
                })
                .is_none()
            );
        }
        assert!(rays::spans(&mut [(1., true)], 0.).is_none());
    }

    #[test]
    fn analytic_half_cube_on_three_axes() {
        let cube = |x| {
            let mut mesh = Mesh {
                p: [
                    [0., 0., 0.],
                    [1., 0., 0.],
                    [1., 1., 0.],
                    [0., 1., 0.],
                    [0., 0., 1.],
                    [1., 0., 1.],
                    [1., 1., 1.],
                    [0., 1., 1.],
                ]
                .map(|v| Vec3::from_array(v) + Vec3::X * x)
                .to_vec(),
                t: vec![
                    [0, 2, 1],
                    [0, 3, 2],
                    [4, 5, 6],
                    [4, 6, 7],
                    [0, 1, 5],
                    [0, 5, 4],
                    [1, 2, 6],
                    [1, 6, 5],
                    [2, 3, 7],
                    [2, 7, 6],
                    [3, 0, 4],
                    [3, 4, 7],
                ],
                ..Mesh::default()
            };
            mesh.normals();
            Solid {
                mesh,
                info: Value::Null,
                volume: 1.,
            }
        };
        let path = std::env::temp_dir().join(format!("vre-box-{}.png", std::process::id()));
        for (right, up, eye) in [
            (Vec3::X, Vec3::Y, Vec3::Z),
            (-Vec3::Z, Vec3::Y, Vec3::X),
            (Vec3::X, -Vec3::Z, Vec3::Y),
        ] {
            let cam = Camera {
                right,
                up,
                eye,
                scale: 32.,
                center: Vec2::ZERO,
            };
            let (pairs, meta) = scan(
                &[cube(0.), cube(0.5), cube(1.)],
                cam,
                &path,
                &AtomicBool::new(false),
            )
            .unwrap();
            assert_eq!(meta["rejected_part_rays"], 0);
            assert!((pairs[1].length / 1024. - 0.5).abs() < 1e-6);
            assert_eq!(pairs[2].length, 0.);
            let [x, y, z] = pairs[1].witness.unwrap();
            assert!((0.5..1.).contains(&x) && (0.0..1.).contains(&y) && (0.0..1.).contains(&z));
        }
        fs::remove_file(path).unwrap();
    }
}
