use std::env;
use std::fs;
use std::path::Path;

use eframe::egui;
use vre_core::{EntityId, Vec3};
use vre_project::{Project, ProjectStore};
use vre_scene::{NodeKind, Scene, SceneNode};
use vre_viewport::{Camera, ViewMode, ViewportFrame, ViewportSettings, render_scene};

fn main() -> eframe::Result {
    let mut args = env::args().skip(1);
    let first = args.next();

    if matches!(first.as_deref(), Some("--help" | "-h")) {
        print_usage();
        return Ok(());
    }

    if first.as_deref() == Some("--check-project") {
        let Some(path) = args.next() else {
            eprintln!("missing project path for --check-project");
            std::process::exit(2);
        };
        if args.next().is_some() {
            eprintln!("--check-project accepts exactly one project path");
            std::process::exit(2);
        }
        if let Err(error) = check_project(&path) {
            eprintln!("viewer check failed: {error}");
            std::process::exit(2);
        }
        return Ok(());
    }

    if first.as_deref() == Some("--render-preview") {
        let Some(project_path) = args.next() else {
            eprintln!("missing project path for --render-preview");
            std::process::exit(2);
        };
        let Some(output_path) = args.next() else {
            eprintln!("missing output PNG path for --render-preview");
            std::process::exit(2);
        };
        if args.next().is_some() {
            eprintln!("--render-preview accepts a project path and an output path");
            std::process::exit(2);
        }
        if let Err(error) = render_preview(&project_path, &output_path) {
            eprintln!("viewport preview failed: {error}");
            std::process::exit(2);
        }
        return Ok(());
    }

    let project_path = first;
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1440.0, 900.0])
            .with_min_inner_size([960.0, 620.0])
            .with_title("VRE — 3D Viewport"),
        ..Default::default()
    };

    eframe::run_native(
        "VRE — 3D Viewport",
        options,
        Box::new(move |_creation_context| Ok(Box::new(ViewerApp::new(project_path)))),
    )
}

fn print_usage() {
    println!(
        "VRE desktop viewer\n\n\
         Usage:\n\
           vre-viewer [project.vre]\n\
           vre-viewer --check-project <project.vre>\n\
           vre-viewer --help\n\n\
         Mouse controls:\n\
           Left drag: orbit camera\n\
           Right drag: pan camera\n\
           Mouse wheel: zoom\n\
         "
    );
}

fn render_project(
    path: &str,
    width: usize,
    height: usize,
) -> Result<(Project, ViewportFrame), String> {
    let project = ProjectStore::load(path).map_err(|error| error.to_string())?;
    let scene = project
        .scenes()
        .first()
        .ok_or("project contains no scenes")?;
    let mut camera = Camera::default();
    camera.frame_scene(scene);
    let frame = render_scene(scene, &camera, ViewportSettings::new(width, height))
        .map_err(|error| error.to_string())?;
    Ok((project, frame))
}

fn check_project(path: &str) -> Result<(), String> {
    let (project, frame) = render_project(path, 96, 96)?;
    println!(
        "PASS: {} | {} node(s), {} mesh(es), {} triangle(s), {} visible pixel(s)",
        project.summary(),
        frame.stats.node_count,
        frame.stats.mesh_count,
        frame.stats.triangle_count,
        frame.stats.covered_pixels,
    );
    Ok(())
}

fn render_preview(project_path: &str, output_path: &str) -> Result<(), String> {
    let (project, frame) = render_project(project_path, 640, 480)?;
    let output = Path::new(output_path);
    if let Some(parent) = output
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
    {
        fs::create_dir_all(parent).map_err(|error| error.to_string())?;
    }
    let image = image::RgbaImage::from_raw(frame.width as u32, frame.height as u32, frame.rgba)
        .ok_or("renderer returned an invalid RGBA buffer")?;
    image
        .save_with_format(output, image::ImageFormat::Png)
        .map_err(|error| error.to_string())?;
    println!(
        "Wrote {}x{} PNG preview for {} to {}",
        frame.width,
        frame.height,
        project.name(),
        output.display()
    );
    Ok(())
}

#[derive(Default)]
struct ViewerApp {
    project: Option<Project>,
    project_path: String,
    scene_index: usize,
    selected_node: Option<EntityId>,
    camera: Camera,
    mode: ViewMode,
    show_grid: bool,
    texture: Option<egui::TextureHandle>,
    last_frame: Option<ViewportFrame>,
    status: String,
    error: Option<String>,
}

