use super::*;
use vre_core::{Material, Mesh, Part};

fn triangle(id: &str, z: f32) -> Part {
    Part {
        relations: Vec::new(),
        role: None,
        provenance: None,
        id: id.into(),
        parent: None,
        name: id.into(),
        mesh: Some(Mesh {
            positions: vec![[-1., -1., z], [1., -1., z], [0., 1., z]],
            indices: vec![[0, 1, 2]],
        }),
        material: Material::default(),
    }
}

fn scene() -> Scene {
    Scene {
        id: "s".into(),
        name: "test".into(),
        brief: "Two layers".into(),
        parts: vec![triangle("front", 1.), triangle("back", -1.)],
    }
}

fn camera(mode: Mode) -> Camera {
    Camera {
        width: 65,
        height: 65,
        mode,
        ..Camera::default()
    }
}

#[test]
fn visibility_follows_nearest_surface_on_either_side() {
    for (yaw, id, z) in [(0., "front", 1.), (180., "back", -1.)] {
        let camera = Camera {
            yaw,
            ..camera(Mode::Ids)
        };
        let frame = render(&scene(), &camera).unwrap();
        let pick = frame.inspect(32, 32).unwrap();
        assert_eq!(pick["part_id"], id);
        assert!((pick["position_m"][2].as_f64().unwrap() - z).abs() < 1e-5);
        assert_eq!(pick["normal"], json!([0.0, 0.0, 1.0]));
        let report = frame.report();
        let parts = report["parts"].as_array().unwrap();
        let visible = parts.iter().find(|p| p["id"] == id).unwrap();
        let pixel = 4 * (32 * 65 + 32);
        assert_eq!(visible["id_rgb"], json!(frame.rgba[pixel..pixel + 3]));
        assert_eq!(report["covered_pixels"], visible["visible_pixels"]);
        assert!(
            parts
                .iter()
                .any(|p| p["visible_pixels"] == 0 && p["bounds_px"].is_null())
        );
        assert_eq!(frame.inspect(0, 0).unwrap()["hit"], false);
        assert!(frame.inspect(0, 65).is_err());
    }
}

#[test]
fn locked_camera_recovers_metric_points_at_adjacent_pixels() {
    let camera = Camera {
        target: Some([0., 0., 0.]),
        span: Some(6.5),
        zoom: 2.,
        ..camera(Mode::Normals)
    };
    let frame = render(&scene(), &camera).unwrap();
    let point = frame.inspect(34, 31).unwrap()["position_m"].clone();
    assert!((point[0].as_f64().unwrap() - 0.1).abs() < 1e-6);
    assert!((point[1].as_f64().unwrap() - 0.05).abs() < 1e-6);
}

#[test]
fn all_passes_share_coverage_and_png_roundtrips() {
    let mut previous = None;
    let mut images = std::collections::HashSet::new();
    for mode in [
        Mode::Clay,
        Mode::Shaded,
        Mode::Beauty,
        Mode::Silhouette,
        Mode::Wireframe,
        Mode::Depth,
        Mode::Normals,
        Mode::Ids,
    ] {
        let camera = camera(mode);
        let frame = render(&scene(), &camera).unwrap();
        let report = frame.report();
        let pixels = report["covered_pixels"].as_u64().unwrap();
        assert!((1500..2000).contains(&pixels));
        assert_eq!(*previous.get_or_insert(pixels), pixels);
        assert!(images.insert(frame.rgba.clone()));
        let data = frame.png().unwrap();
        let mut reader = png::Decoder::new(data.as_slice()).read_info().unwrap();
        let mut decoded = vec![0; reader.output_buffer_size()];
        reader.next_frame(&mut decoded).unwrap();
        assert_eq!(decoded, frame.rgba);
        assert_eq!(render(&scene(), &camera).unwrap().rgba, frame.rgba);
    }
}

#[test]
fn reject_invalid_cameras_and_meshes() {
    for camera in [
        Camera {
            width: 0,
            ..Camera::default()
        },
        Camera {
            height: 2049,
            ..Camera::default()
        },
        Camera {
            pitch: 100.,
            ..Camera::default()
        },
        Camera {
            zoom: f32::NAN,
            ..Camera::default()
        },
        Camera {
            target: Some([0., f32::INFINITY, 0.]),
            ..Camera::default()
        },
        Camera {
            span: Some(-1.),
            ..Camera::default()
        },
    ] {
        assert!(render(&scene(), &camera).is_err());
    }
    let mut scene = scene();
    scene.parts[0].mesh.as_mut().unwrap().indices[0][1] = 100;
    assert!(render(&scene, &camera(Mode::Clay)).is_err());
    scene.parts.clear();
    assert!(render(&scene, &camera(Mode::Clay)).is_err());
}

