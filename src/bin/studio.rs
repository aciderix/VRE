//! Native review and editing over exactly the same project and cameras as the CLI.
use vre_core::{Part, Project, Result, Scene, write_atomic};
#[path = "studio/recovery.rs"]
mod recovery;
use recovery::Recovery;
#[path = "studio/viewport.rs"]
mod viewport;

use eframe::egui::{self, Button, Color32, Context, RichText, Ui, ViewportCommand, vec2};
use std::path::Path;
use std::sync::Arc;
use viewport::Viewport;

fn main() -> Result<()> {
    let (input, recovery) = recovery::paths(std::env::args_os().skip(1))?;
    let project = match input {
        Some(file) => Project::load(Path::new(&file))?,
        None => vre::relic()?,
    };
    let mut studio = Studio::new(project)?;
    if let Some(path) = recovery {
        studio.recovery = Some(Recovery::start(path, &studio.current.project)?);
    }
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1280., 840.])
            .with_min_inner_size([940., 540.]),
        ..Default::default()
    };
    eframe::run_native(
        "VRE Studio",
        options,
        Box::new(|cc| {
            cc.egui_ctx.style_mut(|style| {
                style.visuals = egui::Visuals::dark();
                style.visuals.panel_fill = Color32::from_rgb(28, 32, 39);
                style.visuals.selection.bg_fill = Color32::from_rgb(28, 94, 91);
                style.visuals.widgets.inactive.bg_fill = Color32::from_rgb(48, 54, 64);
                style.visuals.widgets.noninteractive.fg_stroke.color = Color32::from_gray(215);
                style.spacing.item_spacing = vec2(8., 8.);
                style.spacing.button_padding = vec2(10., 6.);
            });
            Ok(Box::new(studio))
        }),
    )
    .map_err(|error| vre_core::Error::internal(error.to_string()))
}

const ACCENT: Color32 = Color32::from_rgb(123, 216, 195);

fn caption(ui: &mut Ui, title: &str) {
    ui.label(
        RichText::new(title)
            .color(ACCENT)
            .size(11.0)
            .strong()
            .extra_letter_spacing(1.0),
    );
}

struct Revision {
    project: Project,
    scene: Arc<Scene>,
}

