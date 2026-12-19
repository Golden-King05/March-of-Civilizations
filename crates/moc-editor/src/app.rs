//! The editor's window: a paint canvas over the province raster, a tool
//! panel for colour, and a details panel for the selected province.

use std::collections::{HashSet, VecDeque};
use std::path::PathBuf;

use eframe::egui;

use crate::basemap::{BaseMapKind, BaseMaps};
use crate::content::{self, ColorStatus, Content};
use crate::guides::{self, Guides};
use crate::peoples::{self, PeoplesLayer};
use crate::states_view::{StateView, ViewMode};
use crate::tiles::{self, TileSource};

/// Bounded so an unbroken painting or erasing session cannot grow without
/// limit — each entry only costs as much memory as the pixels one stroke
/// actually touched, but a very long editing session should still have a
/// ceiling. Undo and redo share this cap: a redo entry only exists because it
/// was just popped off the undo stack, so the two can never together exceed
/// twice this, and each stack is capped at it individually.
const MAX_UNDO_STROKES: usize = 60;

/// Pure black — `moc_map::bitmap::NO_PROVINCE`'s "nothing here" colour — is
/// what erasing paints back to, so an erased pixel reads as ocean or
/// unpainted exactly the way it would if it had never been touched.
const ERASE_COLOR: [u8; 3] = [0, 0, 0];

/// The scenario years a province's peoples are authored for.
const PEOPLE_YEARS: [i32; 2] = [1836, 2016];

#[derive(Default)]
struct Stroke {
    /// Pixels this stroke changed, as (x, y, colour before, colour after), so
    /// undo and redo can each restore exactly what was there rather than
    /// guessing at a fill.
    changes: Vec<(u32, u32, [u8; 3], [u8; 3])>,
    touched: HashSet<(u32, u32)>,
}

/// Which action a left-click or left-drag on the canvas performs. Kept as one
/// exclusive choice rather than folding pick/select into painting's own
/// click-vs-drag distinction, so each has one unambiguous input rather than
/// three behaviours sharing one mouse button by accident.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tool {
    Paint,
    Erase,
    PickColor,
    Select,
    Fill,
    /// Assigns the active state to whichever province is clicked or dragged over.
    SetState,
}

/// What the fill bucket replaces.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FillMode {
    /// The clicked pixel's colour, but only the pieces joined to it.
    Connected,
    /// Every pixel on the map with the clicked pixel's colour.
    AllOfColor,
}

/// The most pixels one fill may change. Each changed pixel is kept for undo, so
/// filling the whole ocean would cost hundreds of megabytes; past this the fill
/// is refused and nothing changes.
const MAX_FILL_PIXELS: usize = 6_000_000;

/// Which tier of the administrative hierarchy the right-hand panel is
/// browsing. The three tiers this tool covers, low to high.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PanelMode {
    Provinces,
    States,
    Regions,
    /// The parts provinces are cut into, painted on a layer of their own.
    Subprovinces,
}

pub struct EditorApp {
    map_dir: Option<PathBuf>,
    content: Content,
    raster: Option<image::RgbImage>,
    texture: Option<egui::TextureHandle>,
    base_maps: BaseMaps,
    /// GeoJSON outlines to work from, drawn over the canvas.
    guides: Guides,
    /// The World Ancestry Dots map, read live, to draw provinces against.
    peoples: PeoplesLayer,
    /// Provinces coloured by state, and the tool to change a province's state.
    state_view: StateView,
    /// The provinces the state tool has changed since the pointer went down.
    state_batch: Vec<(usize, String)>,
    /// The sub-province layer, and the tool to paint it.
    subs: crate::subs_view::SubMap,

    /// Image-pixel coordinates of the point under the canvas's top-left
    /// corner, and screen pixels per image pixel — the two numbers that
    /// define the current view.
    pan: egui::Vec2,
    zoom: f32,

    tool: Tool,
    fill_mode: FillMode,
    brush_rgb: [u8; 3],
    brush_hex_input: String,
    brush_radius: f32,

    mode: PanelMode,
    selected: Option<usize>,
    search: String,
    new_deposit_good: String,
    new_deposit_size: u32,
    new_people_culture: String,
    new_people_share: f32,
    /// Which scenario year's peoples the Provinces tab is showing.
    people_year: i32,

    selected_state: Option<usize>,
    state_search: String,
    new_state_key: String,

    selected_region: Option<usize>,
    region_search: String,
    new_region_key: String,

    undo_stack: VecDeque<Stroke>,
    redo_stack: VecDeque<Stroke>,
    current_stroke: Option<Stroke>,

    status: String,
    unsaved: bool,
}

impl EditorApp {
    pub fn new(cc: &eframe::CreationContext<'_>, map_dir: Option<PathBuf>) -> Self {
        let mut app = EditorApp {
            map_dir: None,
            content: Content::default(),
            raster: None,
            texture: None,
            base_maps: BaseMaps::default(),
            guides: Guides::default(),
            peoples: PeoplesLayer::default(),
            state_view: StateView::default(),
            state_batch: Vec::new(),
            subs: Default::default(),
            pan: egui::Vec2::ZERO,
            zoom: 1.0,
            tool: Tool::Paint,
            fill_mode: FillMode::Connected,
            brush_rgb: [255, 0, 0],
            brush_hex_input: content::rgb_to_hex([255, 0, 0]),
            brush_radius: 3.0,
            mode: PanelMode::Provinces,
            selected: None,
            search: String::new(),
            new_deposit_good: String::new(),
            new_deposit_size: 1,
            new_people_culture: String::new(),
            new_people_share: 1.0,
            people_year: PEOPLE_YEARS[1],
            selected_state: None,
            state_search: String::new(),
            new_state_key: String::new(),
            selected_region: None,
            region_search: String::new(),
            new_region_key: String::new(),
            undo_stack: VecDeque::new(),
            redo_stack: VecDeque::new(),
            current_stroke: None,
            status: String::new(),
            unsaved: false,
        };
        if let Some(dir) = map_dir {
            app.open(&cc.egui_ctx, dir);
        }
        app
    }

    fn open(&mut self, ctx: &egui::Context, dir: PathBuf) {
        match Content::load(&dir) {
            Ok(content) => self.content = content,
            Err(error) => {
                self.status = format!("could not read the CSVs in {}: {error}", dir.display());
                return;
            }
        }
        match image::open(dir.join(content::PROVINCE_IMAGE)) {
            Ok(image) => {
                let raster = image.to_rgb8();
                let color_image = to_color_image(&raster);
                let texture = ctx.load_texture(
                    "province-raster",
                    color_image,
                    egui::TextureOptions::NEAREST,
                );
                self.zoom = 1400.0 / raster.width() as f32;
                let (width, height) = (raster.width(), raster.height());
                self.raster = Some(raster);
                self.texture = Some(texture);
                // Cached country and state-boundary layers were rasterised
                // for whatever was previously open; a different map, quite
                // possibly a different size, invalidates both.
                self.base_maps = BaseMaps::default();
                // The country-outline layer ships with the repository — no
                // download, no file picker — so it comes up on screen right
                // away with just its opacity to adjust, rather than sitting
                // behind a button the first-time user has no reason to press.
                self.base_maps.active = BaseMapKind::Countries;
                self.base_maps.ensure_countries(ctx, &dir, width, height);
                // Guides belong to the map folder like the base maps do, and
                // the ones that ship with it come up switched on.
                let (guides, problems) = Guides::load(&dir);
                self.guides = guides;
                self.state_view = StateView::default();
                self.state_batch.clear();
                self.subs = crate::subs_view::SubMap::load(&dir, width, height);
                self.status = format!(
                    "loaded {} provinces, {} states, {} regions from {}",
                    self.content.provinces.len(),
                    self.content.states.len(),
                    self.content.regions.len(),
                    dir.display()
                );
                if let Some(problem) = problems.first() {
                    self.status
                        .push_str(&format!(" — could not read guide {problem}"));
                }
                self.map_dir = Some(dir);
                self.unsaved = false;
            }
            Err(error) => {
                self.status = format!("could not read provinces.png: {error}");
            }
        }
    }

    fn save(&mut self) {
        let Some(dir) = &self.map_dir else { return };
        let Some(raster) = &self.raster else { return };
        if let Err(error) = self.content.save(dir) {
            self.status = format!("save failed: {error}");
            return;
        }
        if let Err(error) = raster.save(dir.join(content::PROVINCE_IMAGE)) {
            self.status = format!("save failed: {error}");
            return;
        }
        if let Err(error) = self.subs.save(dir) {
            self.status = format!("save failed: {error}");
            return;
        }
        self.unsaved = false;
        self.status = format!(
            "saved {} provinces, {} states, {} regions to {}",
            self.content.provinces.len(),
            self.content.states.len(),
            self.content.regions.len(),
            dir.display()
        );
    }

    fn set_brush(&mut self, rgb: [u8; 3]) {
        self.brush_rgb = rgb;
        self.brush_hex_input = content::rgb_to_hex(rgb);
    }

    /// Paints a filled circle of `color` into the raster, in image-pixel
    /// coordinates, recording what was there before and after into the
    /// in-progress stroke so it can be undone, and redone, as one action.
    ///
    /// `color` rather than always `self.brush_rgb` is what lets one method
    /// serve both the Paint and Erase tools — erasing is exactly a paint with
    /// the colour fixed to [`ERASE_COLOR`] instead of read from the brush.
    fn paint_at(&mut self, center: egui::Pos2, color: [u8; 3]) {
        let (Some(raster), Some(texture)) = (&mut self.raster, &mut self.texture) else {
            return;
        };
        let radius = self.brush_radius.max(0.5);
        let width = raster.width();
        let height = raster.height();
        let x_min = (center.x - radius).floor().max(0.0) as u32;
        let y_min = (center.y - radius).floor().max(0.0) as u32;
        let x_max = ((center.x + radius).ceil() as i64).clamp(0, width as i64 - 1) as u32;
        let y_max = ((center.y + radius).ceil() as i64).clamp(0, height as i64 - 1) as u32;
        if x_min > x_max || y_min > y_max {
            return;
        }

        let stroke = self.current_stroke.get_or_insert_with(Stroke::default);
        let radius_sq = radius * radius;
        for y in y_min..=y_max {
            for x in x_min..=x_max {
                let dx = x as f32 + 0.5 - center.x;
                let dy = y as f32 + 0.5 - center.y;
                if dx * dx + dy * dy > radius_sq {
                    continue;
                }
                if !stroke.touched.insert((x, y)) {
                    continue;
                }
                let old = raster.get_pixel(x, y).0;
                if old == color {
                    continue;
                }
                stroke.changes.push((x, y, old, color));
                raster.put_pixel(x, y, image::Rgb(color));
            }
        }

        refresh_texture_region(raster, texture, x_min, y_min, x_max, y_max);
        self.state_view
            .refresh_region(raster, (x_min, y_min, x_max, y_max));
        self.unsaved = true;
    }

    /// The fill bucket: replaces the colour under `point` with the brush colour,
    /// either just the connected area or every pixel of that colour, as one
    /// undoable action.
    fn fill_at(&mut self, point: egui::Pos2) {
        let color = self.brush_rgb;
        let mode = self.fill_mode;
        let (Some(raster), Some(texture)) = (&mut self.raster, &mut self.texture) else {
            return;
        };
        if point.x < 0.0 || point.y < 0.0 {
            return;
        }
        let (x, y) = (point.x as u32, point.y as u32);
        if x >= raster.width() || y >= raster.height() {
            return;
        }
        match fill(raster, x, y, color, mode, MAX_FILL_PIXELS) {
            Err(FillError::SameColor) => {
                self.status = "that area is already the brush colour".to_owned();
            }
            Err(FillError::TooLarge) => {
                self.status = format!(
                    "that fill would change more than {MAX_FILL_PIXELS} pixels — \
                     nothing was changed"
                );
            }
            Ok(changes) => {
                let (mut x_min, mut y_min) = (u32::MAX, u32::MAX);
                let (mut x_max, mut y_max) = (0, 0);
                for &(x, y, _, _) in &changes {
                    x_min = x_min.min(x);
                    y_min = y_min.min(y);
                    x_max = x_max.max(x);
                    y_max = y_max.max(y);
                }
                refresh_texture_region(raster, texture, x_min, y_min, x_max, y_max);
                self.state_view
                    .refresh_region(raster, (x_min, y_min, x_max, y_max));
                self.status = format!("filled {} pixels", changes.len());
                self.unsaved = true;
                self.current_stroke = Some(Stroke {
                    changes,
                    touched: HashSet::new(),
                });
                self.finish_stroke();
            }
        }
    }

