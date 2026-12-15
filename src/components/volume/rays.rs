use super::*;
// Break ties when a parallel wall projects precisely onto a row of pixels.
pub(super) const OFFSET: Vec2 = Vec2::new(0.03125, 0.046875);

pub(super) const FILES: [&str; 6] = [
    "anchor.png",
    "relief.png",
    "surface.ply",
    "model.glb",
    "layers.bin",
    "layers.png",
];

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Span {
    pub(super) near: f32,
    pub(super) far: f32,
    support: u64,
}

pub(super) fn spans(hits: &mut [(f32, bool)], min_gap: f32) -> Option<Vec<Span>> {
    if hits.len() >= 128 {
        return None;
    }
    hits.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
    let mut entry = None;
    let mut result: Vec<Span> = vec![];
    // Rasterization may visit both triangles of the same quad on an edge.
    for group in hits.chunk_by(|a, b| (a.0 - b.0).abs() < 0.00001) {
        let (z, enter) = group[0];
        if group.iter().any(|q| q.1 != enter) {
            continue;
        }
        if enter {
            if entry.replace(z).is_some() {
                return None;
            }
        } else {
            let near = entry.take()?;
            if let Some(last) = result.last_mut()
                && near - last.far < min_gap
            {
                last.far = z;
            } else {
                result.push(Span {
                    near,
                    far: z,
                    support: 0,
                });
            }
        }
    }
    entry.is_none().then_some(result)
}

pub(super) fn write(
    dir: &Path,
    v: &View,
    m: &Mesh,
    masks: &[&View],
    job: &Job,
    cancel: &AtomicBool,
) -> Result<Value> {
    use std::io::Write;
    let mut hits = vec![Vec::new(); v.w * v.h];

    render::raster_offset(v, m, OFFSET, |i, z, f, _| {
        let [a, b, c] = m.t[f].map(|k| m.p[k]);
        if hits[i].len() >= 128 {
            return;
        }
        hits[i].push((z, (b - a).cross(c - a).dot(v.cam.eye) > 0.));
    });
    let mut bins = io::BufWriter::new(fs::File::create(dir.join("layers.bin"))?);
    let mut pixels = vec![0; v.w * v.h * 3];
    let mut max_count = 0;
    let mut best = None;
    let mut widest = 0.;
    let mut counts = [0usize; 5];
    let mut rejected = 0;
    let mut supported = 0;
    let mut gaps = 0;
    let mut ray_count = 0;
    let min_gap = job.step_px as f32 / v.cam.scale;
    for (i, hits) in hits.iter_mut().enumerate() {
        if i % 16384 == 0 {
            checkpoint(cancel)?;
        }
        let Some(mut intervals) = spans(hits, min_gap) else {
            rejected += 1;
            bins.write_all(&[255])?;
            pixels[3 * i..3 * i + 3].copy_from_slice(&[244, 82, 59]);
            continue;
        };
        let n = intervals.len();
        counts[n.min(4)] += 1;
        max_count = max_count.max(n);
        bins.write_all(&[n as u8])?;
        if n == 0 {
            continue;
        }
        let x = i % v.w;
        let y = i / v.w;
        let mut verified = false;
        for j in 1..n {
            let a = intervals[j - 1].far;
            let b = intervals[j].near;
            let points = [0.25, 0.5, 0.75].map(|t| {
                unproject(
                    v.cam,
                    Vec2::new(x as f32, y as f32) + OFFSET,
                    a + (b - a) * t,
                )
            });
            let mut bits = 0_u64;
            for (k, q) in masks.iter().enumerate() {
                if points.iter().all(|&p| {
                    let uv = q.cam.project(p);
                    uv.x >= 0.
                        && uv.y >= 0.
                        && uv.x < (q.w - 1) as f32
                        && uv.y < (q.h - 1) as f32
                        && q.distance(uv) < -job.margin_px
                }) {
                    bits |= 1 << k;
                }
            }
            gaps += 1;
            intervals[j].support = bits;
            if bits.count_ones() as usize >= job.votes {
                supported += 1;
                verified = true;
                if b - a > widest {
                    widest = b - a;
                    best = Some([x, y]);
                }
            }
        }
        ray_count += usize::from(verified);
        let color = match (n, verified) {
            (1, _) => [82, 106, 120],
            (_, false) => [228, 165, 73],
            (2, true) => [51, 215, 184],
            _ => [189, 249, 224],
        };
        pixels[3 * i..3 * i + 3].copy_from_slice(&color);
        for span in intervals {
            bins.write_all(&span.near.to_le_bytes())?;
            bins.write_all(&span.far.to_le_bytes())?;
            bins.write_all(&span.support.to_le_bytes())?;
        }
    }
    bins.flush()?;
    fs::write(
        dir.join("layers.png"),
        render::png_bytes(v.w, v.h, 3, &pixels)?,
    )?;
    Ok(
        json!({"offset_px":OFFSET.to_array(),"rays_0_1_2_3_4plus":counts,"max_intervals":max_count,"ambiguous":rejected,"minimum_gap":min_gap,"gaps":gaps,"supported_gaps":supported,"supported_rays":ray_count,"widest_supported_gap":best.map(|_|widest),"sample_pixel":best}),
    )
}

