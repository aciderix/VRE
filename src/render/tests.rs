use super::*;
use vre_core::{Material, Mesh, Part};

fn triangle(id: &str, z: f32) -> Part {
    Part {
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