impl ViewerApp {
    fn new(project_path: Option<String>) -> Self {
        let mut app = Self {
            camera: Camera::default(),
            show_grid: true,
            status: "Open a native VRE project to begin.".to_owned(),
            ..Default::default()
        };
        if let Some(path) = project_path {
            app.project_path = path;
            app.open_project();
        }
        app
    }

    fn open_project(&mut self) {
        let path = self.project_path.trim();
        if path.is_empty() {
            self.error = Some("Enter the path to a .vre project.".to_owned());
            return;
        }

        match ProjectStore::load(path) {
            Ok(project) => {
                if project.scenes().is_empty() {
                    self.error = Some("This project contains no scenes.".to_owned());
                    return;
                }
                self.scene_index = 0;
                let scene = &project.scenes()[0];
                self.camera.frame_scene(scene);
                self.selected_node = scene
                    .nodes()
                    .find(|node| node.mesh().is_some())
                    .map(SceneNode::id);
                self.project = Some(project);
                self.last_frame = None;
                self.texture = None;
                self.status = format!("Loaded {}", path);
                self.error = None;
            }
            Err(error) => {
                self.error = Some(format!("Could not open project: {error}"));
                self.status = "Project not loaded.".to_owned();
            }
        }
    }

    fn active_scene(&self) -> Option<&Scene> {
        self.project.as_ref()?.scenes().get(self.scene_index)
    }

    fn select_scene(&mut self, next: usize) {
        if let Some(project) = &self.project {
            if next < project.scenes().len() {
                self.scene_index = next;
                let scene = &project.scenes()[next];
                self.camera.frame_scene(scene);
                self.selected_node = scene
                    .nodes()
                    .find(|node| node.mesh().is_some())
                    .map(SceneNode::id);
                self.last_frame = None;
            }
        }
    }
}