pub(super) fn read(dir: &Path) -> Result<Value> {
    let path = dir.join("volume.json");
    require(
        path.metadata()?.len() < 2_000_000,
        "oversized volume manifest",
    )?;
    let doc: Value = serde_json::from_slice(&fs::read(path)?)?;
    require(
        doc["schema_version"] == 1 && doc["history"][0]["operation"] == "volume.v1",
        "unsupported volume",
    )?;
    let v: Report = serde_json::from_value(doc["reference"].clone())?;
    v.camera()?;
    let job: Job = serde_json::from_value(doc["history"][0]["settings"].clone())?;
    job.validate()?;
    require(
        doc["summary"]["target"] == job.part
            && doc["inputs"].as_array().is_some_and(|s| s.len() <= 48),
        "inconsistent volume",
    )?;
    for name in FILES {
        require(
            doc["sha256"][name] == digest(&dir.join(name))?,
            "volume data hash mismatch",
        )?;
    }
    if doc["history"][1]["operation"] == "sculpt.v1" {
        let pieces = doc["summary"]["art"]["pieces"]
            .as_array()
            .ok_or_else(|| Error::Invalid("missing sculpted pieces".into()))?;
        require(
            (1..=24).contains(&pieces.len())
                && doc["summary"]["parts"]
                    .as_array()
                    .is_some_and(|p| p.len() == pieces.len() + 1),
            "invalid sculpted part count",
        )?;
        for (i, p) in pieces.iter().enumerate() {
            let id = p["id"].as_str().unwrap_or_default();
            require(
                valid_id(id)
                    && doc["summary"]["parts"][i]["id"] == id
                    && p["sha256"] == digest(&dir.join("parts").join(format!("{id}.ply")))?,
                "sculpted part hash or id mismatch",
            )?;
        }
        for name in art::FILES {
            require(
                doc["sha256"][name] == digest(&dir.join(name))?,
                "art data hash mismatch",
            )?;
        }
    }
    Ok(doc)
}

pub(crate) fn inspect(dir: &Path) -> Result<Value> {
    Ok(read(dir)?["summary"].take())
}

