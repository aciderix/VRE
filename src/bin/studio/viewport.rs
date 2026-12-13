//! Keep one raster job in flight and coalesce drags into the next camera request.
use eframe::egui::{self, ColorImage, Sense, TextureHandle, Ui, vec2};
use std::sync::{Arc, mpsc};
use vre::render::{Camera, Frame, Mode, render};
use vre_core::{Result, Scene};

pub(super) struct Viewport {
    camera: Camera,
    frame: Option<(Frame, TextureHandle)>,
    pending: Option<mpsc::Receiver<Result<Frame>>>,
    dirty: bool,
    dragging: bool,
}

impl Default for Viewport {
    fn default() -> Self {
        Self {
            camera: Camera::default(),
            frame: None,
            pending: None,
            dirty: true,
            dragging: false,
        }
    }
}

impl Viewport {
    pub fn invalidate(&mut self) {
        self.dirty = true;
    }

    fn rasterize(&mut self, ctx: &egui::Context, scene: &Arc<Scene>) -> Result<()> {
        if let Some(rx) = &self.pending {
            let frame = match rx.try_recv() {
                Ok(result) => result,
                Err(mpsc::TryRecvError::Disconnected) => Err("Viewport worker stopped".into()),
                Err(mpsc::TryRecvError::Empty) => return Ok(()),
            };
            self.pending = None;
            let frame = frame.inspect_err(|_| self.frame = None)?;
            let image = ColorImage::from_rgba_unmultiplied(
                [frame.width as usize, frame.height as usize],
                &frame.rgba,
            );
            self.frame = Some((
                frame,
                ctx.load_texture("viewport", image, Default::default()),
            ));
        }
        if self.dirty {
            let (tx, rx) = mpsc::channel();
            let (scene, ctx, mut camera) = (Arc::clone(scene), ctx.clone(), self.camera.clone());
            if self.dragging {
                if camera.mode == Mode::Beauty {
                    camera.mode = Mode::Shaded;
                }
                camera.width /= 2;
                camera.height /= 2;
            }
            self.pending = Some(rx);
            self.dirty = false;
            std::thread::spawn(move || {
                let _ = tx.send(render(&scene, &camera));
                ctx.request_repaint();
            });
        }
        Ok(())
    }

    fn controls(&mut self, ui: &mut Ui) {
        ui.horizontal_wrapped(|ui| {
            for (name, yaw, pitch) in [
                ("Front", 0.0, 0.0),
                ("Side", 90.0, 0.0),
                ("Top", 0.0, 90.0),
                ("¾ view", 35.0, 20.0),
            ] {
                let active = self.camera.yaw == yaw && self.camera.pitch == pitch;
                if ui.selectable_label(active, name).clicked() {
                    self.camera.yaw = yaw;
                    self.camera.pitch = pitch;
                    self.invalidate();
                }
            }
            ui.separator();
            egui::ComboBox::from_id_salt("pass")
                .selected_text(format!("{:?}", self.camera.mode))
                .show_ui(ui, |ui| {
                    for mode in [
                        Mode::Shaded,
                        Mode::Beauty,
                        Mode::Clay,
                        Mode::Wireframe,
                        Mode::Silhouette,
                        Mode::Depth,
                        Mode::Normals,
                        Mode::Ids,
                    ] {
                        self.dirty |= ui
                            .selectable_value(&mut self.camera.mode, mode, format!("{mode:?}"))
                            .changed();
                    }
                });
            let mut perspective = self.camera.fov_y_deg.is_some();
            if ui.checkbox(&mut perspective, "Perspective").changed() {
                self.camera.fov_y_deg = perspective.then_some(35.);
                self.invalidate();
            }
            if let Some(fov) = &mut self.camera.fov_y_deg {
                self.dirty |= ui
                    .add(
                        egui::Slider::new(fov, 5.0..=110.0)
                            .text("Vertical FOV")
                            .suffix("°"),
                    )
                    .changed();
            }
            if self.camera.mode == Mode::Beauty {
                self.dirty |= ui
                    .add(egui::Slider::new(&mut self.camera.exposure_ev, -4.0..=4.0).text("EV"))
                    .changed();
                self.dirty |= ui
                    .checkbox(&mut self.camera.ground_shadow, "Ground shadow")
                    .changed();
            }
            if ui.button("Reset").clicked() {
                self.camera = Camera::default();
                self.invalidate();
            }
        });
    }

    pub fn show(
        &mut self,
        ui: &mut Ui,
        scene: &Arc<Scene>,
        selection: &mut Option<String>,
    ) -> Result<()> {
        self.controls(ui);
        ui.separator();
        let size = ui.available_size().max(vec2(1.0, 1.0));
        let (rect, response) = ui.allocate_exact_size(size, Sense::click_and_drag());
        // Bound pixel count under high DPI, preserve the window's aspect ratio.
        let pixels = size * ui.ctx().pixels_per_point().min(1200.0 / size.max_elem());
        let (width, height) = (pixels.x.max(2.0) as u32, pixels.y.max(2.0) as u32);
        if (self.camera.width, self.camera.height) != (width, height) {
            (self.camera.width, self.camera.height) = (width, height);
            self.invalidate();
        }
        if self.dragging != response.dragged() {
            self.dragging = response.dragged();
            self.invalidate();
        }
        if self.dragging {
            let d = response.drag_delta();
            self.camera.yaw = (self.camera.yaw + d.x * 0.4).rem_euclid(360.0);
            self.camera.pitch = (self.camera.pitch - d.y * 0.4).clamp(-90.0, 90.0);
            self.dirty |= d != egui::Vec2::ZERO;
        }
        if response.hovered() {
            let scroll = ui.input(|state| state.smooth_scroll_delta.y);
            self.camera.zoom = (self.camera.zoom * (scroll * 0.002).exp()).clamp(0.1, 10.0);
            self.dirty |= scroll != 0.0;
        }
        self.rasterize(ui.ctx(), scene)?;
        if let Some((frame, texture)) = &self.frame {
            let uv = egui::Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1.0, 1.0));
            ui.painter()
                .image(texture.id(), rect, uv, egui::Color32::WHITE);
            if self.pending.is_none()
                && response.clicked()
                && let Some(p) = response.interact_pointer_pos()
            {
                let xy = (p - rect.min) / rect.size();
                let x = ((xy.x * frame.width as f32) as u32).min(frame.width - 1);
                let y = ((xy.y * frame.height as f32) as u32).min(frame.height - 1);
                *selection = frame.inspect(x, y)?["part_id"]
                    .as_str()
                    .map(ToOwned::to_owned);
            }
        }
        if self.pending.is_some() {
            let at = egui::Rect::from_min_size(rect.min + vec2(8., 8.), vec2(24., 24.));
            ui.put(at, egui::Spinner::new());
        }
        Ok(())
    }
}
