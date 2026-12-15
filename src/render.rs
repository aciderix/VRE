use super::*;
use export::Label;
use surface::Mesh;
use video::View;

pub(crate) fn raster(v: &View, mesh: &Mesh, hit: impl FnMut(usize, f32, usize, Vec3)) {
    raster_offset(v, mesh, Vec2::ZERO, hit)
}
pub(crate) fn raster_offset(
    v: &View,
    mesh: &Mesh,
    offset: Vec2,
    mut hit: impl FnMut(usize, f32, usize, Vec3),
) {
    let pts: Vec<_> = mesh
        .p
        .iter()
        .map(|&p| (v.cam.project(p) - offset, v.cam.depth(p)))
        .collect();
    for (face, &[a, b, c]) in mesh.t.iter().enumerate() {
        let (pa, za) = pts[a];
        let (pb, zb) = pts[b];
        let (pc, zc) = pts[c];
        let u = pb - pa;
        let t = pc - pa;
        let area = u.perp_dot(t);
        if area.abs() < 1e-8 {
            continue;
        }
        let lo = pa.min(pb).min(pc).ceil().max(Vec2::ZERO);
        let hi = pa
            .max(pb)
            .max(pc)
            .floor()
            .min(Vec2::new((v.w - 1) as f32, (v.h - 1) as f32));
        if lo.x > hi.x || lo.y > hi.y {
            continue;
        }
        for y in lo.y as usize..=hi.y as usize {
            for x in lo.x as usize..=hi.x as usize {
                let q = Vec2::new(x as f32, y as f32) - pa;
                let beta = q.perp_dot(t) / area;
                let gamma = u.perp_dot(q) / area;
                let alpha = 1. - beta - gamma;
                if alpha.min(beta).min(gamma) >= -1e-5 {
                    hit(
                        y * v.w + x,
                        alpha * za + beta * zb + gamma * zc,
                        face,
                        Vec3::new(alpha, beta, gamma),
                    )
                }
            }
        }
    }
}
pub fn depths(views: &mut [View], mesh: &Mesh, cancel: &AtomicBool) -> Result<()> {
    views.par_iter_mut().try_for_each(|v| {
        checkpoint(cancel)?;
        let mut z = vec![f32::INFINITY; v.w * v.h];
        raster(v, mesh, |i, d, _, _| z[i] = z[i].min(d));
        v.z = z;
        Ok(())
    })
}
pub fn png_bytes(w: usize, h: usize, channels: usize, buf: &[u8]) -> Result<Vec<u8>> {
    let mut out = vec![];
    let mut enc = png::Encoder::new(&mut out, w as u32, h as u32);
    enc.set_compression(png::Compression::Fast);
    enc.set_color(if channels == 3 {
        png::ColorType::Rgb
    } else {
        png::ColorType::Grayscale
    });
    if channels == 2 {
        enc.set_depth(png::BitDepth::Sixteen)
    }
    let mut writer = enc.write_header()?;
    writer.write_image_data(buf)?;
    writer.finish()?;
    Ok(out)
}

