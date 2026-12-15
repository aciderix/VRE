use super::*;

pub(super) struct Field {
    pub front: Vec<f32>,
    pub rear: Vec<f32>,
    pub seat: Vec<f32>,
    pub reverse: Option<usize>,
    pub stats: Value,
}
fn uv(i: usize, w: usize) -> Vec2 {
    Vec2::new((i % w) as f32, (i / w) as f32)
}

// Weighted separable convolution of masked signals, normalized only at the end.
fn blur(mut a: Vec<Vec2>, w: usize, r: usize) -> Vec<Vec2> {
    let h = a.len() / w;
    let mut tmp = vec![Vec2::ZERO; a.len()];
    for _ in 0..2 {
        for (u, v) in [(w, h), (h, w)] {
            for y in 0..v {
                let row = &a[y * u..(y + 1) * u];
                let mut acc = row[..r].iter().copied().sum::<Vec2>();
                for x in 0..u {
                    if x + r < u {
                        acc += row[x + r];
                    }
                    if x > r {
                        acc -= row[x - r - 1];
                    }
                    tmp[x * v + y] = acc / (2 * r + 1) as f32;
                }
            }
            std::mem::swap(&mut tmp, &mut a);
        }
    }
    a
}

fn fine_depth(
    v: &View,
    ids: &[u8],
    job: &Recipe,
    dir: &Path,
    device: Device,
    cancel: &AtomicBool,
) -> Result<(Vec<f32>, Value)> {
    let (w, h) = (v.w, v.h);
    let mut delta = vec![0.; ids.len()];
    let parts: Vec<_> = job
        .pieces
        .iter()
        .enumerate()
        .filter(|(_, p)| p.detail > 0.)
        .collect();
    let frames: Vec<_> = parts
        .iter()
        .map(|(_, p)| {
            let [a, b, c, d] = bounds(p);
            let side = ((c - a).max(d - b) * 5 / 4).clamp(48, h.min(w));
            let x = ((a + c) / 2).saturating_sub(side / 2).min(w - side);
            let y = ((b + d) / 2).saturating_sub(side / 2).min(h - side);
            ([w, h, x, y, side], v.rgb.as_slice())
        })
        .collect();
    if frames.is_empty() {
        return Ok((delta, Value::Null));
    }
    let tmp = dir.join("worker");
    fs::create_dir(&tmp)?;
    let runtime = depth::crops(&tmp, &frames, device, cancel)?;
    let mut runs = vec![];
    for (j, &(index, p)) in parts.iter().enumerate() {
        checkpoint(cancel)?;
        let file = tmp.join(format!("{j}.depth"));
        let raw = depth::load(&file)?;
        let [_, _, x, y, n] = frames[j].0;
        let mut sample = vec![Vec2::ZERO; n * n];
        for (k, a) in sample.iter_mut().enumerate() {
            let i = (y + k / n) * w + x + k % n;
            if ids[i] as usize != index + 1 {
                continue;
            }
            let point = ((uv(k, n) + Vec2::splat(0.5)) * (depth::N as f32 / n as f32)
                - Vec2::splat(0.5))
            .clamp(Vec2::ZERO, Vec2::splat(516.999));
            let k0 = point.x as usize + point.y as usize * depth::N;
            let f = point.fract();
            let at = |b: usize| raw[b] + f.x * (raw[b + 1] - raw[b]);
            *a = Vec2::new(at(k0) * (1. - f.y) + at(k0 + depth::N) * f.y, 1.);
        }
        let base = blur(sample.clone(), n, (n / 24).clamp(3, 18));
        let mut hp = vec![];
        for (k, (a, b)) in sample.iter().zip(base).enumerate() {
            if a.y > 0. && b.y > 0.28 {
                hp.push(((y + k / n) * w + x + k % n, (a.x - b.x / b.y) * b.y.sqrt()));
            }
        }
        let mut mag: Vec<_> = hp.iter().map(|(_, x)| x.abs()).collect();
        mag.sort_unstable_by(f32::total_cmp);
        let p90 = mag.get(mag.len() * 9 / 10).copied().unwrap_or_default();
        let limit = (n as f32 / h as f32 * 0.012).min(0.0045) * p.detail;
        for (i, d) in hp {
            delta[i] = -limit * (d / p90.max(0.015)).tanh();
        }
        let name = format!("{}.f32", p.id);
        runs.push(json!({"id":p.id,"crop":frames[j].0,"sha256":digest(&file)?,"path":name,"p90":p90,"limit":limit}));
        fs::rename(file, dir.join(name))?;
    }
    fs::remove_dir_all(tmp)?;
    Ok((
        delta,
        json!({"model_sha256":depth::MODEL,"runtime":runtime,"side":depth::N,"crops":runs}),
    ))
}
// Diffuse only along the foreground near the silhouette. This prevents
// isolated edge spikes without blurring the relief in the interior.
fn relax_rim(values: &mut [f32], dt: &[f32], w: usize, band: f32) {
    let rim: Vec<_> = dt
        .iter()
        .enumerate()
        .filter(|&(_, &d)| d > 0. && d < band)
        .map(|(i, &d)| (i, (1. - d / band).sqrt()))
        .collect();
    let mut second = values.to_vec();
    for _ in 0..28 {
        for &(i, weight) in &rim {
            let mut sum = values[i];
            let mut n = 1.;
            for j in [i.wrapping_sub(w), i + w, i.wrapping_sub(1), i + 1] {
                if j < dt.len() && dt[j] > 0. && (i % w).abs_diff(j % w) <= 1 {
                    sum += values[j];
                    n += 1.;
                }
            }
            second[i] = values[i] + weight * (sum / n - values[i]);
        }
        for &(i, _) in &rim {
            values[i] = second[i];
        }
    }
}