pub(crate) fn query(dir: &Path, frame: usize, x: usize, y: usize) -> Result<Value> {
    use std::io::Read;
    let doc = read(dir)?;
    let v: Report = serde_json::from_value(doc["reference"].clone())?;
    require(
        v.frame == frame && x < v.size[0] && y < v.size[1],
        "expected reference frame and valid pixel",
    )?;
    let sources: Vec<_> = doc["inputs"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|q| q["carving"] == true)
        .map(|q| &q["frame"])
        .collect();
    let mut reader = io::BufReader::new(fs::File::open(dir.join("layers.bin"))?);
    let index = x + v.size[0] * y;
    let anchor = match image(&dir.join("anchor.png"), v.size, 1)?[index] {
        0 => "outside_grid",
        85 => "retained",
        170 => "filled_to_solid",
        255 => "short_backing",
        _ => return Err(Error::Invalid("invalid anchor code".into())),
    };
    let camera = v.camera()?;
    let mut data = [0; 1024];
    let mut result = vec![];
    let mut status = "outside_target";
    for i in 0..=index {
        let mut count = [0];
        reader.read_exact(&mut count)?;
        let n = count[0] as usize;
        if n == 255 {
            if i == index {
                status = "ambiguous";
            }
            continue;
        }
        require(n <= 64, "invalid ray count")?;
        reader.read_exact(&mut data[..16 * n])?;
        if i != index || n == 0 {
            continue;
        }
        status = "inferred_intervals";
        let mut prev = 0.;
        for b in data[..16 * n].as_chunks::<16>().0 {
            let near = f32::from_le_bytes(b[0..4].try_into().unwrap());
            let far = f32::from_le_bytes(b[4..8].try_into().unwrap());
            let bits = u64::from_le_bytes(b[8..].try_into().unwrap());
            require(
                near > prev
                    && far > near
                    && far < 4.
                    && bits >> sources.len() == 0
                    && (prev > 0. || bits == 0),
                "invalid ray data",
            )?;
            let support: Vec<_> = sources
                .iter()
                .enumerate()
                .filter(|(k, _)| bits & (1 << k) != 0)
                .map(|(_, f)| *f)
                .collect();
            let gap=(prev>0.).then(||json!({"width":near-prev,"background_frames_at_three_samples":support,"meets_vote_threshold":support.len() as u64>=doc["history"][0]["settings"]["votes"].as_u64().unwrap()}));
            let pos = |z| unproject(camera, Vec2::new(x as f32, y as f32) + OFFSET, z).to_array();
            result.push(json!({"near":near,"far":far,"entry":pos(near),"exit":pos(far),"preceding_gap":gap}));
            prev = far;
        }
    }
    let detail = if doc["history"][1]["operation"] == "sculpt.v1" {
        let k = image(&dir.join("guides.png"), v.size, 1)?[index] as usize;
        let delta = image(&dir.join("delta.png"), v.size, 2)?;
        let code = u16::from_be_bytes([delta[2 * index], delta[2 * index + 1]]);
        let curve = if k == 0 {
            Value::Null
        } else {
            doc["history"][1]["study"]["strokes"][k - 1]["id"].clone()
        };
        json!({"guide":curve,"scene_lift_px":(code>0).then_some((code as f32-32768.)/4096.)})
    } else {
        Value::Null
    };
    Ok(
        json!({"art":detail,"anchor_nearest":anchor,"part":doc["summary"]["target"],"status":status,"pixel":[x,y],"frame":frame,"units":"relative_frame_height","intervals":result}),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn winding_order_shared_sides_and_thin_gaps() {
        let mut hits = [
            (1.7, false),
            (1.2, true),
            (1.2, true),
            (1.3, false),
            (1.302, true),
            (1.4, false),
            (1.6, true),
        ];
        let r = spans(&mut hits, 0.01).unwrap();
        assert_eq!(
            r,
            vec![
                Span {
                    near: 1.2,
                    far: 1.4,
                    support: 0
                },
                Span {
                    near: 1.6,
                    far: 1.7,
                    support: 0
                }
            ]
        );
        assert!(spans(&mut [(1.2, true)], 0.).is_none());
        assert!(spans(&mut [(1.2, false), (1.3, true)], 0.).is_none());
    }
}