impl eframe::App for ViewerApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let mut open_requested = false;
        egui::TopBottomPanel::top("project_bar").show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new("VRE").strong().size(18.0));
                ui.separator();
                ui.label("PROJECT");
                ui.add(
                    egui::TextEdit::singleline(&mut self.project_path)
                        .desired_width(360.0)
                        .hint_text("Path to a .vre project"),
                );
                if ui.button("Open project").clicked() {
                    open_requested = true;
                }
                if let Some(project) = &self.project {
                    ui.separator();
                    ui.label(egui::RichText::new(project.name()).strong());
                }
            });
            if open_requested {
                // Loaded after the panel closure so its project borrow has ended.
            }
        });
        if open_requested {
            self.open_project();
        }

        let scene_options: Vec<(usize, u64, usize)> = self
            .project
            .as_ref()
            .map(|project| {
                project
                    .scenes()
                    .iter()
                    .enumerate()
                    .map(|(index, scene)| (index, scene.id().get(), scene.node_count()))
                    .collect()
            })
            .unwrap_or_default();
        if scene_options.len() > 1 {
            egui::TopBottomPanel::top("scene_bar").show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label("SCENE");
                    let current_id = scene_options
                        .get(self.scene_index)
                        .map(|item| item.1)
                        .unwrap_or_default();
                    egui::ComboBox::from_id_salt("scene_selector")
                        .selected_text(format!("Scene {current_id}"))
                        .show_ui(ui, |ui| {
                            for (index, scene_id, node_count) in &scene_options {
                                if ui
                                    .selectable_label(
                                        self.scene_index == *index,
                                        format!("Scene {scene_id} ({node_count} nodes)"),
                                    )
                                    .clicked()
                                {
                                    self.select_scene(*index);
                                }
                            }
                        });
                });
            });
        }

        let tree_entries = self
            .active_scene()
            .map(build_tree_entries)
            .unwrap_or_default();
        egui::SidePanel::left("scene_hierarchy")
            .default_width(255.0)
            .min_width(190.0)
            .show(ctx, |ui| {
                ui.heading("Scene hierarchy");
                ui.label(egui::RichText::new("ASSETS AND COMPONENTS").weak().small());
                ui.separator();

                if tree_entries.is_empty() {
                    ui.label("No scene loaded.");
                    ui.label("Create a demo project with:");
                    ui.code("cargo run -p vre-cli -- create-demo demo.vre");
                } else {
                    egui::ScrollArea::vertical().show(ui, |ui| {
                        for entry in &tree_entries {
                            ui.horizontal(|ui| {
                                ui.add_space(entry.depth as f32 * 13.0);
                                let label = if entry.has_mesh { "◈" } else { "▣" };
                                let text = format!("{label} {}##{}", entry.name, entry.id);
                                if ui
                                    .selectable_label(self.selected_node == Some(entry.id), text)
                                    .clicked()
                                {
                                    self.selected_node = Some(entry.id);
                                }
                            });
                        }
                    });
                }
            });

        let selected_info = self.active_scene().and_then(|scene| {
            self.selected_node
                .and_then(|id| selected_node_info(scene, id))
        });
        egui::SidePanel::right("properties")
            .default_width(280.0)
            .min_width(220.0)
            .show(ctx, |ui| {
                ui.heading("Inspector");
                ui.separator();
                if let Some(info) = &selected_info {
                    ui.label(egui::RichText::new(&info.name).strong().size(16.0));
                    ui.label(format!("{:?}", info.kind));
                    ui.small(format!("Entity ID  {}", info.id));
                    if let Some(parent) = info.parent {
                        ui.small(format!("Parent     {parent}"));
                    }
                    ui.separator();
                    ui.label(egui::RichText::new("LOCAL TRANSFORM").weak().small());
                    ui.monospace(format!(
                        "Position  {:.3}  {:.3}  {:.3}",
                        info.translation.x, info.translation.y, info.translation.z
                    ));
                    ui.monospace(format!(
                        "Rotation  {:.3}  {:.3}  {:.3}  {:.3}",
                        info.rotation.x, info.rotation.y, info.rotation.z, info.rotation.w
                    ));
                    ui.monospace(format!(
                        "Scale     {:.3}  {:.3}  {:.3}",
                        info.scale.x, info.scale.y, info.scale.z
                    ));
                    ui.separator();
                    ui.label(egui::RichText::new("GEOMETRY").weak().small());
                    ui.monospace(format!("Vertices  {}", info.vertices));
                    ui.monospace(format!("Triangles {}", info.triangles));
                    if let Some((min, max)) = info.bounds {
                        ui.monospace(format!("Bounds X  {:.3} .. {:.3}", min.x, max.x));
                        ui.monospace(format!("Bounds Y  {:.3} .. {:.3}", min.y, max.y));
                        ui.monospace(format!("Bounds Z  {:.3} .. {:.3}", min.z, max.z));
                    }
                    ui.separator();
                    ui.label(egui::RichText::new("WORLD POSITION").weak().small());
                    ui.monospace(format!(
                        "{:.3}  {:.3}  {:.3}",
                        info.world_position.x, info.world_position.y, info.world_position.z
                    ));
                } else {
                    ui.label("Select a component to inspect its transform and geometry.");
                }
            });

        egui::TopBottomPanel::bottom("status_bar").show(ctx, |ui| {
            ui.horizontal(|ui| {
                if let Some(frame) = &self.last_frame {
                    ui.label(format!(
                        "{} nodes  ·  {} meshes  ·  {} triangles",
                        frame.stats.node_count, frame.stats.mesh_count, frame.stats.triangle_count
                    ));
                    ui.separator();
                    ui.label(format!("{} visible pixels", frame.stats.covered_pixels));
                }
                ui.separator();
                if let Some(error) = &self.error {
                    ui.colored_label(egui::Color32::LIGHT_RED, error);
                } else {
                    ui.label(&self.status);
                }
            });
        });

        let active_scene = self
            .project
            .as_ref()
            .and_then(|project| project.scenes().get(self.scene_index));
        let camera = &mut self.camera;
        let mode = &mut self.mode;
        let show_grid = &mut self.show_grid;
        let texture = &mut self.texture;
        let last_frame = &mut self.last_frame;
        let selected_node = &mut self.selected_node;
        let mut frame_requested = false;

        egui::CentralPanel::default().show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new("VIEWPORT").strong());
                ui.separator();
                ui.selectable_value(mode, ViewMode::Solid, "Solid");
                ui.selectable_value(mode, ViewMode::Wireframe, "Wireframe");
                ui.selectable_value(mode, ViewMode::Normals, "Normals");
                ui.separator();
                ui.checkbox(show_grid, "Grid");
                if ui.button("Frame all").clicked() {
                    frame_requested = true;
                }
            });
            ui.separator();

            if let Some(scene) = active_scene {
                let available = ui.available_size();
                let width = available.x.floor().clamp(160.0, 1280.0) as usize;
                let height = available.y.floor().clamp(120.0, 1024.0) as usize;
                let settings = ViewportSettings {
                    width,
                    height,
                    mode: *mode,
                    selected: *selected_node,
                    show_grid: *show_grid,
                };

                match render_scene(scene, camera, settings) {
                    Ok(frame) => {
                        let image = egui::ColorImage::from_rgba_unmultiplied(
                            [frame.width, frame.height],
                            &frame.rgba,
                        );
                        if let Some(texture_handle) = texture.as_mut() {
                            texture_handle.set(image, egui::TextureOptions::LINEAR);
                        } else {
                            *texture = Some(ui.ctx().load_texture(
                                "vre_viewport",
                                image,
                                egui::TextureOptions::LINEAR,
                            ));
                        }
                        *last_frame = Some(frame);
                        if let Some(texture_handle) = texture.as_ref() {
                            let size = egui::vec2(width as f32, height as f32);
                            let response = ui.add(
                                egui::Image::new((texture_handle.id(), size))
                                    .fit_to_exact_size(size)
                                    .sense(egui::Sense::click_and_drag()),
                            );

                            if response.dragged_by(egui::PointerButton::Primary) {
                                let delta = ui.input(|input| input.pointer.delta());
                                camera
                                    .orbit(f64::from(delta.x) * 0.008, f64::from(delta.y) * 0.008);
                            }
                            if response.dragged_by(egui::PointerButton::Secondary)
                                || response.dragged_by(egui::PointerButton::Middle)
                            {
                                let delta = ui.input(|input| input.pointer.delta());
                                camera.pan(f64::from(delta.x), f64::from(delta.y), height);
                            }
                            if response.hovered() {
                                let scroll = ui.input(|input| input.raw_scroll_delta.y);
                                if scroll != 0.0 {
                                    camera.zoom(f64::from(scroll));
                                }
                            }
                            if response.clicked() {
                                if let (Some(position), Some(frame)) =
                                    (response.interact_pointer_pos(), last_frame.as_ref())
                                {
                                    let x = (position.x - response.rect.min.x).floor().max(0.0)
                                        as usize;
                                    let y = (position.y - response.rect.min.y).floor().max(0.0)
                                        as usize;
                                    if let Some(id) = frame.entity_at(x, y) {
                                        *selected_node = Some(id);
                                    }
                                }
                            }
                        }
                    }
                    Err(error) => {
                        ui.colored_label(egui::Color32::LIGHT_RED, error.to_string());
                    }
                }
            } else {
                ui.vertical_centered(|ui| {
                    ui.add_space(100.0);
                    ui.heading("Welcome to VRE");
                    ui.label("Open a .vre project to inspect its geometry.");
                    ui.label("This viewer is an early viewport milestone.");
                    ui.add_space(12.0);
                    ui.label("Create a sample project:");
                    ui.code("cargo run --release -p vre-cli -- create-demo AetherRelic.vre");
                    ui.label("Then open AetherRelic.vre using the project field above.");
                });
            }
        });

        if frame_requested {
            if let Some(scene) = self
                .project
                .as_ref()
                .and_then(|project| project.scenes().get(self.scene_index))
            {
                self.camera.frame_scene(scene);
            }
        }
    }
}