impl Revision {
    fn new(project: Project) -> Result<Self> {
        let scene = Arc::new(project.scene()?);
        Ok(Self { project, scene })
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Dialog {
    Save,
    Export,
    Quit,
}

struct Studio {
    current: Revision,
    recovery: Option<Recovery>,
    preview: Option<Revision>,
    show_before: bool,
    unsaved: bool,
    selection: Option<String>,
    key: String,
    value: String,
    viewport: Viewport,
    dialog: Option<Dialog>,
    path: String,
    status: String,
}

impl Studio {
    fn new(mut project: Project) -> Result<Self> {
        project.set_actor("studio");
        let doc = project.document();
        let key = doc.parameters.keys().next().cloned().unwrap_or_default();
        let value = doc
            .parameters
            .get(&key)
            .map(|p| p.value.to_string())
            .unwrap_or_default();
        Ok(Self {
            current: Revision::new(project)?,
            recovery: None,
            preview: None,
            show_before: false,
            unsaved: false,
            selection: None,
            key,
            value,
            viewport: Viewport::default(),
            dialog: None,
            path: String::new(),
            status: String::new(),
        })
    }

    fn visible(&self) -> &Arc<Scene> {
        if let Some(after) = &self.preview
            && !self.show_before
        {
            return &after.scene;
        }
        &self.current.scene
    }

    fn stage(&mut self) -> Result<()> {
        let value = self
            .value
            .trim()
            .parse::<f32>()
            .map_err(|_| "Enter a number")?;
        let mut candidate = self.current.project.clone();
        candidate.set(&self.key, value)?;
        self.preview = Some(Revision::new(candidate)?);
        self.show_before = false;
        self.viewport.invalidate();
        Ok(())
    }

    fn accept(&mut self, candidate: Revision) {
        if let Some(recovery) = &mut self.recovery {
            recovery.checkpoint(&candidate.project);
        }
        self.current = candidate;
        self.unsaved = true;
    }

    fn finish_preview(&mut self, commit: bool) {
        if let Some(candidate) = self.preview.take()
            && commit
        {
            self.accept(candidate);
        }
        self.show_before = false;
        let params = &self.current.project.document().parameters;
        if !params.contains_key(&self.key) {
            self.key = params.keys().next().cloned().unwrap_or_default();
        }
        self.value = params
            .get(&self.key)
            .map(|p| p.value.to_string())
            .unwrap_or_default();
        self.viewport.invalidate();
    }

    fn history(&mut self, change: fn(&mut Project) -> Result<()>) -> Result<()> {
        let mut candidate = self.current.project.clone();
        change(&mut candidate)?;
        self.accept(Revision::new(candidate)?);
        self.finish_preview(false);
        Ok(())
    }

    fn toolbar(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.label(RichText::new("VRE").strong().size(21.).color(ACCENT));
            ui.label(RichText::new("STUDIO").extra_letter_spacing(2.));
            ui.separator();
            ui.add_enabled_ui(self.preview.is_none(), |ui| {
                for (caption, enabled, change) in [
                    (
                        "Undo",
                        self.current.project.can_undo(),
                        Project::undo as fn(&mut Project) -> _,
                    ),
                    ("Redo", self.current.project.can_redo(), Project::redo),
                ] {
                    if ui.add_enabled(enabled, Button::new(caption)).clicked() {
                        self.status = self
                            .history(change)
                            .err()
                            .map(|e| e.to_string())
                            .unwrap_or_default();
                    }
                }
                ui.separator();
                for (button, kind, suffix) in [
                    ("Save as…", Dialog::Save, "vre.json"),
                    ("Export GLB…", Dialog::Export, "glb"),
                ] {
                    if ui.button(button).clicked() {
                        self.path = format!("{}.{suffix}", self.current.scene.id);
                        self.dialog = Some(kind);
                    }
                }
            });
            ui.separator();
            if self.preview.is_some() {
                ui.colored_label(
                    ACCENT,
                    if self.show_before {
                        "Before"
                    } else {
                        "Preview"
                    },
                );
            }
            ui.monospace(format!("Revision {}", self.current.project.revision()));
            if self.unsaved {
                ui.weak("Unsaved");
            }
        });
    }

    fn inspect(&mut self, ui: &mut Ui) {
        caption(ui, "INSPECTOR");
        if let Some(id) = &self.selection
            && let Some(part) = self.visible().parts.iter().find(|p| &p.id == id)
        {
            ui.heading(&part.name);
            ui.monospace(id);
            if let Some(mesh) = &part.mesh {
                ui.label(format!("{} triangles", mesh.indices.len()));
                let color = part.material.color.map(|x| (255. * x).round() as u8);
                let [r, g, b] = color;
                ui.horizontal(|ui| {
                    let (rect, _) = ui.allocate_exact_size(vec2(32., 20.), egui::Sense::hover());
                    ui.painter()
                        .rect_filled(rect, 4., Color32::from_rgb(r, g, b));
                    ui.monospace(format!("#{r:02X}{g:02X}{b:02X}"));
                });
                ui.label(format!(
                    "Metallic {:.2}\nRoughness {:.2}\nTransmission {:.2}\nEmission {:.2}\nGrain {:.2}\n{} · {}",
                    part.material.metallic, part.material.roughness, part.material.transmission,
                    part.material.emission, part.material.grain,
                    if part.material.smooth { "Smooth" } else { "Flat" },
                    if part.material.double_sided { "Two-sided" } else { "One-sided" }
                ));
            } else {
                ui.weak("Assembly");
            }
        } else {
            ui.weak("Pick a surface or select a part in the hierarchy.");
        }
    }