#[test]
fn studio_settings_change_light_without_moving_the_picked_surface() {
    let mut scene = scene();
    let camera = camera(Mode::Beauty);
    let reference = render(&scene, &camera).unwrap();
    for other in [
        Camera {
            exposure_ev: -2.,
            ..camera.clone()
        },
        Camera {
            key_light: [0., 0., 1.],
            ..camera.clone()
        },
        Camera {
            mode: Mode::Ids,
            ..camera.clone()
        },
    ] {
        let frame = render(&scene, &other).unwrap();
        assert_ne!(frame.rgba, reference.rgba);
        assert!(reference.silhouette().eq(frame.silhouette()));
        assert_eq!(
            reference.inspect(32, 32).unwrap(),
            frame.inspect(32, 32).unwrap()
        );
    }
    scene.parts[0].material.grain = 0.72;
    let brushed = render(&scene, &camera).unwrap();
    assert_ne!(reference.rgba, brushed.rgba);
    scene.parts[0].material.emission = 0.7;
    let lit = render(&scene, &camera).unwrap();
    assert_ne!(brushed.rgba, lit.rgba);
    assert_eq!(lit.rgba, render(&scene, &lit.fixed_camera()).unwrap().rgba);
    for other in [
        Camera {
            exposure_ev: 4.01,
            ..camera.clone()
        },
        Camera {
            key_light: [0.; 3],
            ..camera.clone()
        },
        Camera {
            key_light: [0., f32::NAN, 0.],
            ..camera
        },
    ] {
        assert!(render(&scene, &other).is_err());
    }
}

#[test]
fn long_thin_triangles_charge_scanlines_instead_of_empty_rectangles() {
    let mut scene = scene();
    scene.parts.truncate(1);
    let mesh = scene.parts[0].mesh.as_mut().unwrap();
    mesh.positions = vec![[-1., -1., 0.], [1., 1., 0.], [0.98, 1., 0.]];
    mesh.indices = vec![[0, 1, 2]; 800];
    let cam = Camera {
        width: 512,
        height: 512,
        mode: Mode::Ids,
        ..Default::default()
    };
    let frame = render(&scene, &cam).unwrap();
    assert!(frame.silhouette().filter(|v| *v).count() > 750);
    let mesh = scene.parts[0].mesh.as_mut().unwrap();
    mesh.indices = vec![[2, 1, 0]];
    let reversed = render(&scene, &cam).unwrap();
    assert!(reversed.silhouette().eq(frame.silhouette()));
}

#[test]
fn beauty_cutout_uses_straight_color_and_subpixel_coverage_even_for_glass() {
    let mut scene = scene();
    scene.parts.truncate(1);
    // A non-grid-aligned edge exercises all four coverage counts.
    scene.parts[0].mesh.as_mut().unwrap().positions[2][0] = 0.13;
    scene.parts[0].material.transmission = 1.;
    let settings = Camera {
        transparent: true,
        ground_shadow: true,
        key_light: [0., 0., 1.],
        ..camera(Mode::Beauty)
    };
    let frame = render(&scene, &settings).unwrap();
    let center = 4 * (32 * 65 + 32);
    let rgb = &frame.rgba[center..center + 3];
    assert_ne!(rgb, [0; 3]);
    assert_eq!(frame.rgba[center + 3], 255);
    let mut counts = [0; 256];
    for pixel in frame.rgba.as_chunks::<4>().0 {
        counts[pixel[3] as usize] += 1;
        if pixel[3] == 0 {
            assert_eq!(pixel, &[0; 4]);
        } else {
            // A flat, uniformly lit face must retain its color even when
            // only one sample out of four hits it.
            assert_eq!(&pixel[..3], rgb);
        }
    }
    for alpha in [0, 64, 128, 191, 255] {
        assert!(counts[alpha] > 0, "missing alpha {alpha}");
    }
    let png = frame.png().unwrap();
    let mut reader = png::Decoder::new(png.as_slice()).read_info().unwrap();
    let mut decoded = vec![0; reader.output_buffer_size()];
    reader.next_frame(&mut decoded).unwrap();
    assert_eq!(decoded, frame.rgba);
    let tilted = Camera {
        pitch: 20.,
        ..settings
    };
    let with_ground = render(&scene, &tilted).unwrap();
    let without_ground = render(
        &scene,
        &Camera {
            ground_shadow: false,
            ..tilted
        },
    )
    .unwrap();
    assert_eq!(with_ground.rgba, without_ground.rgba);
}

#[test]
fn cutout_preserves_diagnostics_and_component_identity() {
    let scene = scene();
    let defaults: Camera = serde_json::from_str("{}").unwrap();
    assert!(!defaults.transparent);
    for mode in [
        Mode::Beauty,
        Mode::Shaded,
        Mode::Clay,
        Mode::Ids,
        Mode::Silhouette,
        Mode::Wireframe,
        Mode::Normals,
        Mode::Depth,
    ] {
        let opaque = render(&scene, &camera(mode)).unwrap();
        let cutout = render(
            &scene,
            &Camera {
                transparent: true,
                ..camera(mode)
            },
        )
        .unwrap();
        assert!(opaque.owners().eq(cutout.owners()));
        assert!(cutout.fixed_camera().transparent);
        assert_eq!(opaque.report()["parts"], cutout.report()["parts"]);
        assert_eq!(cutout.owners().next(), Some(None));
        assert_eq!(cutout.owners().nth(32 * 65 + 32), Some(Some(0)));
        assert!(opaque.rgba.as_chunks::<4>().0.iter().all(|p| p[3] == 255));
        match mode {
            Mode::Beauty => assert_eq!(&cutout.rgba[..4], [0; 4]),
            Mode::Shaded | Mode::Clay => {
                for ((bg, fg), owner) in opaque
                    .rgba
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .zip(cutout.rgba.as_chunks::<4>().0.iter())
                    .zip(cutout.owners())
                {
                    if owner.is_some() {
                        assert_eq!(fg, bg);
                    } else {
                        assert_eq!(fg, &[0; 4]);
                    }
                }
            }
            _ => assert_eq!(opaque.rgba, cutout.rgba),
        }
    }
}