#[derive(Serialize, Deserialize)]
pub struct Report {
    id: String,
    frame: usize,
    time_s: f64,
    yaw_deg: f32,
    right: [f32; 3],
    up: [f32; 3],
    toward_eye: [f32; 3],
    center_px: [f32; 2],
    size: [usize; 2],
    pub iou: f32,
    pub clipped: bool,
}
pub fn maps(
    dir: &Path,
    v: &View,
    m: &Mesh,
    views: &[View],
    labels: &[Label],
    c: &Settings,
    fusion: Option<&fusion::Fusion>,
) -> Result<Report> {
    let size = v.w * v.h;
    let id = format!("frame-{:06}", v.frame);
    let folder = dir.join(&id);
    if fusion.is_none() {
        fs::create_dir(&folder)?;
    }
    let save = |name: &str, channels, data: &[u8]| -> Result<()> {
        fs::write(
            folder.join(format!("{name}.png")),
            png_bytes(v.w, v.h, channels, data)?,
        )?;
        Ok(())
    };
    let mut depth = Vec::with_capacity(size * 2);
    let mut mask = Vec::with_capacity(size);
    let mut overlap = 0;
    let mut union = 0;
    let mut clipped = false;
    for (i, &z) in v.z.iter().enumerate() {
        let inside = v.sdf[i] > 0.;
        if inside && (i < v.w || i >= size - v.w || i % v.w == 0 || i % v.w == v.w - 1) {
            clipped = true
        }
        overlap += usize::from(inside && z.is_finite());
        union += usize::from(inside || z.is_finite());
        mask.push(if inside { 255 } else { 0 });
        depth.extend(if z.is_finite() {
            ((z * 20000.).round() as u16).to_be_bytes()
        } else {
            [0, 0]
        });
    }
    save("depth", 2, &depth)?;
    save("mask", 1, &mask)?;
    save("source", 3, &v.rgb)?;
    let mut normal = vec![0; size * 3];
    let mut stereo = vec![0; size];
    let mut info = fusion.map(|_| vec![0; size * 3]);
    let mut detail = fusion
        .and_then(|f| f.primary.as_ref())
        .map(|primary| (primary, vec![0; size * 3], vec![0; size * 2]));
    let mut parts = vec![0; size];
    let mut textures = vec![0; size];
    let mut support = vec![0; size];
    let mut color = vec![236; size * 3];
    raster(v, m, |i, d, face, w| {
        if d > v.z[i] + 1e-6 {
            return;
        }
        parts[i] = (labels[face].part + 1) as u8;
        textures[i] = labels[face].view.map_or(0, |v| v as u8 + 1);
        let [a, b, g] = m.t[face];
        let blend = |s: &[Vec3]| s[a] * w.x + s[b] * w.y + s[g] * w.z;
        let n = blend(&m.n).normalize_or_zero();
        let p = blend(&m.p);
        normal[i * 3..i * 3 + 3]
            .copy_from_slice(&n.to_array().map(|f| ((f + 1.) * 127.5).round() as u8));
        stereo[i] = (w.dot(Vec3::from(m.t[face].map(|j| m.matched[j] as u8 as f32))) * 255.) as u8;
        if let (Some(f), Some(buf)) = (fusion, info.as_mut()) {
            let channel = |get: fn(&fusion::Evidence) -> f32| {
                w.dot(Vec3::from(m.t[face].map(|j| get(&f.evidence[j]))))
            };
            if let Some((primary, ids, offsets)) = detail.as_mut() {
                let winner = if w.x >= w.y.max(w.z) {
                    a
                } else if w.y > w.z {
                    b
                } else {
                    g
                };
                ids[i * 3] = primary[winner].0;
                ids[i * 3 + 1] = (255. * primary[winner].1).round() as u8;
                ids[i * 3 + 2] = 255;
                let code = (32768. + 500000. * channel(|e| e.shift)).round() as u16;
                offsets[i * 2..i * 2 + 2].copy_from_slice(&code.to_be_bytes());
            }
            buf[i * 3] = channel(|e| e.votes as f32).round() as u8;
            buf[i * 3 + 1] = (255. * channel(|e| e.conflict as u8 as f32)).round() as u8;
            buf[i * 3 + 2] = (128. + 5000. * channel(|e| e.shift)).round() as u8;
        }
        support[i] = views
            .iter()
            .filter(|s| {
                s.cam.eye.dot(n) > 0.12
                    && s.visible(p, 1.5 * surface::SIDE / c.grid as f32).is_some()
            })
            .count() as u8;
        let dst = &mut color[i * 3..i * 3 + 3];
        dst.fill(122);
        if let Some(j) = labels[face].view {
            let s = &views[j];
            if let Some(k) = s.index(s.cam.project(p)) {
                dst.copy_from_slice(&s.rgb[k * 3..k * 3 + 3])
            }
        }
    });
    if let Some((_, ids, offsets)) = detail {
        save("influence", 3, &ids)?;
        save("offset", 2, &offsets)?;
    }
    if let Some(buf) = info {
        save("fusion", 3, &buf)?;
    }
    save("normal", 3, &normal)?;
    save("support", 1, &support)?;
    save("part", 1, &parts)?;
    save("texture_view", 1, &textures)?;
    save("stereo", 1, &stereo)?;
    save("preview", 3, &color)?;
    Ok(Report {
        id,
        frame: v.frame,
        time_s: v.time,
        yaw_deg: v.yaw,
        right: v.cam.right.to_array(),
        up: v.cam.up.to_array(),
        toward_eye: v.cam.eye.to_array(),
        center_px: v.cam.center.to_array(),
        size: [v.w, v.h],
        iou: overlap as f32 / union.max(1) as f32,
        clipped,
    })
}