    fn finish_stroke(&mut self) {
        let Some(stroke) = self.current_stroke.take() else {
            return;
        };
        if stroke.changes.is_empty() {
            return;
        }
        // Every change in one stroke paints the same colour, so the first
        // entry says what the whole stroke did.
        let painted = stroke.changes[0].3;
        if painted != ERASE_COLOR {
            // The province this colour now belongs to — created fresh if
            // this hex had never been painted before, so a brand new colour
            // walks straight into the details panel ready to be named. Pure
            // black never gets this treatment: it is "no province" by
            // convention (see `moc_map::bitmap::NO_PROVINCE`), not a real one
            // waiting to be named, which is exactly what erasing relies on.
            let index = self
                .content
                .get_or_create_province(&content::rgb_to_hex(painted));
            self.selected = Some(index);
        }
        // A fresh action invalidates whatever redo history existed, the same
        // way any other editor's undo tree works: redo only ever replays what
        // undo just took back, never something else entirely.
        self.redo_stack.clear();
        self.undo_stack.push_back(stroke);
        if self.undo_stack.len() > MAX_UNDO_STROKES {
            self.undo_stack.pop_front();
        }
    }

    fn undo(&mut self) {
        if self.mode == PanelMode::Subprovinces {
            let region = self.subs.undo();
            self.subs.note(region);
            self.unsaved = true;
            return;
        }
        let (Some(raster), Some(texture)) = (&mut self.raster, &mut self.texture) else {
            return;
        };
        let Some(stroke) = self.undo_stack.pop_back() else {
            self.status = "nothing to undo".to_owned();
            return;
        };
        let bounds = apply_stroke(raster, &stroke, StrokeDirection::Undo);
        refresh_texture_region(raster, texture, bounds.0, bounds.1, bounds.2, bounds.3);
        self.state_view.refresh_region(raster, bounds);
        self.unsaved = true;
        self.redo_stack.push_back(stroke);
        if self.redo_stack.len() > MAX_UNDO_STROKES {
            self.redo_stack.pop_front();
        }
    }

    fn redo(&mut self) {
        if self.mode == PanelMode::Subprovinces {
            let region = self.subs.redo();
            self.subs.note(region);
            self.unsaved = true;
            return;
        }
        let (Some(raster), Some(texture)) = (&mut self.raster, &mut self.texture) else {
            return;
        };
        let Some(stroke) = self.redo_stack.pop_back() else {
            self.status = "nothing to redo".to_owned();
            return;
        };
        let bounds = apply_stroke(raster, &stroke, StrokeDirection::Redo);
        refresh_texture_region(raster, texture, bounds.0, bounds.1, bounds.2, bounds.3);
        self.state_view.refresh_region(raster, bounds);
        self.unsaved = true;
        self.undo_stack.push_back(stroke);
        if self.undo_stack.len() > MAX_UNDO_STROKES {
            self.undo_stack.pop_front();
        }
    }

    /// Screen point to image-pixel coordinates, given where the canvas is
    /// drawn on screen right now.
    /// The Guides section of the side panel: which outline layers are on, what
    /// priorities they show, and a list to jump to each area from.
    fn guides_panel(&mut self, ui: &mut egui::Ui) {
        ui.separator();
        ui.heading("Guides");
        ui.label("GeoJSON outlines to work from. Never saved into the map.");
        if self.guides.layers.is_empty() {
            ui.label("No guides in this map's guides/ folder.");
        }

        let mut remove = None;
        let mut reload = None;
        let mut jump = None;
        for (layer_index, layer) in self.guides.layers.iter_mut().enumerate() {
            ui.group(|ui| {
                ui.horizontal(|ui| {
                    ui.checkbox(&mut layer.enabled, &layer.name);
                    ui.label(format!("({})", layer.features.len()));
                });
                if !layer.enabled {
                    return;
                }
                ui.add(egui::Slider::new(&mut layer.opacity, 0.1..=1.0).text("opacity"));
                let counts = layer.counts();
                ui.horizontal(|ui| {
                    for (slot, count) in counts.iter().enumerate() {
                        let [r, g, b] = guides::priority_color(slot as u8 + 1);
                        let label = egui::RichText::new(format!("P{} · {count}", slot + 1))
                            .color(egui::Color32::from_rgb(r, g, b));
                        ui.checkbox(&mut layer.show_priority[slot], label);
                    }
                });
                ui.add(
                    egui::TextEdit::singleline(&mut layer.filter)
                        .hint_text("filter by name, state key, country or note"),
                );
                egui::CollapsingHeader::new("Areas")
                    .id_salt(("guide-areas", layer_index))
                    .show(ui, |ui| {
                        egui::ScrollArea::vertical()
                            .max_height(240.0)
                            .show(ui, |ui| {
                                for (feature_index, feature) in layer.features.iter().enumerate() {
                                    if !layer.shows(feature) {
                                        continue;
                                    }
                                    let [r, g, b] = guides::priority_color(feature.priority);
                                    let place = if feature.state.is_empty() {
                                        String::new()
                                    } else {
                                        format!(" · {}", feature.state)
                                    };
                                    let text = egui::RichText::new(format!(
                                        "P{} {}{place}",
                                        feature.priority, feature.name
                                    ))
                                    .color(egui::Color32::from_rgb(r, g, b));
                                    if ui.selectable_label(false, text).clicked() {
                                        jump = Some((layer_index, feature_index));
                                    }
                                }
                            });
                    });
                ui.horizontal(|ui| {
                    if layer.path.is_some() && ui.small_button("↻ Reload").clicked() {
                        reload = Some(layer_index);
                    }
                    if ui.small_button("✖ Remove").clicked() {
                        remove = Some(layer_index);
                    }
                });
            });
        }

        if ui.button("Add GeoJSON…").clicked()
            && let Some(path) = rfd::FileDialog::new()
                .add_filter("GeoJSON", &["geojson", "json"])
                .pick_file()
        {
            self.status = match self.guides.add_file(&path) {
                Ok(()) => format!("added guide {}", path.display()),
                Err(error) => format!("could not load {}: {error:#}", path.display()),
            };
        }
        if let Some(index) = reload {
            self.status = match self.guides.reload(index) {
                Ok(()) => "reloaded the guide".to_owned(),
                Err(error) => format!("could not reload the guide: {error:#}"),
            };
        }
        if let Some(index) = remove {
            self.guides.remove(index);
        }
        if let Some((layer, feature)) = jump {
            self.guides.focus = Some((layer, feature));
            self.guides.picked = Some((layer, feature));
            // Select the province too, so its fields are right there to edit.
            if let Some(hex) = self.guides.layers[layer].features[feature].hex.clone() {
                self.selected = self.content.find(&hex);
            }
        }
    }

    /// Brings the focused guide area into view, zoomed to fit it.
    fn apply_guide_focus(&mut self, canvas_rect: egui::Rect, image_size: egui::Vec2) {
        let Some((layer, feature)) = self.guides.focus.take() else {
            return;
        };
        let Some(feature) = self
            .guides
            .layers
            .get(layer)
            .and_then(|layer| layer.features.get(feature))
        else {
            return;
        };
        let [min_lon, min_lat, max_lon, max_lat] = feature.bounds;
        let low = guides::world_to_image(min_lon, max_lat, image_size.x, image_size.y);
        let high = guides::world_to_image(max_lon, min_lat, image_size.x, image_size.y);
        let (width, height) = ((high[0] - low[0]).max(1.0), (high[1] - low[1]).max(1.0));
        // Leave room around the area, and never zoom past where a province's
        // own pixels are readable.
        let fit = (canvas_rect.width() / width).min(canvas_rect.height() / height) * 0.45;
        self.zoom = fit.clamp(0.3, 12.0);
        self.pan = egui::vec2(
            (low[0] + high[0]) / 2.0 - canvas_rect.width() / 2.0 / self.zoom,
            (low[1] + high[1]) / 2.0 - canvas_rect.height() / 2.0 / self.zoom,
        );
    }

    /// Draws every shown guide outline over the canvas, and a tooltip for the
    /// area under the pointer.
    fn draw_guides(
        &self,
        painter: &egui::Painter,
        response: &egui::Response,
        canvas_rect: egui::Rect,
        screen_origin: egui::Pos2,
        image_size: egui::Vec2,
    ) -> bool {
        let to_screen = |point: [f32; 2]| {
            let pixel = guides::world_to_image(point[0], point[1], image_size.x, image_size.y);
            screen_origin + egui::vec2(pixel[0], pixel[1]) * self.zoom
        };

        let hovered = response.hover_pos().and_then(|pointer| {
            let image = self.to_image_space(canvas_rect, pointer);
            let [lon, lat] = guides::image_to_world(image.x, image.y, image_size.x, image_size.y);
            self.guides
                .layers
                .iter()
                .enumerate()
                .filter(|(_, layer)| layer.enabled)
                .find_map(|(index, layer)| layer.feature_at(lon, lat).map(|f| (index, f)))
        });

        for (layer_index, layer) in self.guides.layers.iter().enumerate() {
            if !layer.enabled {
                continue;
            }
            let alpha = (layer.opacity * 255.0) as u8;
            for (feature_index, feature) in layer.features.iter().enumerate() {
                if !layer.shows(feature) {
                    continue;
                }
                // Skip what is off screen; a guide can hold thousands of areas.
                let corner_a = to_screen([feature.bounds[0], feature.bounds[3]]);
                let corner_b = to_screen([feature.bounds[2], feature.bounds[1]]);
                if !canvas_rect.intersects(egui::Rect::from_two_pos(corner_a, corner_b)) {
                    continue;
                }
                let emphasised = hovered == Some((layer_index, feature_index))
                    || self.guides.picked == Some((layer_index, feature_index));
                let [r, g, b] = guides::priority_color(feature.priority);
                let color = egui::Color32::from_rgba_unmultiplied(r, g, b, alpha);
                // A wide faint stroke under a narrow bright one reads against
                // both the dark ocean and the pale province colours.
                let halo = egui::Stroke::new(
                    if emphasised { 7.0 } else { 4.0 },
                    egui::Color32::from_rgba_unmultiplied(0, 0, 0, alpha / 3),
                );
                let line = egui::Stroke::new(if emphasised { 3.5 } else { 2.0 }, color);
                for ring in &feature.rings {
                    let points: Vec<egui::Pos2> = ring.iter().map(|p| to_screen(*p)).collect();
                    painter.add(egui::epaint::PathShape::closed_line(points.clone(), halo));
                    painter.add(egui::epaint::PathShape::closed_line(points, line));
                }
            }
        }

        if let Some((layer, feature)) = hovered {
            let feature = &self.guides.layers[layer].features[feature];
            response.clone().on_hover_ui_at_pointer(|ui| {
                ui.set_max_width(340.0);
                let [r, g, b] = guides::priority_color(feature.priority);
                ui.colored_label(
                    egui::Color32::from_rgb(r, g, b),
                    egui::RichText::new(format!("P{} · {}", feature.priority, feature.name))
                        .strong(),
                );
                if !feature.state.is_empty() {
                    ui.label(format!("{} ({})", feature.state, feature.country));
                }
                if let Some(population) = feature.population {
                    ui.label(format!("{population} people in 2016"));
                }
                if let Some(peoples) = &feature.peoples {
                    ui.label(peoples);
                }
                if !feature.note.is_empty() {
                    ui.label(&feature.note);
                }
            });
        }
        hovered.is_some()
    }

