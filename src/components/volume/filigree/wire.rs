use super::*;

#[derive(Deserialize)]
pub(super) struct Curve {
    pub id: String,
    points: Vec<Point>,
}
#[derive(Deserialize)]
struct Point {
    pixel: [f32; 2],
    position: [f32; 3],
    normal_px: [f32; 2],
}

// The strongest bilateral edges are an artistic width cue, never a metric diameter.
fn width(v: &View, q: Vec2, normal: Vec2, base: f32) -> f32 {
    let luma = |p| {
        v.index(p).map(|i| {
            let c = &v.rgb[3 * i..3 * i + 3];
            0.299 * c[0] as f32 + 0.587 * c[1] as f32 + 0.114 * c[2] as f32
        })
    };
    let edge = |s: f32| {
        let mut best = (12., base);
        for j in 0..=10 {
            let d = base * (0.5 + j as f32 * 0.1);
            let f = |delta| luma(q + normal * (s * (d + delta)));
            if let (Some(a), Some(b)) = (f(-0.65), f(0.65)) {
                let score = (a - b).abs();
                if score > best.0 {
                    best = (score, d);
                }
            }
        }
        best.1
    };
    base * 0.35 + 0.325 * (edge(-1.) + edge(1.))
}

pub(super) fn neighbor(i: usize, k: isize, n: usize, closed: bool) -> usize {
    let j = i as isize + k;
    (if closed {
        j.rem_euclid(n as isize)
    } else {
        j.clamp(0, n as isize - 1)
    }) as usize
}

