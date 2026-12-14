use super::*;

#[test]
fn rectification_inverts_the_projection_of_a_tilted_circle() {
    let plane = Plane {
        c: V::new(300., 200.),
        r0: 120.,
        q: 30f64.to_radians().cos(),
        phi: 20f64.to_radians(),
    };
    for i in 0..12 {
        let t = TAU * f64::from(i) / 12.;
        let x = V::new(t.cos(), t.sin()) * plane.r0;
        let back = plane.rectified(plane.image(x));
        assert!(back.distance(x) < 1e-9, "{back:?} {x:?}");
        // The projected circle has the ellipse's semi-axes.
        let r = plane.image(x) - plane.c;
        assert!(r.length() <= plane.r0 + 1e-9 && r.length() >= plane.r0 * plane.q - 1e-9);
    }
    assert!((plane.tilt().to_degrees() - 30.).abs() < 1e-9);
    assert!(plane.minor().x > 0.);
}

#[test]
fn a_repeated_pattern_gives_its_order_and_phase() {
    let tables = Tables::new();
    // Twelve bright spikes, the first at 10°, over three radii and channels.
    let row: Vec<f64> = (0..TURN)
        .map(|j| (12. * (TAU * j as f64 / TURN as f64 - 10f64.to_radians())).cos())
        .collect();
    let rows = vec![[row.clone(), row.clone(), row.clone()]; 3];
    let band = spectrum(&rows, &tables, 0.4, 0.46).unwrap();
    assert_eq!(band.order, 12);
    assert!(band.ratio > 1000.);
    assert!(
        (band.phase.to_degrees() - 10.).abs() < 0.5,
        "{}",
        band.phase.to_degrees()
    );
}

#[test]
fn narrow_spots_count_by_their_fundamental_not_a_harmonic() {
    // Eight narrow pulses: power at 8, 16 and 24 is nearly equal.
    let mut power = vec![1.; ORDERS + 1];
    power[8] = 95.;
    power[16] = 100.;
    power[24] = 90.;
    assert_eq!(fundamental(&power, 16), 8);
    // A lone strong order stays itself.
    let mut single = vec![1.; ORDERS + 1];
    single[16] = 100.;
    assert_eq!(fundamental(&single, 16), 16);
}

#[test]
fn a_silhouette_with_a_hole_fills_by_parity() {
    let outer = vec![[0., 0.], [10., 0.], [10., 10.], [0., 10.]];
    let hole = vec![[3., 3.], [7., 3.], [7., 7.], [3., 7.]];
    let mask = fill([&outer, &hole].into_iter(), V::ZERO, 10, 10);
    assert!(mask[0] && mask[9 * 10 + 9]);
    assert!(!mask[5 * 10 + 5]);
    assert_eq!(mask.iter().filter(|&&m| m).count(), 100 - 16);
}