    /// The States section of the side panel: show the states over the map, filter
    /// to one, pick the state the Set state tool assigns, and find provinces
    /// that have none.
    fn states_panel(&mut self, ui: &mut egui::Ui) {
        ui.separator();
        ui.heading("States");
        ui.label("Colour every province by its state, and change it by click.");
        if ui
            .checkbox(&mut self.state_view.enabled, "Show states over the map")
            .changed()
        {
            self.state_view.dirty = true;
        }
        if !self.state_view.enabled {
            return;
        }
        ui.add(egui::Slider::new(&mut self.state_view.opacity, 0.1..=1.0).text("opacity"));
        ui.horizontal_wrapped(|ui| {
            for (mode, label) in [
                (ViewMode::AllStates, "All states"),
                (ViewMode::ActiveOnly, "Active state only"),
                (ViewMode::UnassignedOnly, "Unassigned only"),
            ] {
                if ui
                    .selectable_label(self.state_view.mode == mode, label)
                    .clicked()
                {
                    self.state_view.mode = mode;
                    self.state_view.dirty = true;
                }
            }
        });

        // The active state: searched by name or key, never typed blind.
        ui.label("Active state — the filter's subject and what Set state assigns:");
        ui.add(
            egui::TextEdit::singleline(&mut self.state_view.search)
                .hint_text("search states by name or key"),
        );
        let query = self.state_view.search.trim().to_ascii_lowercase();
        let mut chosen = None;
        if !query.is_empty() {
            let matches: Vec<(String, String)> = self
                .content
                .states
                .iter()
                .filter(|state| {
                    state.key.to_ascii_lowercase().contains(&query)
                        || state.name.to_ascii_lowercase().contains(&query)
                })
                .take(10)
                .map(|state| (state.key.clone(), state.name.clone()))
                .collect();
            if matches.is_empty() {
                ui.colored_label(egui::Color32::GRAY, "no state matches");
            }
            ui.horizontal_wrapped(|ui| {
                for (key, name) in matches {
                    let [r, g, b] = crate::states_view::state_color(&key);
                    let label = egui::RichText::new(format!("{name} ({key})"))
                        .color(egui::Color32::from_rgb(r, g, b));
                    if ui.small_button(label).clicked() {
                        chosen = Some(key);
                    }
                }
            });
        }
        if let Some(key) = chosen {
            self.state_view.active = key;
            self.state_view.search.clear();
            self.state_view.dirty = true;
        }
        if self.state_view.active.is_empty() {
            ui.colored_label(egui::Color32::GRAY, "no active state chosen yet");
        } else {
            let key = self.state_view.active.clone();
            let name = self
                .content
                .find_state(&key)
                .map_or(String::new(), |index| {
                    self.content.states[index].name.clone()
                });
            let count = self
                .content
                .provinces
                .iter()
                .filter(|province| province.state == key)
                .count();
            let [r, g, b] = crate::states_view::state_color(&key);
            ui.colored_label(
                egui::Color32::from_rgb(r, g, b),
                format!("● {name} ({key}) — {count} provinces"),
            );
        }

        let unassigned = self
            .content
            .provinces
            .iter()
            .filter(|province| {
                !(province.water && province.state.is_empty())
                    && (province.state.is_empty()
                        || self.content.find_state(&province.state).is_none())
            })
            .count();
        if unassigned == 0 {
            ui.colored_label(
                egui::Color32::from_rgb(90, 190, 110),
                "every province has a state",
            );
        } else {
            ui.colored_label(
                egui::Color32::from_rgb(255, 80, 210),
                format!("{unassigned} provinces have no valid state (hot pink)"),
            );
        }

        ui.horizontal(|ui| {
            if ui.small_button("↻ Refresh").clicked() {
                self.state_view.dirty = true;
            }
            let undo_label = format!("↩ Undo state change ({})", self.state_view.undo.len());
            if ui
                .add_enabled(
                    !self.state_view.undo.is_empty(),
                    egui::Button::new(undo_label).small(),
                )
                .clicked()
            {
                self.undo_state_change();
            }
        });
    }

    /// The province under an image-space point, if it has a row.
    fn province_at(&self, point: egui::Pos2) -> Option<usize> {
        let raster = self.raster.as_ref()?;
        if point.x < 0.0 || point.y < 0.0 {
            return None;
        }
        let (x, y) = (point.x as u32, point.y as u32);
        if x >= raster.width() || y >= raster.height() {
            return None;
        }
        let rgb = raster.get_pixel(x, y).0;
        if rgb == ERASE_COLOR {
            return None;
        }
        self.content.find(&content::rgb_to_hex(rgb))
    }

    /// Recolours one province in the overlay after its state changed.
    fn refresh_state_overlay(&mut self, index: usize) {
        let Some(raster) = &self.raster else { return };
        let province = self.content.provinces[index].clone();
        let content = &self.content;
        self.state_view.update_province(
            &province,
            &|key| content.find_state(key).is_some(),
            raster,
            &content.provinces,
        );
    }

    /// Set state: puts the province under `point` in the active state.
    fn assign_state_at(&mut self, point: egui::Pos2) {
        let Some(index) = self.province_at(point) else {
            return;
        };
        let active = self.state_view.active.clone();
        if active.is_empty() {
            self.status = "choose an active state under States first".to_owned();
            return;
        }
        if self.content.provinces[index].state == active {
            return;
        }
        let old = std::mem::replace(&mut self.content.provinces[index].state, active.clone());
        self.state_batch.push((index, old));
        self.unsaved = true;
        self.refresh_state_overlay(index);
        self.status = format!("{} → {active}", self.content.provinces[index].name);
    }

    /// Set state with Ctrl held: reads the state off the province instead.
    fn pick_state_at(&mut self, point: egui::Pos2) {
        if let Some(index) = self.province_at(point) {
            self.adopt_state_of(index);
        }
    }

    /// Makes a province's state the active one, if it has one.
    fn adopt_state_of(&mut self, index: usize) {
        let state = self.content.provinces[index].state.clone();
        if !state.is_empty() && state != self.state_view.active {
            self.state_view.active = state.clone();
            // Only the active-only view depends on which state is active.
            if self.state_view.mode == ViewMode::ActiveOnly {
                self.state_view.dirty = true;
            }
            self.status = format!("active state: {state}");
        }
    }

    /// The eyedropper. Samples the colour into the brush, and also opens the
    /// province that colour belongs to: it is selected, so its name, state and
    /// everything else show in the details panel at once, and its state becomes
    /// the active one, all without painting anything.
    fn pick_at(&mut self, point: egui::Pos2) {
        let Some(raster) = &self.raster else { return };
        if point.x < 0.0 || point.y < 0.0 {
            return;
        }
        let (x, y) = (point.x as u32, point.y as u32);
        if x >= raster.width() || y >= raster.height() {
            return;
        }
        let rgb = raster.get_pixel(x, y).0;
        self.set_brush(rgb);
        // A colour with no province, pure black included, shows nothing rather
        // than leaving the last province up as if it were this one.
        self.selected = if rgb == ERASE_COLOR {
            None
        } else {
            self.content.find(&content::rgb_to_hex(rgb))
        };
        if let Some(index) = self.selected {
            // The details are on the Provinces tab, wherever the panel was.
            self.mode = PanelMode::Provinces;
            self.adopt_state_of(index);
        }
    }

    /// Ends a click or drag of the Set state tool: its changes become one undo step.
    fn finish_state_batch(&mut self) {
        let batch = std::mem::take(&mut self.state_batch);
        if batch.is_empty() {
            return;
        }
        self.status = format!(
            "put {} province{} in {}",
            batch.len(),
            if batch.len() == 1 { "" } else { "s" },
            self.state_view.active
        );
        self.state_view.push_undo(batch);
    }

    fn undo_state_change(&mut self) {
        let Some(batch) = self.state_view.undo.pop() else {
            return;
        };
        for (index, old) in batch.iter().rev() {
            if let Some(province) = self.content.provinces.get_mut(*index) {
                province.state = old.clone();
            }
        }
        if batch.len() > 25 {
            self.state_view.dirty = true;
        } else {
            for (index, _) in &batch {
                self.refresh_state_overlay(*index);
            }
        }
        self.unsaved = true;
        self.status = format!("undid a state change to {} provinces", batch.len());
    }

    fn to_image_space(&self, canvas_rect: egui::Rect, screen: egui::Pos2) -> egui::Pos2 {
        egui::pos2(
            self.pan.x + (screen.x - canvas_rect.min.x) / self.zoom,
            self.pan.y + (screen.y - canvas_rect.min.y) / self.zoom,
        )
    }
}

impl eframe::App for EditorApp {
    fn ui(&mut self, root: &mut egui::Ui, _frame: &mut eframe::Frame) {
        // Panels attach to the surrounding `Ui` in this egui version rather
        // than to the `Context` directly, and must be added in this order:
        // top/bottom/side panels first, `CentralPanel` last, or a panel
        // added after it would try to claim space from what it already took.
        let ctx = root.ctx().clone();

        // Global undo/redo shortcuts, skipped while a text field has focus so
        // they don't fight a `TextEdit`'s own Ctrl+Z history while renaming a
        // province or typing a hex code.
        if ctx.memory(|memory| memory.focused().is_none()) {
            let (undo, redo) = ctx.input(|input| {
                (
                    input.modifiers.ctrl && input.key_pressed(egui::Key::Z),
                    input.modifiers.ctrl && input.key_pressed(egui::Key::Y),
                )
            });
            if undo {
                self.undo();
            }
            if redo {
                self.redo();
            }
        }

        egui::Panel::top("menu").exact_size(48.0).show(root, |ui| {
            ui.horizontal(|ui| {
                if ui.button("Open assets/map folder…").clicked()
                    && let Some(dir) = rfd::FileDialog::new().pick_folder()
                {
                    self.open(&ctx, dir);
                }
                let save_enabled = self.map_dir.is_some();
                if ui
                    .add_enabled(save_enabled, egui::Button::new("💾 Save all"))
                    .clicked()
                {
                    self.save();
                }
                if self.unsaved {
                    ui.colored_label(egui::Color32::from_rgb(230, 170, 60), "unsaved changes");
                }
                ui.separator();
                ui.label(&self.status);
            });
        });

        egui::Panel::left("tools")
            .default_size(260.0)
            .show(root, |ui| self.tools_panel(&ctx, ui));

        egui::Panel::right("details")
            .default_size(360.0)
            .min_size(300.0)
            .show(root, |ui| self.details_panel(ui));

        egui::CentralPanel::default().show(root, |ui| self.canvas(ui));
    }
}