#[test]
fn pinhole_picks_the_true_plane_and_resolves_crossing_triangles() {
    let c = Camera {
        target: Some([0.; 3]),
        span: Some(4.),
        fov_y_deg: Some(90.),
        ..camera(Mode::Ids)
    };
    let mut scene = scene();
    let mesh = scene.parts[0].mesh.as_mut().unwrap();
    // z = x / 2. Interpolating z linearly on screen gives the wrong
    // result at the center and hides the small positive depth of the back.
    mesh.positions[0][2] = -0.5;
    mesh.positions[1][2] = 0.5;
    mesh.positions[2][2] = 0.;
    scene.parts[1] = triangle("back", 0.03);
    let frame = render(&scene, &c).unwrap();
    assert_eq!(frame.inspect(32, 32).unwrap()["part_id"], "back");
    let v = frame.raster.view;
    assert!((v.scale_at(1.) - 2. * v.scale).abs() < 1e-5);
    assert_eq!(frame.report()["projection"], "perspective");
    assert!((frame.report()["eye_distance_m"].as_f64().unwrap() - 2.).abs() < 1e-5);
    for offset in [glam::Vec2::ZERO, glam::Vec2::new(0.35, -0.25)] {
        let p = frame.projected_surface([37, 32], offset).unwrap().unwrap();
        let x = (5. + offset.x) / 16.25;
        let expected = x / (1. + x / 4.);
        assert_eq!(p.id, "front");
        assert!((p.point.x - expected).abs() < 1e-6);
        assert!((p.depth - expected / 2.).abs() < 1e-6);
        assert!((p.point.z - p.depth).abs() < 1e-6);
        let pixel = v.project(p.point).truncate();
        assert!(pixel.distance(glam::Vec2::new(37.5, 32.5) + offset) < 1e-5);
    }
    let pick = frame.inspect(37, 32).unwrap();
    let z = pick["position_m"][2].as_f64().unwrap();
    assert!((pick["meters_per_pixel"].as_f64().unwrap() - (1. - z / 2.) / 16.25).abs() < 1e-6);
}

#[test]
fn pinhole_auto_fit_replays_identically_across_passes() {
    let mut owners = None;
    for mode in [
        Mode::Clay,
        Mode::Shaded,
        Mode::Beauty,
        Mode::Silhouette,
        Mode::Wireframe,
        Mode::Depth,
        Mode::Normals,
        Mode::Ids,
    ] {
        let c = Camera {
            fov_y_deg: Some(72.),
            yaw: 16.,
            pitch: 10.,
            width: 93,
            ..camera(mode)
        };
        let frame = render(&scene(), &c).unwrap();
        let current = frame.owners().collect::<Vec<_>>();
        assert_eq!(owners.get_or_insert_with(|| current.clone()), &current);
        assert!(current.iter().any(Option::is_some));
        for (i, p) in current.iter().enumerate() {
            if p.is_some() {
                assert!((1..92).contains(&(i % 93)) && (1..64).contains(&(i / 93)));
            }
        }
        let fixed: Camera = serde_json::from_value(frame.report()["camera"].clone()).unwrap();
        assert_eq!(fixed.fov_y_deg, Some(72.));
        assert_eq!(render(&scene(), &fixed).unwrap().rgba, frame.rgba);
    }
}

#[test]
fn pinhole_zoom_keeps_the_eye_fixed_and_rejects_an_invalid_frustum() {
    let mut c = camera(Mode::Ids);
    assert!(serde_json::to_value(&c).unwrap().get("fov_y_deg").is_none());
    for invalid in [0., 4.99, 110.1, f32::NAN] {
        c.fov_y_deg = Some(invalid);
        assert!(render(&scene(), &c).is_err());
    }
    c.fov_y_deg = Some(60.);
    let first = render(&scene(), &c).unwrap().report();
    c.zoom = 2.;
    let second = render(&scene(), &c).unwrap().report();
    assert_eq!(first["eye_distance_m"], second["eye_distance_m"]);
    assert!((second["effective_fov_y_deg"].as_f64().unwrap() - 32.204).abs() < 0.001);
    c.span = Some(1.);
    assert!(
        render(&scene(), &c)
            .err()
            .unwrap()
            .message
            .contains("camera plane")
    );
}