pub(super) fn sweep(
    v: &View,
    line: &Curve,
    spec: &Wire,
    mut weave: Option<&mut weave::Weave>,
    cancel: &AtomicBool,
) -> Result<(Mesh, Value)> {
    let base = spec.radius_px;
    require(
        (4..=4096).contains(&line.points.len()),
        "invalid curve length",
    )?;
    let mut samples = vec![];
    for pt in &line.points {
        let p = Vec3::from(pt.position);
        let q = Vec2::from(pt.pixel);
        let normal = Vec2::from(pt.normal_px).normalize_or_zero();
        require(
            v.index(q).is_some()
                && p.abs().max_element() <= 4.
                && v.cam.project(p).distance(q) < 0.01
                && normal.is_normalized(),
            "invalid 3D guide",
        )?;
        let r = width(v, q, normal, base);
        samples.push((q, v.cam.depth(p), r));
    }
    let closed = spec.closed;
    if closed {
        require(
            samples[0].0.distance(samples.last().unwrap().0) <= 3.,
            "open guide cannot be looped",
        )?;
        samples.push(samples[0]);
    }
    let mut arc = vec![0.];
    for pair in samples.windows(2) {
        let d = pair[0].0.distance(pair[1].0);
        require(d <= 6., "gap in guide exceeds six pixels")?;
        arc.push(arc.last().unwrap() + d);
    }
    let length = *arc.last().unwrap();
    require((5.0..=3072.).contains(&length), "invalid wire arc")?;
    let segments = (length / 1.25).ceil() as usize;
    let n = segments + usize::from(!closed);
    let at = |i, k| neighbor(i, k, n, closed);
    // Resample in image arc length so that irregular spacing and spikes in
    // monocular depth do not dictate tessellation or the smoothing bandwidth.
    let mut path = vec![];
    for i in 0..n {
        let t = length * (i as f32 / segments as f32);
        let j = arc.partition_point(|&s| s < t).clamp(1, arc.len() - 1);
        let f = ((t - arc[j - 1]) / (arc[j] - arc[j - 1]).max(1e-6)).clamp(0., 1.);
        let (q, z, r) = samples[j - 1];
        let (q1, z1, r1) = samples[j];
        path.push((q.lerp(q1, f), z + (z1 - z) * f, r + (r1 - r) * f));
    }
    let mut axis = vec![];
    let mut radii = vec![];
    for i in 0..n {
        let (mut q, mut z, mut radius) = (Vec2::ZERO, 0., 0.);
        let mut weights = Vec3::ZERO;
        for k in -16..=16 {
            let (uv, d, r) = path[at(i, k)];
            let gauss = |sigma: f32| (-0.5 * (k as f32 / sigma).powi(2)).exp();
            let w = Vec3::new(1.55, 5.5, 2.4).map(gauss);
            q += uv * w.x;
            z += d * w.y;
            radius += r * w.z;
            weights += w;
        }
        axis.push(unproject(
            v.cam,
            q / weights.x,
            z / weights.y - spec.lift_px / v.cam.scale,
        ));
        radii.push(radius / weights.z);
    }
    let mut shifts = vec![0.; n];
    if let Some(state) = weave.as_ref()
        && !closed
    {
        shifts = state.route(v.cam, &axis, &radii, cancel)?;
        for (p, s) in axis.iter_mut().zip(&shifts) {
            *p += v.cam.eye * (*s / v.cam.scale);
        }
    }
    let mut tangents = vec![];
    for i in 0..n {
        let a = axis[i] - axis[at(i, -1)];
        let b = axis[at(i, 1)] - axis[i];
        let tangent = (a + b).normalize_or_zero();
        require(
            tangent.is_normalized() && tangent.cross(v.cam.eye).length() > 0.03,
            "folded wire",
        )?;
        tangents.push(tangent);
        if closed || (i > 0 && i + 1 < n) {
            // Bound section radius by a fraction of the local circumradius.
            let turn = (a.normalize_or_zero() - b.normalize_or_zero()).length();
            radii[i] =
                radii[i].min(0.60 * v.cam.scale * a.length().min(b.length()) / turn.max(1e-5));
        }
    }
    // Propagate tighter bend limits to adjacent sections.
    for _ in 0..12 {
        let prev = radii.clone();
        for (i, r) in radii.iter_mut().enumerate() {
            *r = r.min(prev[at(i, -1)].min(prev[at(i, 1)]) + 0.15);
        }
    }
    if let Some(state) = weave.take() {
        state.remember(&axis, &radii);
    }
    let mut m = Mesh::default();
    let mut knots = vec![];
    for i in 0..n {
        let t = tangents[i];
        let u = t.cross(v.cam.eye).normalize();
        let b = t.cross(u);
        let r = radii[i];
        require(r > 0.08, "wire pinched at sharp turn")?;
        knots.push(json!({"position":axis[i].to_array(),"radius_px":r,"weave_px":shifts[i]}));
        for j in 0..SIDES {
            let (sin, cos) = phase(j).sin_cos();
            m.p.push(axis[i] + (u * cos + b * sin) * (r / v.cam.scale));
        }
    }
    bridge(&mut m, n, closed);
    if !closed {
        for i in [0, n - 1] {
            let cap = m.p.len();
            m.p.push(axis[i]);
            for j in 0..SIDES {
                let a = i * SIDES + j;
                let b = i * SIDES + (j + 1) % SIDES;
                m.t.push(if i == 0 { [cap, b, a] } else { [cap, a, b] });
            }
        }
    }
    Ok((
        m,
        json!({"class":"designed_wire","guide":line.id,"closed":closed,"length_px":length,"knots":knots}),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn loop_has_no_caps_and_gaps_are_rejected() {
        let cam = Camera::new(128, 128, 0., &Settings::default());
        let v = View {
            w: 128,
            h: 128,
            frame: 0,
            time: 0.,
            cam,
            yaw: 0.,
            rgb: vec![0; 128 * 128 * 3],
            z: vec![],
            sdf: vec![],
            grey: vec![],
        };
        let spec = Wire {
            guide: "test".into(),
            closed: true,
            radius_px: 2.,
            lift_px: 0.,
        };
        let mut line = Curve {
            id: "test".into(),
            points: (0..=96)
                .map(|i| {
                    let normal = Vec2::from_angle(std::f32::consts::TAU * i as f32 / 96.);
                    let q = cam.center + normal * 25.;
                    Point {
                        pixel: q.to_array(),
                        position: unproject(cam, q, 1.5).to_array(),
                        normal_px: normal.to_array(),
                    }
                })
                .collect(),
        };
        let build = |curve: &Curve| sweep(&v, curve, &spec, None, &AtomicBool::new(false));
        let (m, _) = build(&line).unwrap();
        assert_eq!(m.t.len(), 2 * m.p.len());
        assert_eq!(m.topology()["irregular_edges"], 0);
        line.points.drain(10..20);
        assert!(build(&line).is_err());
    }
}