impl EditorApp {
    fn tools_panel(&mut self, ctx: &egui::Context, ui: &mut egui::Ui) {
        ui.heading("Tool");
        ui.horizontal_wrapped(|ui| {
            for (tool, label) in [
                (Tool::Paint, "🖌 Paint"),
                (Tool::Erase, "🧹 Erase"),
                (Tool::PickColor, "💧 Pick colour"),
                (Tool::Fill, "🪣 Fill"),
                (Tool::SetState, "🏷 Set state"),
                (Tool::Select, "🖱 Select"),
            ] {
                if ui.selectable_label(self.tool == tool, label).clicked() {
                    self.tool = tool;
                    if tool == Tool::SetState {
                        // The tool is pointless without seeing the states.
                        self.state_view.enabled = true;
                    }
                }
            }
        });
        if self.tool == Tool::Fill {
            ui.horizontal(|ui| {
                ui.selectable_value(&mut self.fill_mode, FillMode::Connected, "Connected");
                ui.selectable_value(&mut self.fill_mode, FillMode::AllOfColor, "All of colour");
            });
        }

        ui.separator();
        ui.heading("Brush");
        ui.horizontal(|ui| {
            if ui.color_edit_button_srgb(&mut self.brush_rgb).changed() {
                self.brush_hex_input = content::rgb_to_hex(self.brush_rgb);
            }
            let response =
                ui.add(egui::TextEdit::singleline(&mut self.brush_hex_input).desired_width(70.0));
            if response.lost_focus() {
                match content::hex_to_rgb(&self.brush_hex_input) {
                    Some(rgb) => self.set_brush(rgb),
                    None => self.brush_hex_input = content::rgb_to_hex(self.brush_rgb),
                }
            }
        });

        match self
            .content
            .color_status(&content::rgb_to_hex(self.brush_rgb))
        {
            ColorStatus::Free => {
                ui.colored_label(
                    egui::Color32::from_rgb(90, 190, 110),
                    "● unused — safe to start a new province",
                );
            }
            ColorStatus::UsedBy(name) => {
                ui.colored_label(
                    egui::Color32::from_rgb(220, 100, 90),
                    format!("● already used by \"{name}\""),
                );
            }
        }

        if ui.button("🎲 New province colour").clicked() {
            let hex = self.content.random_unused_color();
            if let Some(rgb) = content::hex_to_rgb(&hex) {
                self.set_brush(rgb);
            }
        }

        ui.add(egui::Slider::new(&mut self.brush_radius, 0.5..=60.0).text("brush size (px)"));

        ui.separator();
        ui.heading("Edit");
        ui.horizontal(|ui| {
            if ui
                .add_enabled(
                    !self.undo_stack.is_empty(),
                    egui::Button::new("↩ Undo (Ctrl+Z)"),
                )
                .clicked()
            {
                self.undo();
            }
            if ui
                .add_enabled(
                    !self.redo_stack.is_empty(),
                    egui::Button::new("↪ Redo (Ctrl+Y)"),
                )
                .clicked()
            {
                self.redo();
            }
        });

        ui.separator();
        ui.heading("Base map");
        ui.label("A layer to trace against, under the province raster.");
        ui.horizontal_wrapped(|ui| {
            for (kind, label) in [
                (BaseMapKind::None, "Off"),
                (BaseMapKind::Countries, "Countries"),
                (BaseMapKind::StateBoundaries, "State boundaries"),
                (BaseMapKind::Satellite, "Satellite"),
                (BaseMapKind::Labelled, "Labelled map"),
                (BaseMapKind::Relief, "Terrain"),
                (BaseMapKind::Topographic, "Topographic"),
                (BaseMapKind::Custom, "Custom image"),
            ] {
                if ui
                    .selectable_label(self.base_maps.active == kind, label)
                    .clicked()
                {
                    self.base_maps.active = kind;
                }
            }
        });

        match self.base_maps.active {
            BaseMapKind::None => {}
            BaseMapKind::Countries => {
                if let (Some(dir), Some(raster)) = (&self.map_dir, &self.raster) {
                    let (width, height) = (raster.width(), raster.height());
                    self.base_maps.ensure_countries(ctx, dir, width, height);
                }
                if let Some(layer) = &mut self.base_maps.countries {
                    ui.add(egui::Slider::new(&mut layer.opacity, 0.0..=1.0).text("opacity"));
                } else if let Some(error) = self.base_maps.countries_error.clone() {
                    ui.colored_label(egui::Color32::from_rgb(220, 100, 90), error);
                    if ui.button("Retry").clicked() {
                        self.base_maps.countries_error = None;
                    }
                } else {
                    ui.label("Open a map folder first.");
                }
            }
            BaseMapKind::StateBoundaries => {
                let rebuild_clicked = ui.button("↻ Rebuild from current map").clicked();
                // Builds itself the first time this is selected, the same as
                // Countries does, so switching to it actually shows
                // something instead of an empty layer until the button is
                // noticed and pressed.
                if (rebuild_clicked || self.base_maps.state_boundaries.is_none())
                    && let Some(raster) = &self.raster
                {
                    self.base_maps
                        .rebuild_state_boundaries(ctx, &self.content, raster);
                }
                if let Some(layer) = &mut self.base_maps.state_boundaries {
                    ui.add(egui::Slider::new(&mut layer.opacity, 0.0..=1.0).text("opacity"));
                } else {
                    ui.label("Open a map folder first.");
                }
                ui.label(
                    "Traces where a province's state differs from its \
                     neighbour's. Rebuild again after repainting or \
                     reassigning states — it does not update on its own.",
                );
            }
            BaseMapKind::Satellite
            | BaseMapKind::Labelled
            | BaseMapKind::Relief
            | BaseMapKind::Topographic => {
                let source = self
                    .base_maps
                    .active
                    .tile_source()
                    .unwrap_or(TileSource::Satellite);
                ui.add(
                    egui::Slider::new(&mut self.base_maps.tile_opacity, 0.0..=1.0).text("opacity"),
                );
                ui.colored_label(
                    egui::Color32::from_rgb(220, 170, 60),
                    "Needs an internet connection — tiles are fetched live as you pan and zoom.",
                );
                ui.label(format!("Map data: {}", source.attribution()));
                if ui.button("Clear tile cache").clicked() {
                    self.base_maps.tiles.clear();
                }
            }
            BaseMapKind::Custom => {
                if ui.button("Load custom image…").clicked()
                    && let Some(path) = rfd::FileDialog::new().pick_file()
                    && let Err(error) = self.base_maps.load_custom(ctx, &path)
                {
                    self.status = format!("could not load {}: {error}", path.display());
                }
                if let Some(layer) = &mut self.base_maps.custom {
                    ui.add(egui::Slider::new(&mut layer.opacity, 0.0..=1.0).text("opacity"));
                    ui.add(
                        egui::Slider::new(&mut self.base_maps.custom_scale, 0.1..=4.0)
                            .text("scale"),
                    );
                    ui.horizontal(|ui| {
                        ui.label("offset");
                        ui.add(
                            egui::DragValue::new(&mut self.base_maps.custom_offset.x).prefix("x "),
                        );
                        ui.add(
                            egui::DragValue::new(&mut self.base_maps.custom_offset.y).prefix("y "),
                        );
                    });
                    if ui.button("Remove custom image").clicked() {
                        self.base_maps.custom = None;
                    }
                } else {
                    ui.label("An arbitrary image to trace against — never saved.");
                }
            }
        }

        self.states_panel(ui);
        self.peoples.panel(ui);
        self.guides_panel(ui);

        ui.separator();
        ui.label(match self.tool {
            Tool::Paint => {
                "Left-drag or click: paint · Right-drag: pan · Scroll: zoom\n\
                 A province's hex is its identity — paint a colour nobody\n\
                 else has and it becomes a brand new province."
            }
            Tool::Erase => {
                "Left-drag or click: erase back to unpainted (ocean) · \
                 Right-drag: pan · Scroll: zoom"
            }
            Tool::PickColor => {
                "Left-drag or click: sample the brush colour off the map, and \
                 open that province in the details panel."
            }
            Tool::Fill => match self.fill_mode {
                FillMode::Connected => {
                    "Click: fill the connected area under the cursor with the brush \
                     colour. Fill with black to erase an area."
                }
                FillMode::AllOfColor => {
                    "Click: replace every pixel on the map that has the clicked \
                     pixel's colour, connected or not, with the brush colour. \
                     Merges a province into another, or recolours it."
                }
            },
            Tool::SetState => {
                "Click or drag: put every province you touch in the active state \
                 (choose it under States). Ctrl+click: take the active state from \
                 the province under the cursor."
            }
            Tool::Select => "Click: select the province under the cursor.",
        });
        ui.label("Ctrl+Z: undo · Ctrl+Y: redo");
    }

