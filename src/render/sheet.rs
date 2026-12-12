//! Reproducible contact sheets. Supersample color in the renderer while
//! preserving the exact pixel identities of single-frame diagnostics.
use super::{Camera, Mode, png_rgba, render};
use glam::Vec3;
use vre_core::Scene;

fn sheet(items: &[(&Scene, Camera)], columns: usize) -> Result<(Vec<u8>, Vec<Camera>), String> {
    let tile = 384;
    let width = columns * tile;
    let height = items.len().div_ceil(columns) * tile;
    let mut buffer = vec![0u8; width * height * 4];
    let mut settings = Vec::new();
    for (index, (scene, camera)) in items.iter().enumerate() {
        let frame = render(
            scene,
            &Camera {
                width: 2 * tile as u32,
                height: 2 * tile as u32,
                ..camera.clone()
            },
        )?;
        settings.push(frame.fixed_camera());
        let left = index % columns * tile;
        let top = index / columns * tile;
        for row in 0..tile {
            for col in 0..tile {
                let from = (row * 4 * tile + col * 2) * 4;
                let to = ((row + top) * width + col + left) * 4;
                for c in 0..4 {
                    let sum: u32 = [0, 4, tile * 8, tile * 8 + 4]
                        .iter()
                        .map(|d| frame.rgba[from + c + d] as u32)
                        .sum();
                    buffer[to + c] = ((sum + 2) / 4) as u8;
                }
            }
        }
    }
    Ok((png_rgba(width as u32, height as u32, &buffer)?, settings))
}

/// Twelve orthographic captures. Either four modes at three angles or a
/// horizontal orbit at constant magnification with the object centered.
pub fn contact_sheet(scene: &Scene, orbit: bool) -> Result<(Vec<u8>, Vec<Camera>), String> {
    let mut views = Vec::new();
    if orbit {
        let vertices = || {
            scene
                .parts
                .iter()
                .filter_map(|p| p.mesh.as_ref())
                .flat_map(|m| m.positions.iter().copied().map(Vec3::from_array))
        };
        let (lo, hi) = vertices().fold(
            (Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY)),
            |(lo, hi), p| (lo.min(p), hi.max(p)),
        );
        let center = (hi + lo) * 0.5;
        let radius = vertices().map(|p| p.distance(center)).fold(0., f32::max);
        for i in 0..12 {
            views.push((
                scene,
                Camera {
                    yaw: i as f32 * 30.,
                    pitch: 12.,
                    target: Some(center.into()),
                    span: Some(2.16 * radius),
                    ..Default::default()
                },
            ))
        }
    } else {
        for (yaw, pitch) in [(0., 0.), (35., 12.), (90., 0.)] {
            for mode in [Mode::Shaded, Mode::Clay, Mode::Silhouette, Mode::Wireframe] {
                views.push((
                    scene,
                    Camera {
                        yaw,
                        pitch,
                        mode,
                        ..Default::default()
                    },
                ))
            }
        }
    }
    sheet(&views, 4)
}

/// Render one row of one to eight scenes from the supplied cameras.
pub fn gallery(scenes: &[(&Scene, Camera)]) -> Result<Vec<u8>, String> {
    if !(1..=8).contains(&scenes.len()) {
        return Err("select 1..8 scenes".into());
    }
    Ok(sheet(scenes, scenes.len())?.0)
}
