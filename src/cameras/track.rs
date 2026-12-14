//! Test one explicit correspondence under fixed parallel cameras.
use super::{Solution, dot, solve3};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use vre_core::{Error, Result};

/// Project the least-squares point into each fitted view. An unmarked
/// projection predicts image position only. Visibility remains unknown.
pub(crate) fn check(
    solution: &Solution,
    points: &BTreeMap<String, [f64; 2]>,
    report: &mut Value,
) -> Result<()> {
    let (p, separation) = triangulate(solution, points)?;
    let mut squares = 0.;
    let mut worst = (-1., "");
    for (i, camera) in solution.cameras.iter().enumerate() {
        let q = camera.project(p);
        let observed = points.get(&camera.id);
        let error = observed.map(|o| (q[0] - o[0]).hypot(q[1] - o[1]));
        if let Some(e) = error {
            squares += e * e;
            if e > worst.0 {
                worst = (e, &camera.id);
            }
        }
        report["views"][i]["track"] =
            json!({"observed_px":observed,"predicted_px":q,"error_px":error});
    }
    let outside = p
        .iter()
        .zip(solution.sides)
        .any(|(x, side)| side.is_some_and(|s| x.abs() > s / 2. + 1e-8));
    report["track"] = json!({"point_relative":p,"observations":points.len(),"max_separation_deg":separation,
        "rms_px":(squares/points.len() as f64).sqrt(),"worst_view":worst.1,"max_error_px":worst.0,
        "outside_box":outside,"note":"Inferred relative to the box centre. A low residual does not prove identity or visibility. Check the predicted pixels in other fit views."});
    Ok(())
}

/// Least squares with fixed donor cameras. Coordinates are relative to the box centre.
pub(crate) fn triangulate(
    solution: &Solution,
    points: &BTreeMap<String, [f64; 2]>,
) -> Result<([f64; 3], f64)> {
    from_cameras(&solution.cameras, points)
}

/// Solve a correspondence in an explicitly registered parallel frame.
pub(crate) fn from_cameras(
    cameras: &[super::Fitted],
    points: &BTreeMap<String, [f64; 2]>,
) -> Result<([f64; 3], f64)> {
    let mut a = [[0.; 3]; 3];
    let mut b = [0.; 3];
    let mut directions = Vec::new();
    let mut separation = 0_f64;
    for camera in cameras {
        let Some(&[x, y]) = points.get(&camera.id) else {
            continue;
        };
        let eye = camera.eye();
        for &other in &directions {
            separation = separation.max(dot(eye, other).abs().min(1.).acos().to_degrees());
        }
        directions.push(eye);
        let (right, up) = camera.axes();
        for (axis, d) in [
            (right, x - camera.centre_px[0]),
            (up, camera.centre_px[1] - y),
        ] {
            let row = axis.map(|v| v * camera.scale);
            for i in 0..3 {
                b[i] += row[i] * d;
                for j in 0..3 {
                    a[i][j] += row[i] * row[j];
                }
            }
        }
    }
    if directions.len() != points.len() || points.len() < 2 {
        return Err(
            Error::precondition("mark a point in at least two selected fit views")
                .with_target("track_px"),
        );
    }
    if separation < 5. {
        return Err(Error::precondition(
            "parallel or nearly parallel viewing lines leave depth ambiguous",
        )
        .with_target("track_px")
        .with_hint(
            "add a fit view separated by at least 5 degrees from both the ray and its opposite",
        ));
    }
    let p = solve3(a, b).ok_or_else(|| {
        Error::precondition("cannot triangulate this point").with_target("track_px")
    })?;
    Ok((p, separation))
}
