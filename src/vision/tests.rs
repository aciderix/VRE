use super::*;

fn canvas(width: u32, height: u32, colour: impl Fn(u32, u32) -> [u8; 3]) -> Raster {
    let rgba = (0..width * height)
        .map(|i| {
            let [r, g, b] = colour(i % width, i / width);
            [r, g, b, 255]
        })
        .collect();
    Raster {
        width,
        height,
        rgba,
    }
}

/// A grey block with a light inner panel and a ring with an open centre,
/// over a white sheet with a soft shadow, as on a product sheet.
fn product(x: u32, y: u32) -> [u8; 3] {
    let inside_block = (60..180).contains(&x) && (40..160).contains(&y);
    let panel = (90..150).contains(&x) && (70..130).contains(&y);
    let (dx, dy) = (f64::from(x) - 250., f64::from(y) - 100.);
    let radius = (dx * dx + dy * dy).sqrt();
    if panel {
        return [222, 224, 226];
    }
    if inside_block {
        return [90, 96, 104];
    }
    if (20.0..45.0).contains(&radius) {
        return [60, 62, 70];
    }
    // A soft shadow: smooth darkening below the block, down to 150.
    let sx = (f64::from(x) - 120.) / 80.;
    let sy = (f64::from(y) - 172.) / 14.;
    let shade = (-(sx * sx + sy * sy)).exp();
    let grey = (253. - 103. * shade).round() as u8;
    [grey, grey, grey]
}

fn truth(x: u32, y: u32) -> bool {
    let block = (60..180).contains(&x) && (40..160).contains(&y);
    let (dx, dy) = (f64::from(x) - 250., f64::from(y) - 100.);
    let radius = (dx * dx + dy * dy).sqrt();
    block || (20.0..45.0).contains(&radius)
}

#[test]
fn soft_shadows_stay_out_while_inner_panels_stay_in_and_holes_open() {
    let raster = canvas(320, 200, product);
    // The synthetic shadow darkens by up to 6.3 levels per pixel, steeper
    // than the clean border suggests.
    let steep = Settings {
        step: Some(10),
        ..Settings::default()
    };
    let seg = segment(&raster, [0, 0, 320, 200], &steep).unwrap();
    let mut wrong = 0;
    for y in 0..200 {
        for x in 0..320 {
            if seg.inside[(y * 320 + x) as usize] != truth(x, y) {
                wrong += 1;
            }
        }
    }
    assert_eq!(wrong, 0, "misclassified pixels");
    assert!(seg.shaded_backdrop_px > 1000, "{}", seg.shaded_backdrop_px);
    // The ring's centre is a hole; the light panel is not.
    assert!(seg.hole[(100 * 320 + 250) as usize]);
    assert!(!seg.hole[(100 * 320 + 120) as usize]);
    let (outer, holes) = outlines(&seg, 1.0);
    assert_eq!(outer.len(), 2);
    assert_eq!(holes.len(), 1);
    // The block's outline reduces to its four corners.
    let block = outer
        .iter()
        .find(|p| p.iter().any(|q| q[0] < 100.))
        .unwrap();
    let mut corners = block.clone();
    corners.sort_by(|a, b| a.partial_cmp(b).unwrap());
    assert_eq!(
        corners,
        [[60., 40.], [60., 160.], [180., 40.], [180., 160.]]
    );
}

#[test]
fn a_dark_gradient_backdrop_and_a_window_are_handled() {
    // A render-like backdrop that darkens toward the corners.
    let raster = canvas(300, 300, |x, y| {
        if (100..200).contains(&x) && (80..240).contains(&y) {
            return [180, 150, 90];
        }
        let d = ((f64::from(x) - 150.).powi(2) + (f64::from(y) - 156.).powi(2)).sqrt() / 212.;
        let v = (60. * (1. - d)).max(0.) as u8;
        [v / 3, v / 2, v]
    });
    let window = [50, 40, 260, 280];
    let seg = segment(&raster, window, &Settings::default()).unwrap();
    assert_eq!(seg.inside.iter().filter(|&&i| i).count(), 100 * 160);
    let (data, _, _, _) = report(&raster, window, &Settings::default()).unwrap();
    assert_eq!(data["mask"]["bounds_px"], json!([100, 80, 200, 240]));
    assert_eq!(data["silhouette"]["outer"][0].as_array().unwrap().len(), 4);
    // Symmetric about x = 150 in source pixels.
    let vertical = &data["symmetry"]["vertical"];
    assert_eq!(vertical["at_px"], 150.0);
    assert_eq!(vertical["iou"], 1.0);
}

#[test]
fn mirror_axes_rank_symmetry_and_bad_settings_name_their_field() {
    // An L shape is not symmetric about a vertical axis.
    let raster = canvas(200, 200, |x, y| {
        let stem = (40..80).contains(&x) && (30..170).contains(&y);
        let foot = (40..160).contains(&x) && (130..170).contains(&y);
        if stem || foot {
            [20, 20, 20]
        } else {
            [250, 250, 250]
        }
    });
    let seg = segment(&raster, [0, 0, 200, 200], &Settings::default()).unwrap();
    let (_, iou) = mirror(&seg, true).unwrap();
    assert!(iou < 0.7, "{iou}");
    let bad = Settings {
        min_area_px: 0,
        ..Settings::default()
    };
    let error = segment(&raster, [0, 0, 200, 200], &bad).unwrap_err();
    assert_eq!(error.target.as_deref(), Some("min_area_px"));
}
