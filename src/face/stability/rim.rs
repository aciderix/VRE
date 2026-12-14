//! Refine sparse rim marks against native pixels. The initial conic, local
//! search directions and final conic use training marks only.
use super::super::{Ellipse, Image, Plane, V, difference, round3};
use serde_json::{Value, json};
use std::collections::BTreeSet;
use vre_core::{Error, Result};

fn fit(points: &[V], image: &Image) -> Result<Ellipse> {
    Ellipse::from_points(points)
        .filter(|e| {
            image.contains(e.c)
                && e.b >= 0.05 * image.w.min(image.h) as f64
                && e.a <= 0.75 * image.w.max(image.h) as f64
                && e.b / e.a >= 0.3
        })
        .ok_or_else(|| Error::precondition("no usable rim ellipse").with_target("rim_px"))
}

// Seek the strongest two-pixel Lab step near the mark, along the normal.
// Never pull a point towards a prediction to improve its test residual.
fn snap(img: &Image, e: Ellipse, p: V) -> Option<V> {
    let v = e.local(p);
    let n = V::from_angle(e.phi)
        .rotate(V::new(v.x / e.a.powi(2), v.y / e.b.powi(2)))
        .try_normalize()?;
    let sample = |q: V| {
        if !img.contains(q) {
            return None;
        }
        let i = q.y as usize * img.w + q.x as usize;
        (img.inside[i] && img.rgba[i][3] > 0)
            .then(|| img.sample(q))
            .flatten()
    };
    (-8i32..=8)
        .filter_map(|j| {
            let q = p + n * (f64::from(j) * 0.5);
            let d = difference(sample(q - n)?, sample(q + n)?);
            (d >= 12.).then_some((d, j, q))
        })
        .max_by(|a, b| a.0.total_cmp(&b.0).then_with(|| b.1.abs().cmp(&a.1.abs())))
        .map(|p| p.2)
}

pub(super) fn trial(
    img: &Image,
    hints: &[V],
    fold: usize,
    folds: usize,
) -> Result<(Plane, Value, bool)> {
    let mut train = Vec::new();
    let mut check = Vec::new();
    for (i, &p) in hints.iter().enumerate() {
        if i % folds == fold {
            check.push((i, p));
        } else {
            train.push(p);
        }
    }
    let seed = fit(&train, img)?;
    let edges: Vec<_> = train.iter().filter_map(|&p| snap(img, seed, p)).collect();
    if edges.len() < 6 {
        return Err(Error::precondition("too few supported rim marks").with_target("rim_px"));
    }
    let e = fit(&edges, img)?;
    let sectors = edges
        .iter()
        .map(|&p| e.sector(p, 12))
        .collect::<BTreeSet<_>>()
        .len();
    let mut residuals = Vec::new();
    let mut errors = Vec::new();
    for (i, p) in check {
        let hit = snap(img, seed, p);
        let residual = hit.map(|q| e.residual(q, V::ZERO).0);
        errors.extend(residual);
        residuals.push(
            json!({"index":i,"edge_px":hit.map(|q|(q+img.origin).to_array().map(round3)),
            "error_px":residual.map(round3)}),
        );
    }
    let rms = (!errors.is_empty())
        .then(|| (errors.iter().map(|x| x * x).sum::<f64>() / errors.len() as f64).sqrt());
    let ok = sectors >= 7
        && edges.len() * 5 >= train.len() * 4
        && errors.len() == residuals.len()
        && rms.is_some_and(|x| x <= 2.5)
        && errors.iter().all(|&x| x <= 5.);
    Ok((
        Plane {
            c: e.c,
            r0: e.a,
            q: e.b / e.a,
            phi: e.phi,
        },
        json!({"training_edges":edges.len(),"sectors":sectors,"held_out":residuals,
            "rms_px":rms.map(round3),"passed":ok}),
        ok,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::views::Raster;
    use vre_core::{Control, views::View};
    #[test]
    fn held_out_error_is_independent_of_fitting_on_a_rotated_cropped_rim() {
        let (s, c) = 0.62f64.sin_cos();
        let mut raster = Raster {
            width: 260,
            height: 256,
            rgba: Vec::new(),
        };
        for y in 0..256 {
            for x in 0..260 {
                let dx = x as f64 + 0.5 - 130.;
                let dy = y as f64 + 0.5 - 128.;
                let inside = ((c * dx + s * dy) / 85.).hypot((-s * dx + c * dy) / 55.) < 1.;
                raster.rgba.push(if inside {
                    [20, 60, 90, 255]
                } else {
                    [215, 145, 5, 255]
                });
            }
        }
        let v: View = serde_json::from_value(
            json!({"id":"dial","source":"source","role":"fit","window_px":[30,28,230,228]}),
        )
        .unwrap();
        let image = Image::new(&raster, &v, &Control::new()).unwrap();
        let mut marks: Vec<_> = (0..24)
            .map(|i| {
                let (y, x) = (std::f64::consts::TAU * f64::from(i) / 24.).sin_cos();
                V::new(
                    100. + c * 86. * x - s * 56. * y,
                    100. + s * 86. * x + c * 56. * y,
                )
            })
            .collect();
        let (plane, stats, passed) = trial(&image, &marks, 0, 3).unwrap();
        assert!(passed, "{stats}");
        assert!((plane.r0 - 85.).abs() < 1.);
        assert!((plane.q - 55. / 85.).abs() < 0.01);
        assert!(stats["held_out"][0]["edge_px"][0].as_f64().unwrap() > 198.);
        // Move only a check mark into an untextured patch.
        marks[0] = V::new(130., 125.);
        let (again, after, passed) = trial(&image, &marks, 0, 3).unwrap();
        assert!(!passed);
        assert!(after["held_out"][0]["error_px"].is_null());
        assert_eq!(again.c, plane.c);
        assert_eq!(again.r0, plane.r0);
        assert_eq!(again.phi, plane.phi);
    }
}