    fn parameters(&mut self, ui: &mut Ui) {
        caption(ui, "PARAMETERS");
        let params = &self.current.project.document().parameters;
        if params.is_empty() {
            ui.weak("No project parameters.");
            return;
        }
        if self.preview.is_some() {
            ui.strong(&self.key);
            ui.monospace(format!("{} → {}", params[&self.key].value, self.value));
            ui.horizontal(|ui| {
                self.viewport_toggle(ui, true, "Before");
                self.viewport_toggle(ui, false, "Preview");
            });
            ui.horizontal(|ui| {
                if ui.button("Apply").clicked() {
                    self.finish_preview(true);
                }
                if ui.button("Discard").clicked() {
                    self.finish_preview(false);
                }
            });
        } else {
            egui::ComboBox::from_id_salt("parameter")
                .width(ui.available_width())
                .selected_text(&self.key)
                .show_ui(ui, |ui| {
                    for (key, parameter) in params {
                        if ui.selectable_label(key == &self.key, key).clicked() {
                            self.key.clone_from(key);
                            self.value = parameter.value.to_string();
                        }
                    }
                });
            if let Some(parameter) = params.get(&self.key) {
                if parameter.min.is_some() || parameter.max.is_some() || parameter.unit.is_some() {
                    ui.weak(format!("Range {}", parameter.range_text()));
                }
                if let Some(text) = &parameter.description {
                    ui.weak(text);
                }
            }
            ui.text_edit_singleline(&mut self.value);
            ui.horizontal(|ui| {
                if ui.button("Preview edit").clicked() {
                    self.status = self
                        .stage()
                        .err()
                        .map(|e| e.to_string())
                        .unwrap_or_default();
                }
            });
        }
    }

    fn viewport_toggle(&mut self, ui: &mut Ui, before: bool, caption: &str) {
        if ui
            .selectable_value(&mut self.show_before, before, caption)
            .changed()
        {
            self.viewport.invalidate();
        }
    }

    fn dialog(&mut self, ctx: &Context, kind: Dialog) {
        let modal = egui::Modal::new("file".into()).show(ctx, |ui| {
            ui.set_width(440.);
            if kind == Dialog::Quit {
                ui.heading("Discard unsaved work?");
                ui.label("The current project and any preview will close.");
                if let Some(recovery) = &self.recovery {
                    ui.label(format!(
                        "Recovery file retained at {}",
                        recovery.path().display()
                    ));
                }
                if ui.button("Discard and quit").clicked() {
                    self.unsaved = false;
                    self.preview = None;
                    self.dialog = None;
                    ctx.send_viewport_cmd(ViewportCommand::Close);
                }
            } else {
                let export = kind == Dialog::Export;
                ui.heading(if export {
                    "Export GLB"
                } else {
                    "Save editable project"
                });
                ui.add(egui::TextEdit::singleline(&mut self.path).desired_width(f32::INFINITY));
                let path = Path::new(&self.path);
                let ext = if export { "glb" } else { "json" };
                if path.extension().is_none_or(|s| s != ext) {
                    ui.weak(format!("Choose a .{ext} destination."));
                } else if self.recovery.as_ref().is_some_and(|r| {
                    r.path() == path
                        || (path.exists()
                            && path.canonicalize().ok() == r.path().canonicalize().ok())
                }) {
                    ui.weak("Choose a destination separate from the recovery file.");
                } else {
                    if path.exists() {
                        ui.colored_label(
                            Color32::LIGHT_RED,
                            "This will replace the existing file.",
                        );
                    }
                    if ui
                        .button(if path.exists() {
                            "Replace file"
                        } else {
                            "Write file"
                        })
                        .clicked()
                    {
                        let result = if export {
                            vre::delivery::glb(&self.current.scene)
                                .and_then(|bytes| write_atomic(path, &bytes))
                        } else {
                            vre_core::ProjectFile::save_as(path, &self.current.project).map(|_| ())
                        };
                        self.status = match result {
                            Ok(()) => {
                                if !export {
                                    self.unsaved = false;
                                }
                                format!("Saved {}", path.display())
                            }
                            Err(error) => error.to_string(),
                        };
                        self.dialog = None;
                    }
                }
            }
            if ui.button("Cancel").clicked() {
                self.dialog = None;
            }
        });
        if modal.should_close() {
            self.dialog = None;
        }
    }
}

fn tree(
    ui: &mut Ui,
    parts: &[Part],
    parent: Option<&str>,
    selection: &mut Option<String>,
    depth: usize,
) {
    for part in parts.iter().filter(|p| p.parent.as_deref() == parent) {
        ui.horizontal(|ui| {
            ui.add_space(depth.min(6) as f32 * 10.);
            let active = selection.as_ref() == Some(&part.id);
            let name = if part.mesh.is_some() {
                RichText::new(&part.name)
            } else {
                RichText::new(&part.name).strong()
            };
            if ui
                .selectable_label(active, name)
                .on_hover_text(&part.id)
                .clicked()
            {
                *selection = Some(part.id.clone());
            }
        });
        tree(ui, parts, Some(&part.id), selection, depth + 1);
    }
}