pub(super) fn encode(v: &[f32], w: usize, h: usize) -> Result<Vec<u8>> {
    let buf: Vec<_> = v
        .iter()
        .flat_map(|x| ((x * 20000.).round() as u16).to_be_bytes())
        .collect();
    render::png_bytes(w, h, 2, &buf)
}

pub(super) fn solve(
    base: &Path,
    views: &[View],
    ids: &[u8],
    job: &Recipe,
    dir: &Path,
    device: Option<Device>,
    cancel: &AtomicBool,
) -> Result<Field> {
    let v = &views[0];
    let (w, h) = (v.w, v.h);
    let map = image(&base.join("neural.png"), [w, h], 2)?;
    let path = base.join("alignment.json");
    require(
        path.metadata()?.len() < 8192,
        "alignment metadata too large",
    )?;
    let fit: Value = serde_json::from_slice(&fs::read(path)?)?;
    require(
        fit["fit"]["usable"] == true && fit["frame"] == v.frame,
        "reference depth rejected by parent, choose a different frame",
    )?;
    let scalar = |a: &Value| {
        a.as_f64()
            .filter(|x| x.abs() < 1e5)
            .map(|x| x as f32)
            .ok_or_else(|| Error::Invalid("invalid alignment".into()))
    };
    let (lo, hi) = (scalar(&fit["raw_min"])?, scalar(&fit["raw_max"])?);
    let (scale, offset) = (
        scalar(&fit["fit"]["scale"])?,
        scalar(&fit["fit"]["offset"])?,
    );
    require(hi > lo && scale > 0., "invalid depth range")?;
    let mut front = vec![0.; w * h];
    let mut residual = vec![Vec2::ZERO; w * h];
    let mut completed = vec![false; w * h];
    for (i, &bytes) in map.as_chunks::<2>().0.iter().enumerate() {
        if ids[i] == 0 {
            continue;
        }
        let code = u16::from_be_bytes(bytes);
        if code == 0 && job.fill_clip {
            completed[i] = true;
            continue;
        }
        require(code > 0, "missing neural samples")?;
        let near = (lo + (hi - lo) * (code - 1) as f32 / 65534.) * scale + offset;
        front[i] = 1.5 - near.clamp(-0.65, 0.65);
        if v.z[i].is_finite() {
            residual[i] = Vec2::new((v.z[i] - front[i]).clamp(-0.09, 0.09), 1.);
        }
    }
    if completed.contains(&true) {
        // Use the nearby reconstructed depth where the foreground guide
        // recovers a highlight discarded by the automatic mask.
        let known = front
            .iter()
            .enumerate()
            .map(|(i, &z)| {
                if z > 0. && v.z[i].is_finite() {
                    Vec2::new(v.z[i], 1.)
                } else {
                    Vec2::ZERO
                }
            })
            .collect();
        let estimates = blur(known, w, (h / 28).max(4));
        for (i, &missing) in completed.iter().enumerate() {
            if !missing {
                continue;
            }
            let a = estimates[i];
            require(a.y > 0.01, "filled guide beyond depth support")?;
            front[i] = a.x / a.y;
        }
    }
    let low = blur(residual, w, (h / 24).max(3));
    let (delta, local) = if let Some(mode) = device {
        fine_depth(v, ids, job, dir, mode, cancel)?
    } else {
        (vec![0.; w * h], Value::Null)
    };
    for (i, z) in front.iter_mut().enumerate() {
        if ids[i] == 0 {
            continue;
        }
        if !completed[i] {
            *z += low[i].x / low[i].y.max(0.16);
        }
        if v.z[i].is_finite() {
            *z += 0.12 * (v.z[i] - *z).clamp(-0.04, 0.04);
        }
        *z += delta[i];
    }
    // Neural estimates often pick up the studio background along a silhouette.
    // Extrapolate from its interior, using progressively wider support on thin rims.
    let dt = video::signed_distance(&ids.iter().map(|&id| id != 0).collect::<Vec<_>>(), w, h);
    let margin = (h as f32 / 120.).clamp(2., 9.);
    let weighted: Vec<_> = front
        .iter()
        .zip(&dt)
        .map(|(&z, &d)| {
            let weight = ((d - 1.) / margin).clamp(0., 1.).powi(2);
            Vec2::new(z * weight, weight)
        })
        .collect();
    let fine = blur(weighted.clone(), w, margin.ceil() as usize);
    let coarse = blur(weighted, w, (h / 40).max(4));
    for (i, d) in dt.iter().copied().enumerate() {
        if d < 0. || d > margin * 1.65 {
            continue;
        }
        let val = if fine[i].y > 0.065 {
            fine[i]
        } else {
            coarse[i]
        };
        let estimate = if val.y > 0.001 {
            val.x / val.y
        } else if v.z[i].is_finite() {
            v.z[i]
        } else {
            1.5
        };
        let alpha = ((d - margin * 0.55) / margin).clamp(0., 1.);
        front[i] = estimate + alpha * (front[i] - estimate);
    }

    relax_rim(&mut front, &dt, w, margin * 1.6);
    // Transfer labels to near cameras through their z buffers. Require both a
    // photometric match and a visible projected depth. Resolve collisions by depth.
    let mut count = vec![0u8; w * h];
    let mut corrections = vec![Vec2::ZERO; w * h];
    let mut propagated = vec![];
    let mut reverse = None;
    let mut rear = vec![0f32; w * h];
    for (j, q) in views.iter().enumerate().skip(1) {
        checkpoint(cancel)?;
        let cos = q.cam.eye.dot(v.cam.eye);
        if cos < -0.8 {
            reverse = Some(j);
            for (i, &z) in q.z.iter().enumerate() {
                if z.is_finite() {
                    let p = unproject(q.cam, uv(i, w), z);
                    if let Some(k) = v.index(v.cam.project(p))
                        && ids[k] != 0
                    {
                        rear[k] = rear[k].max(v.cam.depth(p));
                    }
                }
            }
            continue;
        }
        if !(0.36..0.995).contains(&cos) {
            continue;
        }
        let mut transferred = vec![0; w * h];
        let mut nearest = vec![f32::INFINITY; w * h];
        for (i, &z) in front.iter().enumerate() {
            if z == 0. {
                continue;
            }
            let p = unproject(v.cam, uv(i, w), z);
            let d = q.cam.depth(p);
            let Some(k) = q.index(q.cam.project(p)) else {
                continue;
            };
            let dz = q.z[k] - d;
            if dz.abs() > 0.024 {
                continue;
            }
            let err = (0..3)
                .map(|l| q.rgb[k * 3 + l].abs_diff(v.rgb[i * 3 + l]) as f32)
                .sum::<f32>()
                / 3.;
            if err > 42. {
                continue;
            }
            count[i] += 1;
            let weight = (1. - err / 48.) * (1. - dz.abs() / 0.026) * cos;
            corrections[i] += Vec2::new(weight * (dz / cos).clamp(-0.009, 0.009), weight);
            if nearest[k] > d {
                nearest[k] = d;
                transferred[k] = ids[i];
            }
        }
        let path = format!("frame-{:06}-labels.png", q.frame);
        let mut pixels = vec![0; job.pieces.len() + 2];
        for &id in &transferred {
            pixels[id as usize] += 1;
        }
        propagated.push(json!({"frame":q.frame,"path":path,"pixels":&pixels[1..]}));
        fs::write(dir.join(path), render::png_bytes(w, h, 1, &transferred)?)?;
    }
    let corr = blur(corrections, w, 3);
    let mut completion = vec![0; w * h * 3];
    let mut back = vec![Vec2::ZERO; w * h];
    for i in 0..ids.len() {
        if ids[i] == 0 {
            continue;
        }
        front[i] += 0.4 * corr[i].x / corr[i].y.max(1.);
        if !v.z[i].is_finite() || completed[i] {
            completion[i * 3] = 255;
        }
        if rear[i] > front[i] + 0.005 {
            back[i] = Vec2::new(rear[i], 1.);
        } else {
            completion[i * 3 + 1] = 255;
        }
    }
    let small = blur(back.clone(), w, 2);
    let wide = blur(back, w, (h / 28).max(3));
    let mut seat = front.clone();
    for (i, &id) in ids.iter().enumerate() {
        if id == 0 {
            continue;
        }
        let inset = job
            .pieces
            .get(id as usize - 1)
            .and_then(|p| p.inset)
            .unwrap_or_default();
        if inset > 0. {
            completion[i * 3 + 2] = 255;
        }
        seat[i] = front[i] + inset;
        let estimate = if small[i].y > 0.1 {
            small[i].x / small[i].y
        } else if wide[i].y > 0.05 {
            wide[i].x / wide[i].y
        } else {
            3. - front[i]
        };
        rear[i] = estimate.max(seat[i] + 0.005);
        // Taper only when the recipe opts in. Keep flat sides on boxes.
        if job.rounding > 0. {
            let ratio = (dt[i] / (job.rounding * h as f32)).clamp(0., 1.);
            let taper = (1. - (1. - ratio).powi(2)).sqrt();
            let gap = rear[i] - seat[i] - 0.005;
            rear[i] -= gap * (1. - taper);
        }
        if let Some(cap) = job
            .pieces
            .get(id as usize - 1)
            .and_then(|p| p.max_thickness)
        {
            rear[i] = rear[i].min(front[i] + cap);
        }
        if (rear[i] - estimate).abs() > 1e-5 {
            completion[i * 3 + 1] = 255;
        }
    }
    let original = rear.clone();
    relax_rim(&mut rear, &dt, w, margin * 2.);
    for (i, &id) in ids.iter().enumerate() {
        if id == 0 {
            continue;
        }
        rear[i] = rear[i].max(seat[i] + 0.005);
        if let Some(cap) = job
            .pieces
            .get(id as usize - 1)
            .and_then(|p| p.max_thickness)
        {
            rear[i] = rear[i].min(front[i] + cap);
        }
        if (rear[i] - original[i]).abs() > 0.001 {
            completion[i * 3 + 1] = 255;
        }
    }
    fs::write(
        dir.join("completion.png"),
        render::png_bytes(w, h, 3, &completion)?,
    )?;
    fs::write(dir.join("support.png"), render::png_bytes(w, h, 1, &count)?)?;
    fs::write(dir.join("depth.png"), encode(&front, w, h)?)?;
    fs::write(dir.join("rear.png"), encode(&rear, w, h)?)?;
    let evidence:Vec<_>=(1..=job.pieces.len()+1).map(|id|{
        let mut n=0;let mut valid=0;let mut missing=0;let mut inferred=0;
        for (i,&a) in ids.iter().enumerate(){if a as usize==id{
            n+=1;valid+=usize::from(count[i]>=2);missing+=usize::from(completion[i*3]>0);inferred+=usize::from(completion[i*3+1]>0);
        }}
        json!({"part_index":id,"pixels":n,"supported_by_two_oblique_views":valid,"without_parent_front":missing,"inferred_rear":inferred})
    }).collect();
    let stats = json!({"local":local,"projected":propagated,"parts":evidence,"reverse_frame":reverse.map(|k|views[k].frame)});
    Ok(Field {
        front,
        rear,
        seat,
        reverse,
        stats,
    })
}