    fn details_panel(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            for (mode, label) in [
                (PanelMode::Provinces, "Provinces"),
                (PanelMode::States, "States"),
                (PanelMode::Regions, "Regions"),
                (PanelMode::Subprovinces, "Sub-provinces"),
            ] {
                if ui.selectable_label(self.mode == mode, label).clicked() {
                    self.mode = mode;
                }
            }
        });
        ui.separator();
        match self.mode {
            PanelMode::Provinces => self.provinces_tab(ui),
            PanelMode::States => self.states_tab(ui),
            PanelMode::Regions => self.regions_tab(ui),
            PanelMode::Subprovinces => self.subprovinces_tab(ui),
        }
    }

    fn provinces_tab(&mut self, ui: &mut egui::Ui) {
        ui.heading("Provinces");
        ui.add(egui::TextEdit::singleline(&mut self.search).hint_text("search name or hex…"));

        let query = self.search.to_ascii_lowercase();
        let matches: Vec<usize> = self
            .content
            .provinces
            .iter()
            .enumerate()
            .filter(|(_, province)| {
                query.is_empty()
                    || province.name.to_ascii_lowercase().contains(&query)
                    || province.hex.to_ascii_lowercase().contains(&query)
            })
            .map(|(index, _)| index)
            .take(200)
            .collect();
        let total = self.content.provinces.len();
        ui.label(format!(
            "showing {} of {total} (type to narrow it down)",
            matches.len()
        ));

        egui::ScrollArea::vertical()
            .max_height(220.0)
            .show(ui, |ui| {
                for index in matches {
                    let province = &self.content.provinces[index];
                    let label = format!("{}  #{}", province.name, province.hex);
                    if ui
                        .selectable_label(self.selected == Some(index), label)
                        .clicked()
                    {
                        self.selected = Some(index);
                    }
                }
            });

        ui.separator();

        let Some(index) = self.selected else {
            ui.label("Select a province from the list, or click one on the map.");
            return;
        };
        if self.content.provinces.get(index).is_none() {
            self.selected = None;
            return;
        }

        // Indexed fresh for each widget rather than held as one `&mut
        // Province` across the whole panel: the state-validity check below
        // needs an immutable borrow of `self.content` interleaved with
        // mutable edits, which a single long-lived reference can't satisfy.
        let hex = self.content.provinces[index].hex.clone();
        ui.horizontal(|ui| {
            let (r, g, b) = (
                u8::from_str_radix(&hex[0..2], 16).unwrap_or(0),
                u8::from_str_radix(&hex[2..4], 16).unwrap_or(0),
                u8::from_str_radix(&hex[4..6], 16).unwrap_or(0),
            );
            let (rect, _) = ui.allocate_exact_size(egui::vec2(24.0, 24.0), egui::Sense::hover());
            ui.painter()
                .rect_filled(rect, 2.0, egui::Color32::from_rgb(r, g, b));
            ui.label(format!("#{hex}"));
        });

        ui.add(
            egui::TextEdit::singleline(&mut self.content.provinces[index].name).hint_text("name"),
        );

        ui.horizontal(|ui| {
            ui.label("state key:");
            ui.add(
                egui::TextEdit::singleline(&mut self.content.provinces[index].state)
                    .desired_width(160.0),
            );
        });
        let state_key = self.content.provinces[index].state.clone();
        let mut pick_state = None;
        if state_key.is_empty() {
            ui.colored_label(egui::Color32::GRAY, "no state assigned yet");
        } else if let Some(state_index) = self.content.find_state(&state_key) {
            ui.horizontal(|ui| {
                ui.colored_label(egui::Color32::from_rgb(90, 190, 110), "✓ known state");
                if ui.small_button("edit state →").clicked() {
                    self.mode = PanelMode::States;
                    self.selected_state = Some(state_index);
                }
            });
        } else {
            ui.colored_label(
                egui::Color32::from_rgb(220, 170, 60),
                "not in states.csv yet — will need adding there too",
            );
            let query = state_key.to_ascii_lowercase();
            let suggestions: Vec<(String, String)> = self
                .content
                .states
                .iter()
                .filter(|state| {
                    state.key.to_ascii_lowercase().contains(&query)
                        || state.name.to_ascii_lowercase().contains(&query)
                })
                .take(8)
                .map(|state| (state.key.clone(), state.name.clone()))
                .collect();
            if !suggestions.is_empty() {
                ui.label("did you mean:");
                ui.horizontal_wrapped(|ui| {
                    for (key, name) in suggestions {
                        if ui.small_button(format!("{name} ({key})")).clicked() {
                            pick_state = Some(key);
                        }
                    }
                });
            }
        }
        if let Some(key) = pick_state {
            self.content.provinces[index].state = key;
        }
        if let Some(capital) = self.content.state_capitals.get(&state_key) {
            ui.label(format!("state capital: {capital}"));
        }

        ui.checkbox(&mut self.content.provinces[index].water, "water province");

        ui.horizontal(|ui| {
            ui.label("population 1836:");
            ui.add(egui::DragValue::new(
                &mut self.content.provinces[index].pop_1836,
            ));
        });
        ui.horizontal(|ui| {
            ui.label("population 2016:");
            ui.add(egui::DragValue::new(
                &mut self.content.provinces[index].pop_2016,
            ));
        });

        ui.separator();
        ui.label(egui::RichText::new("Endowment").strong());
        ui.horizontal(|ui| {
            ui.label("land:");
            ui.add(egui::DragValue::new(
                &mut self.content.provinces[index].land,
            ));
            ui.label("coast (km):");
            ui.add(egui::DragValue::new(
                &mut self.content.provinces[index].coast_km,
            ));
        });
        ui.horizontal(|ui| {
            ui.label("marine:");
            ui.add(egui::DragValue::new(
                &mut self.content.provinces[index].marine,
            ));
            ui.label("wilderness:");
            ui.add(egui::DragValue::new(
                &mut self.content.provinces[index].wilderness,
            ));
        });

        ui.separator();
        ui.label(egui::RichText::new("Peoples (province_cultures.csv)").strong());
        ui.label(
            "Shares are relative weights: 500 and 500, or 2 and 1, mean the same \
             thing. Nothing here means the placeholder culture. Each year is its \
             own set of peoples.",
        );
        ui.horizontal(|ui| {
            ui.label("year:");
            for year in PEOPLE_YEARS {
                ui.selectable_value(&mut self.people_year, year, year.to_string());
            }
        });
        let year = self.people_year;
        // Rows of every year live in one list; only this year's are shown, and
        // `rows` maps what is on screen back to its place in that list.
        let rows: Vec<usize> = self.content.provinces[index]
            .peoples
            .iter()
            .enumerate()
            .filter(|(_, people)| people.year == year)
            .map(|(row, _)| row)
            .collect();
        let total_share: f32 = rows
            .iter()
            .map(|&row| self.content.provinces[index].peoples[row].share.max(0.0))
            .sum();
        let known: Vec<(bool, Option<String>)> = rows
            .iter()
            .map(|&row| {
                let culture = &self.content.provinces[index].peoples[row].culture;
                let name = self
                    .content
                    .cultures
                    .iter()
                    .find(|info| &info.key == culture)
                    .map(|info| info.name.clone());
                (self.content.is_known_culture(culture), name)
            })
            .collect();
        let mut remove_people = None;
        for (&row, (is_known, name)) in rows.iter().zip(known.iter()) {
            ui.horizontal(|ui| {
                let people = &mut self.content.provinces[index].peoples[row];
                ui.add(egui::TextEdit::singleline(&mut people.culture).desired_width(110.0));
                ui.add(
                    egui::DragValue::new(&mut people.share)
                        .speed(0.01)
                        .range(0.0..=1_000_000.0),
                );
                if total_share > 0.0 {
                    ui.label(format!(
                        "{:.0}%",
                        people.share.max(0.0) / total_share * 100.0
                    ));
                }
                if *is_known {
                    if let Some(name) = name {
                        ui.colored_label(egui::Color32::from_rgb(90, 190, 110), name);
                    }
                } else {
                    ui.colored_label(egui::Color32::from_rgb(220, 170, 60), "unknown culture");
                }
                if ui.small_button("✕").clicked() {
                    remove_people = Some(row);
                }
            });
        }
        if let Some(row) = remove_people {
            self.content.provinces[index].peoples.remove(row);
        }

        ui.horizontal(|ui| {
            ui.add(
                egui::TextEdit::singleline(&mut self.new_people_culture)
                    .hint_text("culture key")
                    .desired_width(110.0),
            );
            ui.add(
                egui::DragValue::new(&mut self.new_people_share)
                    .speed(0.01)
                    .range(0.0..=1_000_000.0),
            );
            let culture = self.new_people_culture.trim().to_owned();
            if ui
                .add_enabled(!culture.is_empty(), egui::Button::new("+ add people"))
                .clicked()
            {
                self.content.provinces[index]
                    .peoples
                    .push(content::PeopleShare {
                        year,
                        culture,
                        share: self.new_people_share,
                    });
                self.new_people_culture.clear();
            }
        });
        let typed_culture = self.new_people_culture.trim().to_ascii_lowercase();
        if !typed_culture.is_empty() && !self.content.is_known_culture(&typed_culture) {
            let suggestions: Vec<(String, String)> = self
                .content
                .cultures
                .iter()
                .filter(|culture| {
                    culture.key.to_ascii_lowercase().contains(&typed_culture)
                        || culture.name.to_ascii_lowercase().contains(&typed_culture)
                })
                .take(8)
                .map(|culture| (culture.key.clone(), culture.name.clone()))
                .collect();
            if !suggestions.is_empty() {
                ui.horizontal_wrapped(|ui| {
                    for (key, name) in suggestions {
                        if ui.small_button(format!("{name} ({key})")).clicked() {
                            self.new_people_culture = key;
                        }
                    }
                });
            }
        }

        ui.separator();
        ui.label(egui::RichText::new("Farming (province_farming.csv)").strong());
        ui.horizontal(|ui| {
            ui.label("climate:");
            ui.add(
                egui::TextEdit::singleline(&mut self.content.provinces[index].climate)
                    .desired_width(60.0),
            );
        });
        let climate_key = self.content.provinces[index].climate.clone();
        if climate_key.is_empty() {
            ui.colored_label(
                egui::Color32::GRAY,
                "no climate set — arable land and crops default to nothing",
            );
        } else if self.content.is_known_climate(&climate_key) {
            ui.colored_label(egui::Color32::from_rgb(90, 190, 110), "✓ known climate");
            if let Some(climate) = self.content.climate(&climate_key).cloned()
                && ui
                    .button(format!("↓ fill crops from {climate_key} defaults"))
                    .clicked()
            {
                let province = &mut self.content.provinces[index];
                province.arable = climate.arable;
                province.crops = climate.crops.clone();
                province.pastures = climate.pastures.clone();
                province.game = climate.game.clone();
            }
        } else {
            ui.colored_label(
                egui::Color32::from_rgb(220, 170, 60),
                "not a recognised Köppen code",
            );
            let query = climate_key.to_ascii_lowercase();
            let suggestions: Vec<(String, String)> = self
                .content
                .climates
                .iter()
                .filter(|climate| {
                    climate.key.to_ascii_lowercase().contains(&query)
                        || climate.name.to_ascii_lowercase().contains(&query)
                })
                .take(8)
                .map(|climate| (climate.key.clone(), climate.name.clone()))
                .collect();
            if !suggestions.is_empty() {
                ui.horizontal_wrapped(|ui| {
                    for (key, name) in suggestions {
                        if ui.small_button(format!("{key} — {name}")).clicked() {
                            self.content.provinces[index].climate = key;
                        }
                    }
                });
            }
        }

        ui.horizontal(|ui| {
            ui.label("arable:");
            ui.add(egui::Slider::new(
                &mut self.content.provinces[index].arable,
                0.0..=1.0,
            ));
        });
        ui.add(
            egui::TextEdit::multiline(&mut self.content.provinces[index].crops)
                .hint_text("crops (space-separated good keys)")
                .desired_rows(2),
        );
        ui.add(
            egui::TextEdit::multiline(&mut self.content.provinces[index].pastures)
                .hint_text("pastures")
                .desired_rows(1),
        );
        ui.add(
            egui::TextEdit::multiline(&mut self.content.provinces[index].game)
                .hint_text("game")
                .desired_rows(1),
        );

        ui.separator();
        ui.label(egui::RichText::new("Deposits").strong());
        let mut remove_deposit = None;
        for (deposit_index, deposit) in self.content.provinces[index].deposits.iter().enumerate() {
            ui.horizontal(|ui| {
                let mut text = format!("{} × {}", deposit.size, deposit.good);
                if !deposit.access.is_empty() {
                    text.push_str(&format!(" ({})", deposit.access));
                }
                let label = ui.label(text);
                if !deposit.note.is_empty() {
                    label.on_hover_text(&deposit.note);
                }
                if !self.content.is_known_good(&deposit.good) {
                    ui.colored_label(egui::Color32::from_rgb(220, 170, 60), "unknown good");
                }
                if ui.small_button("✕").clicked() {
                    remove_deposit = Some(deposit_index);
                }
            });
        }
        if let Some(remove_index) = remove_deposit {
            self.content.provinces[index].deposits.remove(remove_index);
        }

        ui.horizontal(|ui| {
            ui.add(
                egui::TextEdit::singleline(&mut self.new_deposit_good)
                    .hint_text("good key")
                    .desired_width(110.0),
            );
            ui.add(egui::DragValue::new(&mut self.new_deposit_size).range(1..=999));
            let good = self.new_deposit_good.trim().to_owned();
            if ui
                .add_enabled(!good.is_empty(), egui::Button::new("+ add deposit"))
                .clicked()
            {
                self.content.provinces[index]
                    .deposits
                    .push(content::Deposit {
                        good,
                        size: self.new_deposit_size,
                        access: String::new(),
                        note: String::new(),
                    });
                self.new_deposit_good.clear();
            }
        });
        let typed_good = self.new_deposit_good.trim().to_owned();
        if !typed_good.is_empty() && !self.content.is_known_good(&typed_good) {
            let query = typed_good.to_ascii_lowercase();
            let suggestions: Vec<(String, String)> = self
                .content
                .goods
                .iter()
                .filter(|good| {
                    good.key.to_ascii_lowercase().contains(&query)
                        || good.name.to_ascii_lowercase().contains(&query)
                })
                .take(8)
                .map(|good| (good.key.clone(), good.name.clone()))
                .collect();
            if !suggestions.is_empty() {
                ui.horizontal_wrapped(|ui| {
                    for (key, name) in suggestions {
                        if ui.small_button(format!("{name} ({key})")).clicked() {
                            self.new_deposit_good = key;
                        }
                    }
                });
            }
        }
    }

    fn states_tab(&mut self, ui: &mut egui::Ui) {
        ui.heading("States");
        ui.add(egui::TextEdit::singleline(&mut self.state_search).hint_text("search key or name…"));

        let query = self.state_search.to_ascii_lowercase();
        let matches: Vec<usize> = self
            .content
            .states
            .iter()
            .enumerate()
            .filter(|(_, state)| {
                query.is_empty()
                    || state.key.to_ascii_lowercase().contains(&query)
                    || state.name.to_ascii_lowercase().contains(&query)
            })
            .map(|(index, _)| index)
            .take(200)
            .collect();
        let total = self.content.states.len();
        ui.label(format!("showing {} of {total}", matches.len()));

        egui::ScrollArea::vertical()
            .max_height(160.0)
            .show(ui, |ui| {
                for index in matches {
                    let state = &self.content.states[index];
                    let label = state_label(&state.name, &state.key);
                    if ui
                        .selectable_label(self.selected_state == Some(index), label)
                        .clicked()
                    {
                        self.selected_state = Some(index);
                    }
                }
            });

        ui.horizontal(|ui| {
            ui.add(
                egui::TextEdit::singleline(&mut self.new_state_key)
                    .hint_text("new state key")
                    .desired_width(160.0),
            );
            if ui
                .add_enabled(
                    !self.new_state_key.trim().is_empty(),
                    egui::Button::new("+ new state"),
                )
                .clicked()
            {
                let key = self.new_state_key.trim().to_owned();
                let index = self.content.get_or_create_state(&key);
                self.selected_state = Some(index);
                self.new_state_key.clear();
            }
        });

        ui.separator();

        let Some(index) = self.selected_state else {
            ui.label("Select a state from the list, or jump to one from a province.");
            return;
        };
        if self.content.states.get(index).is_none() {
            self.selected_state = None;
            return;
        }

        ui.label(egui::RichText::new(&self.content.states[index].key).monospace());
        ui.add(egui::TextEdit::singleline(&mut self.content.states[index].name).hint_text("name"));

        ui.horizontal(|ui| {
            ui.label("region:");
            ui.add(
                egui::TextEdit::singleline(&mut self.content.states[index].region)
                    .desired_width(140.0),
            );
        });
        let region_key = self.content.states[index].region.clone();
        let mut pick_region = None;
        if region_key.is_empty() {
            ui.colored_label(egui::Color32::GRAY, "no region assigned yet");
        } else if self.content.is_known_region(&region_key) {
            ui.colored_label(egui::Color32::from_rgb(90, 190, 110), "✓ known region");
        } else {
            ui.colored_label(
                egui::Color32::from_rgb(220, 170, 60),
                "not in regions.csv yet",
            );
            let query = region_key.to_ascii_lowercase();
            let suggestions: Vec<(String, String)> = self
                .content
                .regions
                .iter()
                .filter(|region| {
                    region.key.to_ascii_lowercase().contains(&query)
                        || region.name.to_ascii_lowercase().contains(&query)
                })
                .take(8)
                .map(|region| (region.key.clone(), region.name.clone()))
                .collect();
            if !suggestions.is_empty() {
                ui.label("did you mean:");
                ui.horizontal_wrapped(|ui| {
                    for (key, name) in suggestions {
                        if ui.small_button(format!("{name} ({key})")).clicked() {
                            pick_region = Some(key);
                        }
                    }
                });
            }
        }
        if let Some(key) = pick_region {
            self.content.states[index].region = key;
        }

        ui.horizontal(|ui| {
            ui.label("country tag:");
            ui.add(
                egui::TextEdit::singleline(&mut self.content.states[index].country)
                    .desired_width(60.0),
            );
        });

        if let Some(capital) = self
            .content
            .state_capitals
            .get(&self.content.states[index].key)
        {
            ui.label(format!("capital: {capital}"));
        }

        ui.separator();
        ui.label(egui::RichText::new("Member provinces").strong());
        let state_key = self.content.states[index].key.clone();
        let members: Vec<usize> = self
            .content
            .provinces
            .iter()
            .enumerate()
            .filter(|(_, province)| province.state == state_key)
            .map(|(province_index, _)| province_index)
            .collect();
        ui.label(format!("{} provinces", members.len()));
        egui::ScrollArea::vertical()
            .max_height(140.0)
            .show(ui, |ui| {
                for province_index in members {
                    let province = &self.content.provinces[province_index];
                    let label = format!("{}  #{}", province.name, province.hex);
                    if ui.small_button(label).clicked() {
                        self.mode = PanelMode::Provinces;
                        self.selected = Some(province_index);
                    }
                }
            });
    }

    fn regions_tab(&mut self, ui: &mut egui::Ui) {
        ui.heading("Regions");
        ui.add(
            egui::TextEdit::singleline(&mut self.region_search).hint_text("search key or name…"),
        );

        let query = self.region_search.to_ascii_lowercase();
        let matches: Vec<usize> = self
            .content
            .regions
            .iter()
            .enumerate()
            .filter(|(_, region)| {
                query.is_empty()
                    || region.key.to_ascii_lowercase().contains(&query)
                    || region.name.to_ascii_lowercase().contains(&query)
            })
            .map(|(index, _)| index)
            .take(200)
            .collect();
        let total = self.content.regions.len();
        ui.label(format!("showing {} of {total}", matches.len()));

        egui::ScrollArea::vertical()
            .max_height(200.0)
            .show(ui, |ui| {
                for index in matches {
                    let region = &self.content.regions[index];
                    let label = state_label(&region.name, &region.key);
                    if ui
                        .selectable_label(self.selected_region == Some(index), label)
                        .clicked()
                    {
                        self.selected_region = Some(index);
                    }
                }
            });

        ui.horizontal(|ui| {
            ui.add(
                egui::TextEdit::singleline(&mut self.new_region_key)
                    .hint_text("new region key")
                    .desired_width(160.0),
            );
            if ui
                .add_enabled(
                    !self.new_region_key.trim().is_empty(),
                    egui::Button::new("+ new region"),
                )
                .clicked()
            {
                let key = self.new_region_key.trim().to_owned();
                let index = self.content.get_or_create_region(&key);
                self.selected_region = Some(index);
                self.new_region_key.clear();
            }
        });

        ui.separator();

        let Some(index) = self.selected_region else {
            ui.label("Select a region from the list.");
            return;
        };
        if self.content.regions.get(index).is_none() {
            self.selected_region = None;
            return;
        }

        ui.label(egui::RichText::new(&self.content.regions[index].key).monospace());
        ui.add(egui::TextEdit::singleline(&mut self.content.regions[index].name).hint_text("name"));

        ui.label("continent:");
        let current = self.content.regions[index].continent.clone();
        let selected_text = content::CONTINENTS
            .iter()
            .find(|(key, _)| *key == current)
            .map(|(_, name)| (*name).to_owned())
            .unwrap_or_else(|| {
                if current.is_empty() {
                    "(none)".to_owned()
                } else {
                    format!("{current} (unrecognised)")
                }
            });
        egui::ComboBox::from_id_salt("region-continent")
            .selected_text(selected_text)
            .show_ui(ui, |ui| {
                for (key, name) in content::CONTINENTS {
                    if ui.selectable_label(current == *key, *name).clicked() {
                        self.content.regions[index].continent = (*key).to_owned();
                    }
                }
            });

        ui.separator();
        ui.label(egui::RichText::new("Member states").strong());
        let region_key = self.content.regions[index].key.clone();
        let members: Vec<usize> = self
            .content
            .states
            .iter()
            .enumerate()
            .filter(|(_, state)| state.region == region_key)
            .map(|(state_index, _)| state_index)
            .collect();
        ui.label(format!("{} states", members.len()));
        egui::ScrollArea::vertical()
            .max_height(160.0)
            .show(ui, |ui| {
                for state_index in members {
                    let state = &self.content.states[state_index];
                    let label = state_label(&state.name, &state.key);
                    if ui.small_button(label).clicked() {
                        self.mode = PanelMode::States;
                        self.selected_state = Some(state_index);
                    }
                }
            });
    }

    /// Draws whichever Esri tiles cover the current view, each stretched
    /// into its own quad.
    ///
    /// A Web Mercator tile's fixed x/y edges land on an axis-aligned
    /// longitude/latitude rectangle (Mercator's x is a function of longitude
    /// alone and its y of latitude alone), and this editor's own projection
    /// is plain equirectangular — longitude and latitude directly as pixel
    /// coordinates — so that rectangle is axis-aligned on this canvas too.
    /// Each tile is therefore exactly one more `painter.image` call with its
    /// own rect, the same primitive every other base map layer already uses
    /// for the whole world at once.
    fn draw_tile_layer(
        &self,
        ctx: &egui::Context,
        painter: &egui::Painter,
        canvas_rect: egui::Rect,
        source: TileSource,
    ) {
        let Some(raster) = &self.raster else { return };
        let (width, height) = (raster.width() as f64, raster.height() as f64);

        // The visible corners, in image pixels, then in longitude/latitude.
        let top_left = self.to_image_space(canvas_rect, canvas_rect.min);
        let bottom_right = self.to_image_space(canvas_rect, canvas_rect.max);
        let to_lonlat = |point: egui::Pos2| -> (f64, f64) {
            let lon = (point.x as f64 / width * 360.0 - 180.0).clamp(-180.0, 180.0);
            let lat = (90.0 - point.y as f64 / height * 180.0).clamp(-85.0511, 85.0511);
            (lon, lat)
        };
        let (lon_min, lat_max) = to_lonlat(top_left);
        let (lon_max, lat_min) = to_lonlat(bottom_right);

        // A zoom level whose tiles are about as fine as the screen already
        // is, so panning and zooming asks for more detail exactly when the
        // view can actually show it.
        let pixels_per_degree = self.zoom as f64 * (width / 360.0);
        let z = tiles::zoom_for_pixels_per_degree(pixels_per_degree);

        let (x_min, y_min) = tiles::tile_at(z, lon_min, lat_max);
        let (x_max, y_max) = tiles::tile_at(z, lon_max, lat_min);

        let tint = egui::Color32::from_white_alpha((self.base_maps.tile_opacity * 255.0) as u8);
        let screen_origin = canvas_rect.min - self.pan * self.zoom;
        let to_screen = |lon: f64, lat: f64| -> egui::Pos2 {
            let image_x = ((lon + 180.0) / 360.0 * width) as f32;
            let image_y = ((90.0 - lat) / 180.0 * height) as f32;
            screen_origin + egui::vec2(image_x, image_y) * self.zoom
        };

        for tile_y in y_min..=y_max {
            for tile_x in x_min..=x_max {
                let Some(texture) = self.base_maps.tiles.get(ctx, source, z, tile_x, tile_y) else {
                    continue;
                };
                let (lon0, lat0) = tiles::tile_corner(z, tile_x, tile_y);
                let (lon1, lat1) = tiles::tile_corner(z, tile_x + 1, tile_y + 1);
                let tile_rect =
                    egui::Rect::from_min_max(to_screen(lon0, lat0), to_screen(lon1, lat1));
                painter.image(
                    texture.id(),
                    tile_rect,
                    egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                    tint,
                );
            }
        }

        painter.text(
            canvas_rect.left_bottom() + egui::vec2(6.0, -6.0),
            egui::Align2::LEFT_BOTTOM,
            source.attribution(),
            egui::FontId::proportional(11.0),
            egui::Color32::from_white_alpha(220),
        );
    }

    fn canvas(&mut self, ui: &mut egui::Ui) {
        let Some(texture) = &self.texture else {
            ui.centered_and_justified(|ui| {
                ui.label("Open the assets/map folder to start editing.");
            });
            return;
        };

        let ctx = ui.ctx().clone();
        let canvas_rect = ui.available_rect_before_wrap();
        let response = ui.allocate_rect(canvas_rect, egui::Sense::click_and_drag());
        let painter = ui.painter_at(canvas_rect);

        let image_size = texture.size_vec2();
        let screen_origin = canvas_rect.min - self.pan * self.zoom;
        let image_rect = egui::Rect::from_min_size(screen_origin, image_size * self.zoom);
        painter.image(
            texture.id(),
            image_rect,
            egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
            egui::Color32::WHITE,
        );

        match self.base_maps.active {
            BaseMapKind::Satellite
            | BaseMapKind::Labelled
            | BaseMapKind::Relief
            | BaseMapKind::Topographic => {
                if let Some(source) = self.base_maps.active.tile_source() {
                    self.draw_tile_layer(&ctx, &painter, canvas_rect, source)
                }
            }
            _ => {
                if let Some(layer) = self.base_maps.active_layer() {
                    // Countries and state boundaries are rasterised at the
                    // province raster's own size, so they share its
                    // footprint exactly; only a Custom image gets its own
                    // offset and scale, since an arbitrary reference image
                    // is not guaranteed to already be aligned.
                    let (offset, scale) = if self.base_maps.active == BaseMapKind::Custom {
                        (self.base_maps.custom_offset, self.base_maps.custom_scale)
                    } else {
                        (egui::Vec2::ZERO, 1.0)
                    };
                    let layer_rect = egui::Rect::from_min_size(
                        screen_origin + offset * self.zoom,
                        image_size * self.zoom * scale,
                    );
                    painter.image(
                        layer.texture.id(),
                        layer_rect,
                        egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                        egui::Color32::from_white_alpha((layer.opacity * 255.0) as u8),
                    );
                }
            }
        }

        self.apply_guide_focus(canvas_rect, image_size);
        let screen_origin = canvas_rect.min - self.pan * self.zoom;

        // The state overlay sits over the base maps and under the guides.
        if self.state_view.enabled
            && let Some(raster) = &self.raster
        {
            let content = &self.content;
            self.state_view
                .sync(&ctx, raster, &content.provinces, &|key| {
                    content.find_state(key).is_some()
                });
            if let Some(overlay) = self.state_view.texture() {
                painter.image(
                    overlay.id(),
                    egui::Rect::from_min_size(screen_origin, image_size * self.zoom),
                    egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                    egui::Color32::from_white_alpha((self.state_view.opacity * 255.0) as u8),
                );
            }
        }
        // The sub-province layer sits over the states and under the guides, while it is the tab being worked.
        if self.mode == PanelMode::Subprovinces && self.subs.image.is_some() {
            let pending = self.subs.pending.take();
            self.subs.sync(&ctx, pending);
            if let Some(layer) = &self.subs.texture {
                painter.image(
                    layer.id(),
                    egui::Rect::from_min_size(screen_origin, image_size * self.zoom),
                    egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                    egui::Color32::from_white_alpha((self.subs.opacity * 255.0) as u8),
                );
            }
        }
        // The peoples dots sit under the guides, over everything else.
        let dot = self.peoples.paint(
            &ctx,
            &painter,
            &peoples::View {
                canvas: canvas_rect,
                screen_origin,
                image_size,
                zoom: self.zoom,
            },
            response.hover_pos(),
        );
        let over_guide =
            self.draw_guides(&painter, &response, canvas_rect, screen_origin, image_size);
        if !over_guide && let Some(description) = dot {
            response.clone().on_hover_text(description);
        }
        if self.state_view.enabled
            && !over_guide
            && let Some(pointer) = response.hover_pos()
            && let Some(index) = self.province_at(self.to_image_space(canvas_rect, pointer))
        {
            let province = &self.content.provinces[index];
            let state = match self.content.find_state(&province.state) {
                Some(state) => format!("{} ({})", self.content.states[state].name, province.state),
                None if province.state.is_empty() => "no state".to_owned(),
                None => format!("{} (not in states.csv)", province.state),
            };
            response
                .clone()
                .on_hover_text(format!("{}\n{state}", province.name));
        }

        // Scroll to zoom, keeping the point under the cursor fixed.
        let scroll = ui.input(|input| input.smooth_scroll_delta.y);
        if scroll != 0.0
            && let Some(pointer) = response.hover_pos()
        {
            let before = self.to_image_space(canvas_rect, pointer);
            self.zoom = (self.zoom * (1.0 + scroll * 0.001)).clamp(0.05, 32.0);
            let after = self.to_image_space(canvas_rect, pointer);
            self.pan += before - after;
        }

        if response.dragged_by(egui::PointerButton::Secondary) {
            self.pan -= response.drag_delta() / self.zoom;
        }

        if self.mode == PanelMode::Subprovinces {
            self.subprovince_tool(&response, canvas_rect);
            return;
        }

        match self.tool {
            // Paint and Erase both lay down a colour as the button is held —
            // Erase is exactly Paint with the colour fixed to `ERASE_COLOR` —
            // and a plain click with no drag still paints one dab, so a
            // single click is enough to fill in one stray pixel.
            Tool::Paint | Tool::Erase => {
                let color = if self.tool == Tool::Erase {
                    ERASE_COLOR
                } else {
                    self.brush_rgb
                };
                if (response.dragged_by(egui::PointerButton::Primary)
                    || response.clicked_by(egui::PointerButton::Primary))
                    && let Some(pointer) = response.interact_pointer_pos()
                {
                    let image_point = self.to_image_space(canvas_rect, pointer);
                    self.paint_at(image_point, color);
                }
                if response.drag_stopped_by(egui::PointerButton::Primary)
                    || response.clicked_by(egui::PointerButton::Primary)
                {
                    self.finish_stroke();
                }
            }
            // The eyedropper: samples the pixel under the cursor into the
            // brush, live while the button is held, without touching the
            // raster or the current selection at all.
            Tool::PickColor => {
                if (response.dragged_by(egui::PointerButton::Primary)
                    || response.clicked_by(egui::PointerButton::Primary))
                    && let Some(pointer) = response.interact_pointer_pos()
                {
                    let point = self.to_image_space(canvas_rect, pointer);
                    self.pick_at(point);
                }
            }
            // Set state: assign the active state to every province touched, and
            // take a drag as one undoable step.
            Tool::SetState => {
                if (response.dragged_by(egui::PointerButton::Primary)
                    || response.clicked_by(egui::PointerButton::Primary))
                    && let Some(pointer) = response.interact_pointer_pos()
                {
                    let point = self.to_image_space(canvas_rect, pointer);
                    if ui.input(|input| input.modifiers.command) {
                        self.pick_state_at(point);
                    } else {
                        self.assign_state_at(point);
                    }
                }
                if response.drag_stopped_by(egui::PointerButton::Primary)
                    || response.clicked_by(egui::PointerButton::Primary)
                {
                    self.finish_state_batch();
                }
            }
            // The fill bucket: one click, one undoable action.
            Tool::Fill => {
                if response.clicked_by(egui::PointerButton::Primary)
                    && let Some(pointer) = response.interact_pointer_pos()
                {
                    let point = self.to_image_space(canvas_rect, pointer);
                    self.fill_at(point);
                }
            }
            // Selects whichever province owns the clicked pixel, without
            // painting over it — the tool for browsing the map rather than
            // drawing on it.
            Tool::Select => {
                if response.clicked_by(egui::PointerButton::Primary)
                    && let (Some(raster), Some(pointer)) =
                        (&self.raster, response.interact_pointer_pos())
                {
                    let point = self.to_image_space(canvas_rect, pointer);
                    if point.x >= 0.0 && point.y >= 0.0 {
                        let (x, y) = (point.x as u32, point.y as u32);
                        if x < raster.width() && y < raster.height() {
                            let hex = content::rgb_to_hex(raster.get_pixel(x, y).0);
                            self.selected = self.content.find(&hex);
                        }
                    }
                }
            }
        }
    }
}