impl eframe::App for Studio {
    fn update(&mut self, ctx: &Context, _: &mut eframe::Frame) {
        if ctx.input(|i| i.viewport().close_requested()) && (self.unsaved || self.preview.is_some())
        {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            self.dialog = Some(Dialog::Quit);
        }
        let panel = egui::Frame::side_top_panel(&ctx.style()).inner_margin(14);
        egui::TopBottomPanel::top("tools")
            .frame(panel)
            .show(ctx, |ui| self.toolbar(ui));
        egui::TopBottomPanel::bottom("status")
            .frame(panel)
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    if let Some(recovery) = &self.recovery {
                        if let Some(reason) = &recovery.failure {
                            ui.colored_label(Color32::LIGHT_RED, "Recovery stopped. Use Save as…")
                                .on_hover_text(reason);
                        } else {
                            ui.colored_label(ACCENT, "Recovery on")
                                .on_hover_text(format!(
                                    "Reopen {} as a project",
                                    recovery.path().display()
                                ));
                        }
                    }
                    ui.weak("Drag to orbit   /   Scroll to zoom   /   Click to inspect");
                    if !self.status.is_empty() {
                        ui.separator();
                        ui.add(egui::Label::new(&self.status).truncate())
                            .on_hover_text(&self.status);
                    }
                });
            });
        let scene = self.visible().clone();
        egui::SidePanel::left("scene")
            .resizable(false)
            .exact_width(232.)
            .frame(panel)
            .show(ctx, |ui| {
                caption(ui, "SCENE");
                ui.heading(&scene.name);
                ui.weak(format!("{} components", scene.parts.len()));
                ui.separator();
                egui::ScrollArea::vertical().show(ui, |ui| {
                    tree(ui, &scene.parts, None, &mut self.selection, 0);
                });
            });
        egui::SidePanel::right("edit")
            .resizable(false)
            .exact_width(228.)
            .frame(panel)
            .show(ctx, |ui| {
                egui::ScrollArea::vertical().show(ui, |ui| {
                    self.parameters(ui);
                    ui.separator();
                    self.inspect(ui);
                    ui.separator();
                    ui.collapsing("History", |ui| {
                        for (number, label, active) in self.current.project.history() {
                            let text = format!("#{number}  {label}");
                            if active {
                                ui.colored_label(ACCENT, text);
                            } else {
                                ui.weak(text);
                            }
                        }
                    });
                    caption(ui, "DESIGN BRIEF");
                    ui.weak(&scene.brief);
                });
            });
        let scene = self.visible().clone();
        egui::CentralPanel::default().show(ctx, |ui| {
            if let Err(e) = self.viewport.show(ui, &scene, &mut self.selection) {
                self.status = e.to_string();
            }
        });
        if let Some(dialog) = self.dialog {
            self.dialog(ctx, dialog);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preview_remains_separate_until_committed() {
        let mut studio = Studio::new(vre::relic().unwrap()).unwrap();
        let original = studio.visible().clone();
        studio.key = "jewel".into();
        studio.value = "0.013".into();
        studio.stage().unwrap();
        let candidate = studio.visible().clone();
        assert_ne!(original, candidate);
        studio.show_before = true;
        assert_eq!(studio.visible(), &original);
        studio.finish_preview(false);
        assert_eq!(studio.current.project.revision(), 0);
        assert_eq!(studio.visible(), &original);
        studio.value = "0.013".into();
        studio.stage().unwrap();
        studio.finish_preview(true);
        assert_eq!(studio.visible(), &candidate);
        studio.history(Project::undo).unwrap();
        assert_eq!(studio.visible(), &original);
        studio.history(Project::redo).unwrap();
        assert_eq!(studio.visible(), &candidate);
    }

    #[test]
    fn invalid_preview_leaves_revision_and_camera_intact() {
        let mut studio = Studio::new(vre::relic().unwrap()).unwrap();
        studio.value = "NaN".into();
        assert!(studio.stage().is_err());
        assert!(studio.preview.is_none());
        assert_eq!(studio.current.project.revision(), 0);
        assert!(!studio.unsaved);
    }
}