#[derive(Clone)]
struct TreeEntry {
    id: EntityId,
    name: String,
    depth: usize,
    has_mesh: bool,
}

fn build_tree_entries(scene: &Scene) -> Vec<TreeEntry> {
    fn append_children(
        scene: &Scene,
        parent: Option<EntityId>,
        depth: usize,
        out: &mut Vec<TreeEntry>,
    ) {
        for node in scene.nodes().filter(|node| node.parent() == parent) {
            out.push(TreeEntry {
                id: node.id(),
                name: node.name().to_owned(),
                depth,
                has_mesh: node.mesh().is_some(),
            });
            append_children(scene, Some(node.id()), depth + 1, out);
        }
    }
    let mut entries = Vec::new();
    append_children(scene, None, 0, &mut entries);
    entries
}

struct SelectedInfo {
    id: EntityId,
    name: String,
    kind: NodeKind,
    parent: Option<EntityId>,
    translation: Vec3,
    rotation: vre_core::Quat,
    scale: Vec3,
    vertices: usize,
    triangles: usize,
    bounds: Option<(Vec3, Vec3)>,
    world_position: Vec3,
}

fn selected_node_info(scene: &Scene, id: EntityId) -> Option<SelectedInfo> {
    let node = scene.node(id)?;
    let world = scene.world_transform(id).ok()?;
    let (vertices, triangles, bounds) = if let Some(mesh) = node.mesh() {
        let bounds = mesh.bounds().map(|b| (b.min, b.max));
        (mesh.vertices().len(), mesh.triangles().len(), bounds)
    } else {
        (0, 0, None)
    };
    let transform = node.transform();
    Some(SelectedInfo {
        id,
        name: node.name().to_owned(),
        kind: node.kind(),
        parent: node.parent(),
        translation: transform.translation,
        rotation: transform.rotation,
        scale: transform.scale,
        vertices,
        triangles,
        bounds,
        world_position: world.transform_point(Vec3::ZERO),
    })
}