impl EditorApp {
    /// What the pointer does on the sub-province layer: paints the selected sub-province inside its province,
    /// erases it, or picks the one under the pointer.
    fn subprovince_tool(&mut self, response: &egui::Response, canvas_rect: egui::Rect) {
        use crate::subs_view::SubTool;
        let acting = response.dragged_by(egui::PointerButton::Primary)
            || response.clicked_by(egui::PointerButton::Primary);
        if let (true, Some(pointer)) = (acting, response.interact_pointer_pos()) {
            let point = self.to_image_space(canvas_rect, pointer);
            match self.subs.tool {
                SubTool::Paint | SubTool::Erase => {
                    if let Some(provinces) = &self.raster {
                        let region = self.subs.dab(
                            provinces,
                            point,
                            self.brush_radius,
                            self.subs.tool == SubTool::Erase,
                        );
                        self.subs.note(region);
                        self.unsaved = true;
                    }
                }
                SubTool::Pick => {
                    if point.x >= 0.0 && point.y >= 0.0 {
                        let (x, y) = (point.x as u32, point.y as u32);
                        if let Some(raster) = &self.raster
                            && x < raster.width()
                            && y < raster.height()
                        {
                            self.subs.province =
                                Some(content::rgb_to_hex(raster.get_pixel(x, y).0));
                            if let Some(at) = self.subs.at(x, y) {
                                self.subs.selected = Some(at);
                            }
                        }
                    }
                }
            }
        }
        if response.drag_stopped_by(egui::PointerButton::Primary)
            || response.clicked_by(egui::PointerButton::Primary)
        {
            self.subs.finish_stroke();
        }
    }