pub fn query(dir: &Path, doc: &Value, frame: usize, x: usize, y: usize) -> Result<Value> {
    let views: Vec<Report> = serde_json::from_value(doc["views"].clone())?;
    let view = views
        .iter()
        .find(|v| v.frame == frame)
        .ok_or_else(|| Error::Invalid("frame not sampled".into()))?;
    let [w, h] = view.size;
    require(
        (1..=2700).contains(&w) && (1..=1080).contains(&h) && x < w && y < h,
        "pixel or dimensions out of bounds",
    )?;
    let folder = dir.join(format!("frame-{frame:06}"));
    let pixel = |name: &str, n: usize| -> Result<Vec<u8>> {
        let file = fs::File::open(folder.join(format!("{name}.png")))?;
        let mut reader = png::Decoder::new(io::BufReader::new(file)).read_info()?;
        let info = reader.info();
        require(
            info.width == w as u32
                && info.height == h as u32
                && !info.interlaced
                && info.color_type
                    == if n == 3 {
                        png::ColorType::Rgb
                    } else {
                        png::ColorType::Grayscale
                    }
                && info.bit_depth
                    == if n == 2 {
                        png::BitDepth::Sixteen
                    } else {
                        png::BitDepth::Eight
                    },
            "unexpected PNG layout",
        )?;
        for _ in 0..y {
            reader.next_row()?;
        }
        let row = reader
            .next_row()?
            .ok_or_else(|| Error::Invalid("missing PNG row".into()))?;
        Ok(row.data()[x * n..(x + 1) * n].to_vec())
    };
    let buf = pixel("depth", 2)?;
    let code = u16::from_be_bytes([buf[0], buf[1]]);
    if code == 0 {
        return Ok(json!({"frame":frame,"pixel":[x,y],"status":"background"}));
    }
    let depth = code as f32 / 20000.;
    let uv = (Vec2::new(x as f32, y as f32) - Vec2::from(view.center_px)) / h as f32;
    let xyz = Vec3::from(view.right) * uv.x - Vec3::from(view.up) * uv.y
        + Vec3::from(view.toward_eye) * (1.5 - depth);
    let index = pixel("part", 1)?[0] as usize;
    let tex = pixel("texture_view", 1)?[0] as usize;
    require(
        index > 0 && doc["summary"]["parts"][index - 1]["id"].is_string() && tex <= views.len(),
        "invalid labels",
    )?;
    let source = (tex > 0).then(|| views[tex - 1].id.as_str());
    let n = pixel("normal", 3)?
        .into_iter()
        .map(|b| b as f32 / 127.5 - 1.)
        .collect::<Vec<_>>();
    let mut result = json!({"frame":frame,"pixel":[x,y],"status":"geometrically_inferred","part":doc["summary"]["parts"][index-1]["id"],"xyz_relative":xyz.to_array(),"depth_relative":depth,"normal_world":n,"texture_source":source,"support_views":pixel("support",1)?[0],"stereo_weight":pixel("stereo",1)?[0] as f32/255.,"in_source_mask":pixel("mask",1)?[0]>0});
    let tsdf = doc["history"][1]["operation"] == "tsdf.v1";
    if tsdf || doc["history"][1]["operation"] == "fuse.v1" {
        let info = pixel("fusion", 3)?;
        let ne = pixel("neural", 2)?;
        result["neural"] = json!({"relative_inverse_code":u16::from_be_bytes([ne[0],ne[1]]),"inlier_views":info[0],"conflict_weight":info[1]as f32/255.,"normal_offset":(info[2]as f32-128.)/5000.});
    }
    if tsdf {
        let ids = pixel("influence", 3)?;
        let offset = pixel("offset", 2)?;
        let k = ids[0] as usize;
        require(k <= views.len(), "invalid primary source")?;
        result["neural"]["primary"] = json!((k > 0).then(|| views[k - 1].id.as_str()));
        result["neural"]["primary_weight"] = json!(ids[1] as f32 / 255.);
        result["neural"]["normal_offset"] =
            json!((u16::from_be_bytes([offset[0], offset[1]]) as f32 - 32768.) / 500000.);
    }
    Ok(result)
}