    /// The Sub-provinces tab: the province being looked at, the parts it is cut into, and how to cut it.
    fn subprovinces_tab(&mut self, ui: &mut egui::Ui) {
        use crate::subs_view::{SubTool, hex_to_rgb};
        if self.subs.image.is_none() {
            ui.label("Open the assets/map folder to start editing.");
            return;
        }
        ui.label(
            "Sub-provinces are the parts a province is cut into. They do nothing in the game until one is split \
             off into a place of its own, and then it takes an equal share of the province's people, land, \
             deposits and buildings: one of five takes a fifth. Paint inside a province; a sub-province never \
             leaves it.",
        );
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            for (tool, label) in [
                (SubTool::Paint, "🖌 Paint"),
                (SubTool::Erase, "🧹 Erase"),
                (SubTool::Pick, "💧 Pick"),
            ] {
                if ui.selectable_label(self.subs.tool == tool, label).clicked() {
                    self.subs.tool = tool;
                }
            }
        });
        ui.add(egui::Slider::new(&mut self.brush_radius, 1.0..=60.0).text("brush radius"));
        ui.add(egui::Slider::new(&mut self.subs.opacity, 0.1..=1.0).text("opacity"));
        ui.separator();

        let province = self.subs.province.clone().or_else(|| {
            self.selected
                .map(|index| self.content.provinces[index].hex.clone())
        });
        let Some(province) = province else {
            ui.label("Pick a province on the map (💧 Pick) to see its parts.");
            return;
        };
        let name = self
            .content
            .find(&province)
            .map(|index| self.content.provinces[index].name.clone())
            .unwrap_or_default();
        let parts = self.subs.of_province(&province);
        ui.strong(format!("{name}  ({province})"));
        ui.label(match parts.len() {
            0 => "Whole: one sub-province, itself.".to_owned(),
            n => format!("{n} sub-provinces: one of them split off takes 1/{n} of everything."),
        });
        let mut remove = None;
        for &at in &parts {
            ui.horizontal(|ui| {
                let [r, g, b] = hex_to_rgb(&self.subs.rows[at].hex);
                let (rect, _) =
                    ui.allocate_exact_size(egui::vec2(14.0, 14.0), egui::Sense::hover());
                ui.painter()
                    .rect_filled(rect, 2.0, egui::Color32::from_rgb(r, g, b));
                let selected = self.subs.selected == Some(at);
                if ui.selectable_label(selected, "paint").clicked() {
                    self.subs.selected = Some(at);
                    self.subs.tool = SubTool::Paint;
                }
                if ui
                    .text_edit_singleline(&mut self.subs.rows[at].name)
                    .changed()
                {
                    self.subs.dirty = true;
                    self.unsaved = true;
                }
                if ui
                    .small_button("🗑")
                    .on_hover_text("delete this sub-province")
                    .clicked()
                {
                    remove = Some(at);
                }
            });
        }
        if let Some(at) = remove {
            self.subs.remove(at);
            self.subs.pending = Some((0, 0, u32::MAX - 1, u32::MAX - 1));
            self.subs.texture = None;
            self.unsaved = true;
        }
        if ui.button("➕ Add a sub-province").clicked() {
            let label = format!("{name} {}", parts.len() + 1);
            self.subs.add(&province, &label);
            self.subs.tool = SubTool::Paint;
            self.unsaved = true;
        }
        if parts.len() == 1 {
            ui.colored_label(
                egui::Color32::from_rgb(230, 170, 60),
                "One part is the same as none: add another.",
            );
        }
    }
}

/// A list-row label for anything with a name and a key, name first — used
/// for both states and regions, which share exactly this shape.
fn state_label(name: &str, key: &str) -> String {
    if name.is_empty() {
        format!("(unnamed)  ({key})")
    } else {
        format!("{name}  ({key})")
    }
}

fn to_color_image(raster: &image::RgbImage) -> egui::ColorImage {
    let size = [raster.width() as usize, raster.height() as usize];
    egui::ColorImage::from_rgb(size, raster.as_raw())
}

fn region_color_image(
    raster: &image::RgbImage,
    x_min: u32,
    y_min: u32,
    x_max: u32,
    y_max: u32,
) -> egui::ColorImage {
    let width = (x_max - x_min + 1) as usize;
    let height = (y_max - y_min + 1) as usize;
    let mut bytes = Vec::with_capacity(width * height * 3);
    for y in y_min..=y_max {
        for x in x_min..=x_max {
            bytes.extend_from_slice(&raster.get_pixel(x, y).0);
        }
    }
    egui::ColorImage::from_rgb([width, height], &bytes)
}

/// Re-uploads just the pixels a paint, undo or redo touched, rather than the
/// whole multi-megapixel raster — the same partial-upload path `paint_at`
/// always used, now shared with `undo` and `redo` too.
fn refresh_texture_region(
    raster: &image::RgbImage,
    texture: &mut egui::TextureHandle,
    x_min: u32,
    y_min: u32,
    x_max: u32,
    y_max: u32,
) {
    let region = region_color_image(raster, x_min, y_min, x_max, y_max);
    texture.set_partial(
        [x_min as usize, y_min as usize],
        region,
        egui::TextureOptions::NEAREST,
    );
}

enum StrokeDirection {
    /// Restore each pixel's colour from before the stroke.
    Undo,
    /// Re-apply each pixel's colour from after the stroke.
    Redo,
}

#[derive(Debug, PartialEq, Eq)]
enum FillError {
    /// The area is already the colour being filled with.
    SameColor,
    /// More than the allowed number of pixels would change.
    TooLarge,
}

/// Replaces the colour at `(x, y)` with `color`, in place, and returns every
/// pixel changed as `(x, y, before, after)`. If more than `limit` pixels would
/// change, the raster is put back as it was and `TooLarge` is returned.
fn fill(
    raster: &mut image::RgbImage,
    x: u32,
    y: u32,
    color: [u8; 3],
    mode: FillMode,
    limit: usize,
) -> Result<Vec<(u32, u32, [u8; 3], [u8; 3])>, FillError> {
    let target = raster.get_pixel(x, y).0;
    if target == color {
        return Err(FillError::SameColor);
    }
    let (width, height) = (raster.width(), raster.height());
    let mut changes: Vec<(u32, u32, [u8; 3], [u8; 3])> = Vec::new();
    let mut too_large = false;

    match mode {
        FillMode::AllOfColor => {
            'scan: for py in 0..height {
                for px in 0..width {
                    if raster.get_pixel(px, py).0 == target {
                        if changes.len() >= limit {
                            too_large = true;
                            break 'scan;
                        }
                        raster.put_pixel(px, py, image::Rgb(color));
                        changes.push((px, py, target, color));
                    }
                }
            }
        }
        // Scanline flood fill, four-connected. Painting as it goes is what
        // marks a pixel visited, which is why filling with the colour already
        // there is refused above.
        FillMode::Connected => {
            let mut seeds = vec![(x, y)];
            'fill: while let Some((seed_x, seed_y)) = seeds.pop() {
                if raster.get_pixel(seed_x, seed_y).0 != target {
                    continue;
                }
                let mut left = seed_x;
                while left > 0 && raster.get_pixel(left - 1, seed_y).0 == target {
                    left -= 1;
                }
                let mut above = false;
                let mut below = false;
                let mut px = left;
                while px < width && raster.get_pixel(px, seed_y).0 == target {
                    if changes.len() >= limit {
                        too_large = true;
                        break 'fill;
                    }
                    raster.put_pixel(px, seed_y, image::Rgb(color));
                    changes.push((px, seed_y, target, color));
                    if seed_y > 0 {
                        let open = raster.get_pixel(px, seed_y - 1).0 == target;
                        if open && !above {
                            seeds.push((px, seed_y - 1));
                        }
                        above = open;
                    }
                    if seed_y + 1 < height {
                        let open = raster.get_pixel(px, seed_y + 1).0 == target;
                        if open && !below {
                            seeds.push((px, seed_y + 1));
                        }
                        below = open;
                    }
                    px += 1;
                }
            }
        }
    }

    if too_large {
        for &(px, py, before, _) in &changes {
            raster.put_pixel(px, py, image::Rgb(before));
        }
        return Err(FillError::TooLarge);
    }
    Ok(changes)
}

/// Writes a stroke's pixels back into the raster in the given direction, and
/// returns the bounding box touched so the caller knows what to re-upload.
fn apply_stroke(
    raster: &mut image::RgbImage,
    stroke: &Stroke,
    direction: StrokeDirection,
) -> (u32, u32, u32, u32) {
    let (mut x_min, mut y_min) = (u32::MAX, u32::MAX);
    let (mut x_max, mut y_max) = (0u32, 0u32);
    for &(x, y, before, after) in &stroke.changes {
        let color = match direction {
            StrokeDirection::Undo => before,
            StrokeDirection::Redo => after,
        };
        raster.put_pixel(x, y, image::Rgb(color));
        x_min = x_min.min(x);
        y_min = y_min.min(y);
        x_max = x_max.max(x);
        y_max = y_max.max(y);
    }
    (x_min, y_min, x_max, y_max)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An `EditorApp` with no map open — enough to exercise the stroke
    /// bookkeeping in isolation, without an image loaded or an egui context
    /// to hand it a texture from.
    fn blank_app() -> EditorApp {
        EditorApp {
            map_dir: None,
            content: Content::default(),
            raster: None,
            texture: None,
            base_maps: BaseMaps::default(),
            guides: Guides::default(),
            peoples: PeoplesLayer::default(),
            state_view: StateView::default(),
            state_batch: Vec::new(),
            subs: Default::default(),
            pan: egui::Vec2::ZERO,
            zoom: 1.0,
            tool: Tool::Paint,
            fill_mode: FillMode::Connected,
            brush_rgb: [0, 0, 0],
            brush_hex_input: String::new(),
            brush_radius: 3.0,
            mode: PanelMode::Provinces,
            selected: None,
            search: String::new(),
            new_deposit_good: String::new(),
            new_deposit_size: 1,
            new_people_culture: String::new(),
            new_people_share: 1.0,
            people_year: PEOPLE_YEARS[1],
            selected_state: None,
            state_search: String::new(),
            new_state_key: String::new(),
            selected_region: None,
            region_search: String::new(),
            new_region_key: String::new(),
            undo_stack: VecDeque::new(),
            redo_stack: VecDeque::new(),
            current_stroke: None,
            status: String::new(),
            unsaved: false,
        }
    }

    #[test]
    fn finishing_an_erase_stroke_creates_no_phantom_province() {
        let mut app = blank_app();
        app.current_stroke = Some(Stroke {
            changes: vec![(0, 0, [10, 20, 30], ERASE_COLOR)],
            touched: HashSet::new(),
        });
        app.finish_stroke();
        assert!(
            app.content.provinces.is_empty(),
            "erasing must never register pure black as a province"
        );
        assert_eq!(app.selected, None);
        assert_eq!(app.undo_stack.len(), 1);
    }

    #[test]
    fn finishing_a_paint_stroke_creates_and_selects_a_province() {
        let mut app = blank_app();
        app.current_stroke = Some(Stroke {
            changes: vec![(0, 0, [0, 0, 0], [1, 2, 3])],
            touched: HashSet::new(),
        });
        app.finish_stroke();
        assert_eq!(app.content.provinces.len(), 1);
        assert_eq!(app.content.provinces[0].hex, content::rgb_to_hex([1, 2, 3]));
        assert_eq!(app.selected, Some(0));
    }

    #[test]
    fn a_fresh_stroke_clears_whatever_could_have_been_redone() {
        let mut app = blank_app();
        app.redo_stack.push_back(Stroke::default());
        app.current_stroke = Some(Stroke {
            changes: vec![(0, 0, [0, 0, 0], [1, 2, 3])],
            touched: HashSet::new(),
        });
        app.finish_stroke();
        assert!(app.redo_stack.is_empty());
    }

    /// A 7x3 raster of colour A split by a column of B at x = 3, with one more
    /// A pixel stranded inside the wall.
    fn walled_raster() -> image::RgbImage {
        let (a, b) = ([10, 10, 10], [200, 0, 0]);
        let mut raster = image::RgbImage::from_pixel(7, 3, image::Rgb(a));
        for y in 0..3 {
            raster.put_pixel(3, y, image::Rgb(b));
        }
        raster
    }

    #[test]
    fn a_connected_fill_stops_at_the_wall() {
        let mut raster = walled_raster();
        let new = [0, 200, 0];
        let changes = fill(&mut raster, 0, 0, new, FillMode::Connected, 1000).unwrap();
        assert_eq!(changes.len(), 9, "only the left side, 3 columns of 3");
        assert_eq!(raster.get_pixel(2, 1).0, new);
        assert_eq!(
            raster.get_pixel(3, 1).0,
            [200, 0, 0],
            "the wall is untouched"
        );
        assert_eq!(
            raster.get_pixel(5, 1).0,
            [10, 10, 10],
            "the far side is untouched"
        );
    }

    #[test]
    fn an_all_of_colour_fill_crosses_the_wall() {
        let mut raster = walled_raster();
        let new = [0, 200, 0];
        let changes = fill(&mut raster, 0, 0, new, FillMode::AllOfColor, 1000).unwrap();
        assert_eq!(changes.len(), 18, "both sides");
        assert_eq!(raster.get_pixel(5, 1).0, new);
        assert_eq!(raster.get_pixel(3, 1).0, [200, 0, 0]);
    }

    #[test]
    fn a_connected_fill_reaches_around_corners_but_not_diagonals() {
        // An L-shaped channel of A, and a pixel of A touching it only diagonally.
        let (a, b) = ([10, 10, 10], [200, 0, 0]);
        let mut raster = image::RgbImage::from_pixel(4, 4, image::Rgb(b));
        for p in [(0, 0), (1, 0), (2, 0), (2, 1), (2, 2)] {
            raster.put_pixel(p.0, p.1, image::Rgb(a));
        }
        raster.put_pixel(3, 3, image::Rgb(a));
        let changes = fill(&mut raster, 0, 0, [0, 9, 0], FillMode::Connected, 100).unwrap();
        assert_eq!(changes.len(), 5, "the whole L");
        assert_eq!(
            raster.get_pixel(3, 3).0,
            a,
            "diagonal contact is not connected"
        );
    }

    #[test]
    fn filling_with_the_colour_already_there_changes_nothing() {
        let mut raster = walled_raster();
        let result = fill(&mut raster, 0, 0, [10, 10, 10], FillMode::Connected, 1000);
        assert_eq!(result, Err(FillError::SameColor));
    }

    #[test]
    fn a_fill_over_the_limit_is_undone_and_refused() {
        for mode in [FillMode::Connected, FillMode::AllOfColor] {
            let mut raster = walled_raster();
            let before = raster.clone();
            let result = fill(&mut raster, 0, 0, [0, 200, 0], mode, 5);
            assert_eq!(result, Err(FillError::TooLarge));
            assert_eq!(raster, before, "{mode:?} left the raster as it found it");
        }
    }

    #[test]
    fn a_fill_is_one_undoable_stroke() {
        let mut app = blank_app();
        let mut raster = walled_raster();
        let before = raster.clone();
        let changes = fill(&mut raster, 0, 0, [0, 200, 0], FillMode::Connected, 1000).unwrap();
        app.current_stroke = Some(Stroke {
            changes,
            touched: HashSet::new(),
        });
        app.finish_stroke();
        assert_eq!(app.undo_stack.len(), 1);
        assert_eq!(
            app.content.provinces.len(),
            1,
            "the fill colour became a province"
        );
        let stroke = app.undo_stack.pop_back().unwrap();
        apply_stroke(&mut raster, &stroke, StrokeDirection::Undo);
        assert_eq!(raster, before, "one undo takes the whole fill back");
    }

    #[test]
    fn the_set_state_tool_assigns_a_batch_and_undoes_it_as_one() {
        let mut app = blank_app();
        let mut raster = image::RgbImage::new(3, 1);
        raster.put_pixel(0, 0, image::Rgb([0, 0, 1]));
        raster.put_pixel(1, 0, image::Rgb([0, 0, 2]));
        // The third pixel stays black: no province there.
        app.raster = Some(raster);
        let first = app.content.get_or_create_province("000001");
        let second = app.content.get_or_create_province("000002");
        app.content.provinces[first].state = "usa_ohio".to_owned();
        app.content.get_or_create_state("usa_ohio");
        app.content.get_or_create_state("usa_texas");

        // With no active state, nothing happens.
        app.assign_state_at(egui::pos2(0.5, 0.5));
        assert_eq!(app.content.provinces[first].state, "usa_ohio");
        assert!(app.status.contains("active state"));

        app.state_view.active = "usa_texas".to_owned();
        app.assign_state_at(egui::pos2(0.5, 0.5));
        app.assign_state_at(egui::pos2(1.5, 0.5));
        app.assign_state_at(egui::pos2(2.5, 0.5)); // black: ignored
        app.assign_state_at(egui::pos2(1.5, 0.5)); // already done: not recorded twice
        assert_eq!(app.content.provinces[first].state, "usa_texas");
        assert_eq!(app.content.provinces[second].state, "usa_texas");
        assert!(app.unsaved);

        app.finish_state_batch();
        assert_eq!(app.state_view.undo.len(), 1, "one drag is one undo step");

        app.undo_state_change();
        assert_eq!(app.content.provinces[first].state, "usa_ohio");
        assert_eq!(
            app.content.provinces[second].state, "",
            "back to unassigned"
        );
        assert!(app.state_view.undo.is_empty());
    }

    #[test]
    fn the_eyedropper_opens_the_province_without_painting() {
        let mut app = blank_app();
        let mut raster = image::RgbImage::new(3, 1);
        raster.put_pixel(0, 0, image::Rgb([0, 0, 1]));
        raster.put_pixel(1, 0, image::Rgb([0, 0, 2])); // painted, no province row
        app.raster = Some(raster.clone());
        let index = app.content.get_or_create_province("000001");
        app.content.provinces[index].state = "usa_maine".to_owned();
        app.mode = PanelMode::States;

        app.pick_at(egui::pos2(0.5, 0.5));
        assert_eq!(app.brush_rgb, [0, 0, 1], "the colour is in the brush");
        assert_eq!(app.brush_hex_input, "000001");
        assert_eq!(app.selected, Some(index), "and the province is selected");
        assert!(app.mode == PanelMode::Provinces, "with its details on show");
        assert_eq!(
            app.state_view.active, "usa_maine",
            "its state is the active one"
        );
        assert_eq!(app.raster.as_ref(), Some(&raster));
        assert!(
            !app.unsaved && app.undo_stack.is_empty(),
            "nothing was painted"
        );

        // A colour with no province clears the selection instead of keeping the last.
        app.pick_at(egui::pos2(1.5, 0.5));
        assert_eq!(app.brush_rgb, [0, 0, 2]);
        assert_eq!(app.selected, None);
        // So does the unpainted background.
        app.selected = Some(index);
        app.pick_at(egui::pos2(2.5, 0.5));
        assert_eq!(app.selected, None);
    }

    #[test]
    fn ctrl_click_takes_the_active_state_from_the_province() {
        let mut app = blank_app();
        let mut raster = image::RgbImage::new(1, 1);
        raster.put_pixel(0, 0, image::Rgb([0, 0, 1]));
        app.raster = Some(raster);
        let index = app.content.get_or_create_province("000001");
        app.content.provinces[index].state = "usa_maine".to_owned();
        app.pick_state_at(egui::pos2(0.5, 0.5));
        assert_eq!(app.state_view.active, "usa_maine");
    }

    #[test]
    fn undo_then_redo_round_trips_pixel_colors() {
        let mut raster = image::RgbImage::from_pixel(2, 2, image::Rgb([0, 0, 0]));
        raster.put_pixel(0, 0, image::Rgb([10, 20, 30]));
        let stroke = Stroke {
            changes: vec![(0, 0, [0, 0, 0], [10, 20, 30])],
            touched: HashSet::new(),
        };

        let bounds = apply_stroke(&mut raster, &stroke, StrokeDirection::Undo);
        assert_eq!(raster.get_pixel(0, 0).0, [0, 0, 0]);
        assert_eq!(bounds, (0, 0, 0, 0));

        apply_stroke(&mut raster, &stroke, StrokeDirection::Redo);
        assert_eq!(raster.get_pixel(0, 0).0, [10, 20, 30]);
    }
}
