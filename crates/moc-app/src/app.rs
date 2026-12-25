//! The application shell: window, event loop, screen transitions and frame
//! composition.

use moc_core::tr;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use moc_core::{SaveManager, Speed, StartingLevels, TechTree};
use moc_render::{Camera2d, GpuContext, OverlayStyle, Renderer};
use winit::application::ApplicationHandler;
use winit::event::WindowEvent;
use winit::event_loop::ActiveEventLoop;
use winit::keyboard::{KeyCode, PhysicalKey};
use winit::window::{Window, WindowId};

use crate::input::MapInput;
use crate::session::GameSession;
use crate::ui::hud::{Dialog, Sidebar};
use crate::ui::menus::{LoadGameScreen, NewGameScreen};
use crate::ui::{self, Action};
use crate::world::WorldLoader;

/// How long a status message stays on screen.
const STATUS_DURATION: Duration = Duration::from_secs(4);

/// The status message, if one is still within its display window.
///
/// A free function rather than a method so it borrows only the status field,
/// leaving the renderer and UI free to be borrowed mutably at the same time.
fn active_status(status: &Option<(String, Instant)>) -> Option<&str> {
    status
        .as_ref()
        .filter(|(_, shown_at)| shown_at.elapsed() < STATUS_DURATION)
        .map(|(message, _)| message.as_str())
}

/// Which screen is showing.
enum Screen {
    MainMenu,
    NewGame(NewGameScreen),
    LoadGame(LoadGameScreen),
    InGame,
}

/// egui's context and its two integration halves.
struct Ui {
    context: egui::Context,
    winit: egui_winit::State,
    renderer: egui_wgpu::Renderer,
}

/// The running application.
pub struct App {
    assets: PathBuf,
    saves: SaveManager,
    loader: WorldLoader,
    /// The technology tree and where each nation starts on it.
    ///
    /// Loaded up front rather than on the world thread: it is two small text
    /// files, and the new game screen wants it before a campaign exists.
    tech: Arc<TechTree>,
    tech_levels: StartingLevels,
    /// Goods, extraction methods and building prices, loaded once at startup.
    catalogue: Arc<moc_core::Catalogue>,
    /// The same with every type of good a good of its own (see `Catalogue::expanded`), read the first time a
    /// game asks for it.
    expanded_catalogue: Option<Arc<moc_core::Catalogue>>,
    /// Who the world's peoples are, and what they speak.
    cultures: Arc<moc_core::Cultures>,

    window: Option<Arc<Window>>,
    renderer: Option<Renderer>,
    ui: Option<Ui>,

    screen: Screen,
    session: Option<GameSession>,
    dialog: Dialog,
    sidebar: Sidebar,
    tech_screen: ui::tech::TechScreen,
    console: ui::console::Console,
    command_bar: ui::commandbar::CommandBar,
    nation_picker: ui::nation_picker::NationPicker,
    /// Camera used by the menu screens, before a session exists.
    menu_camera: Camera2d,
    input: MapInput,

    status: Option<(String, Instant)>,
    has_saves: bool,
    last_frame: Instant,
    /// Which look the player asked for, and whether the window to change it is open.
    interface: ui::theme::Interface,
    /// The settings window: whether it is open, and which of its tabs.
    settings_open: bool,
    settings_tab: usize,
    /// Every language the game has, with what each has translated.
    translations: moc_core::i18n::Catalogue,
    /// The same, for the Language tab of Settings.
    language_rows: Vec<ui::settings::LanguageRow>,
    /// The music, and the volumes.
    music: crate::audio::Music,
    /// How the game is drawn and played, and which keys do what.
    settings: crate::settings::Settings,
    /// A key the player is being asked to press, for this place of this bind.
    rebinding: Option<crate::settings::Rebind>,
    /// Game controllers and joysticks, the names of those plugged in, and the pointer a controller moves about.
    pads: crate::pad::Pads,
    pad_names: Vec<String>,
    /// Where the controller's pointer is, in pixels, once it has been used. The mouse moving takes it away.
    pad_cursor: Option<glam::Vec2>,
    /// A press of the controller's click button that became a key press on a focused widget, not a click.
    pad_click_was_key: bool,
    /// What the controller did that the UI should be told of, in the next frame's input.
    pending_ui_events: Vec<egui::Event>,
    /// The paintings behind the title screen.
    paintings: ui::paintings::Slideshow,
    /// The country whose part of the world has been remembered for the title screen, so that it is written once.
    remembered_player: Option<moc_core::CountryTag>,
    /// The look the map was last painted in, once a map has been uploaded.
    map_look: Option<(
        ui::theme::Kind,
        ui::theme::MapChoice,
        bool,
        moc_render::colour_vision::Vision,
    )>,
    /// The relief pictures being read, and once read, waiting for a map to go on.
    relief_loading: Option<std::sync::mpsc::Receiver<moc_render::ReliefImages>>,
    relief_images: Option<moc_render::ReliefImages>,
}

/// Puts the lakes and rivers of the campaign's year on the map, in the colours of the map in use. Built here rather
/// than with the map, because which of them exist depends on the year, and the world map is loaded before a scenario
/// has been picked.
fn upload_water(
    renderer: &mut Renderer,
    session: &GameSession,
    look: (
        ui::theme::Kind,
        ui::theme::MapChoice,
        bool,
        moc_render::colour_vision::Vision,
    ),
) {
    if let Some(water) = &session.world.water {
        let style = ui::theme::water_style(look.0, look.1);
        let year = session.state.scenario.start_date().year();
        let geometry = water.geometry(&moc_geo::Equirectangular, &style, year);
        renderer.set_water(&geometry, style);
    }
}

/// Reads the pictures of the earth's relief on a thread of their own, so the game does not wait for them.
fn load_relief(assets: &std::path::Path) -> std::sync::mpsc::Receiver<moc_render::ReliefImages> {
    let (sender, receiver) = std::sync::mpsc::channel();
    let folder = assets.join("map");
    std::thread::spawn(move || {
        let shade = image::open(folder.join("relief_shade.jpg"))
            .ok()
            .map(|picture| picture.into_luma8())
            .map(|picture| moc_render::GrayImage {
                width: picture.width(),
                height: picture.height(),
                pixels: picture.into_raw(),
            });
        let colour = image::open(folder.join("relief_colour.jpg"))
            .ok()
            .map(|picture| picture.into_rgba8())
            .map(|picture| moc_render::RgbaImage {
                width: picture.width(),
                height: picture.height(),
                pixels: picture.into_raw(),
            });
        let depth = image::open(folder.join("ocean_depth.jpg"))
            .ok()
            .map(|picture| picture.into_luma8())
            .map(|picture| moc_render::GrayImage {
                width: picture.width(),
                height: picture.height(),
                pixels: picture.into_raw(),
            });
        let _ = sender.send(moc_render::ReliefImages {
            shade,
            colour,
            depth,
        });
    });
    receiver
}

impl App {
    pub fn new(assets: PathBuf, saves: SaveManager) -> Self {
        let has_saves = !saves.list().is_empty();
        // The language comes first: the names and descriptions in the data are read in it.
        let settings = crate::settings::Settings::load();
        let translations = load_translations(&assets);
        use_language(&translations, &settings.language);
        let (tech, tech_levels) = load_technology(&assets);
        let catalogue = Arc::new(load_catalogue(&assets));
        let cultures = Arc::new(load_cultures(&assets));
        let mut paintings = ui::paintings::Slideshow::load(&assets);
        // The title screen leans a little towards where the player last played.
        paintings.set_preferred(ui::paintings::last_region());
        let assets_for_relief = assets.clone();
        let assets_for_music = assets.clone();
        let app = Self {
            loader: WorldLoader::spawn(assets.clone()),
            tech: Arc::new(tech),
            tech_levels,
            catalogue,
            expanded_catalogue: None,
            cultures,
            assets: assets.clone(),
            saves,
            window: None,
            renderer: None,
            ui: None,
            screen: Screen::MainMenu,
            session: None,
            dialog: Dialog::None,
            sidebar: Sidebar::default(),
            tech_screen: ui::tech::TechScreen::default(),
            console: ui::console::Console::default(),
            command_bar: ui::commandbar::CommandBar::default(),
            nation_picker: ui::nation_picker::NationPicker::default(),
            menu_camera: Camera2d::new(moc_geo::Bounds::EMPTY, 1, 1),
            input: MapInput::default(),
            status: None,
            has_saves,
            last_frame: Instant::now(),
            interface: ui::theme::Interface::load(),
            settings_open: false,
            settings_tab: 0,
            music: crate::audio::Music::load(&assets_for_music),
            settings,
            rebinding: None,
            pad_names: Vec::new(),
            pads: crate::pad::Pads::new(),
            pad_cursor: None,
            pad_click_was_key: false,
            pending_ui_events: Vec::new(),
            paintings,
            remembered_player: None,
            map_look: None,
            relief_loading: Some(load_relief(&assets_for_relief)),
            relief_images: None,
            language_rows: language_rows(&assets, &translations),
            translations,
        };
        app
    }

    /// Shows the game in the language the settings name, and reads again what the data says in it (the names of goods,
    /// technologies and peoples), for the campaigns that begin or are loaded from now on.
    fn change_language(&mut self) {
        use_language(&self.translations, &self.settings.language);
        let (tech, tech_levels) = load_technology(&self.assets);
        self.tech = Arc::new(tech);
        self.tech_levels = tech_levels;
        self.catalogue = Arc::new(load_catalogue(&self.assets));
        self.cultures = Arc::new(load_cultures(&self.assets));
    }

    /// Reads the fonts of the scripts the language in use is written in, and gives them to the interface.
    fn apply_fonts(&self, context: &egui::Context) {
        let keys = self
            .translations
            .get(&self.settings.language)
            .map(|language| language.info.fonts.clone())
            .unwrap_or_default();
        ui::theme::set_script_fonts(context, ui::fonts::read(&self.assets, &keys));
    }

    /// Puts the settings into effect: the window, the screen's timing, the size of the interface and the map's input.
    fn apply_settings(&mut self) {
        let graphics = self.settings.graphics;
        if let Some(window) = &self.window {
            let fullscreen = graphics
                .fullscreen
                .then_some(winit::window::Fullscreen::Borderless(None));
            if window.fullscreen().is_some() != fullscreen.is_some() {
                window.set_fullscreen(fullscreen);
            }
        }
        if let Some(renderer) = &mut self.renderer {
            renderer.gpu.set_vsync(graphics.vsync);
        }
        if let Some(ui) = &self.ui {
            ui.context.set_zoom_factor(graphics.ui_scale);
        }
        self.input.keys = self.settings.keys.clone();
        self.input.pan_speed = self.settings.behaviour.pan_speed;
        self.input.zoom_speed = self.settings.behaviour.zoom_speed;
    }

    /// Opens the technology screen, or closes it if it is already open.
    ///
    /// Opening jumps to the era the campaign is actually in, which is where a
    /// player almost always wants to start looking.
    fn toggle_tech_screen(&mut self) {
        if self.tech_screen.open {
            self.tech_screen.open = false;
        } else if let Some(session) = &self.session {
            self.tech_screen.open_for(&session.state);
        }
    }

    /// Opens or closes the debug console.
    ///
    /// Called directly from the raw keyboard event rather than through
    /// [`App::handle_shortcut`], so the toggle key still closes the console
    /// even while its own input field holds keyboard focus — the alternative
    /// is a console a player can open but not close with the same key.
    fn toggle_console(&mut self) {
        if matches!(self.screen, Screen::InGame) {
            self.console.toggle();
        }
    }

    fn set_status(&mut self, message: impl Into<String>) {
        self.status = Some((message.into(), Instant::now()));
    }

    // --- Screen transitions ------------------------------------------------

    fn show_load_game(&mut self, from_game: bool) {
        let slots = self.saves.list();
        self.has_saves = !slots.is_empty();
        self.screen = Screen::LoadGame(LoadGameScreen {
            slots,
            from_game,
            confirming_delete: None,
        });
    }

    fn start_session(&mut self, session: GameSession) {
        if let Some(renderer) = &mut self.renderer {
            let look = (
                ui::theme::kind(),
                self.interface.map,
                self.interface.terrain,
                self.interface.effective_vision(),
            );
            renderer.set_map(
                &session.world.geometry,
                ui::theme::map_style(look.0, look.1),
            );
            renderer.set_relief_style(ui::theme::relief_style(look.0, look.1, look.2));
            self.map_look = Some(look);
            if let Some(provinces) = &session.world.provinces {
                renderer.set_provinces(&provinces.overlay, OverlayStyle::default());
                if let Some(overlay) = &provinces.sub_overlay {
                    renderer.set_subprovinces(overlay, OverlayStyle::default());
                }
            }
            upload_water(renderer, &session, look);
        }
        self.session = Some(session);
        self.dialog = Dialog::None;
        self.nation_picker.reset();
        self.screen = Screen::InGame;
    }

    /// Notes the part of the world the player's country is in (its capital's continent), once for each country played, so
    /// that the title screen can lean a little towards it the next time.
    fn remember_where_the_player_is(&mut self) {
        let Some(session) = &self.session else {
            self.remembered_player = None;
            return;
        };
        let player = session.state.player;
        if player == self.remembered_player {
            return;
        }
        self.remembered_player = player;
        if let Some(region) = session
            .player_continent()
            .and_then(ui::paintings::Region::of_continent)
        {
            ui::paintings::remember_region(region);
            self.paintings.set_preferred(Some(region));
        }
    }

    fn abandon_session(&mut self) {
        self.session = None;
        self.dialog = Dialog::None;
        if let Some(renderer) = &mut self.renderer {
            renderer.clear_map();
        }
        self.screen = Screen::MainMenu;
    }

    fn load_save(&mut self, path: &std::path::Path) {
        let Some(world) = self.loader.ready().cloned() else {
            self.set_status(tr!("status.load_save.world_map_still_loading"));
            return;
        };
        match self.saves.load(path) {
            Ok((metadata, state)) => {
                // A game remembers which goods it was played with.
                let catalogue = self.catalogue_for(state.expanded_goods);
                let session = GameSession::resume(
                    state,
                    world,
                    Arc::clone(&self.tech),
                    catalogue,
                    Arc::clone(&self.cultures),
                    self.viewport(),
                );
                let name = metadata.name.clone();
                self.start_session(session);
                if let Some(session) = &mut self.session {
                    session.save_name = name.clone();
                }
                self.set_status(tr!("status.load_save.loaded_name", name = name));
            }
            Err(error) => {
                log::error!("failed to load save: {error}");
                self.set_status(tr!(
                    "status.load_save.could_not_load_that_save",
                    error = error
                ));
            }
        }
    }

    fn save_game(&mut self, name: &str) {
        let Some(session) = &mut self.session else {
            return;
        };
        match self.saves.save(name, &session.state) {
            Ok(path) => {
                session.save_name = name.to_owned();
                self.has_saves = true;
                log::info!("saved to {}", path.display());
                self.set_status(tr!("status.save_game.saved_name", name = name));
            }
            Err(error) => {
                log::error!("failed to save: {error}");
                self.set_status(tr!("status.save_game.could_not_save_error", error = error));
            }
        }
    }

    fn viewport(&self) -> (u32, u32) {
        self.renderer
            .as_ref()
            .map_or((1600, 900), |renderer| renderer.gpu.size())
    }

    /// Turns one of the game's settings on or off. The disputed countries decide how the world is built, so
    /// changing them builds it again, which can only be done before anyone has been chosen and nothing has run.
    fn apply_setting(&mut self, setting: moc_core::Setting, on: bool) {
        let viewport = self.viewport();
        let Some(old) = self.session.as_mut() else {
            return;
        };
        if !setting.is_fixed_once_begun() {
            old.state.set_setting(setting, on);
            return;
        }
        if !old.choosing_nation {
            self.set_status(tr!("status.apply_setting.that_cannot_be_changed_once"));
            return;
        }
        // Both of these decide how the world is built, so changing either builds it again with the other as
        // it was.
        let disputed = if setting == moc_core::Setting::DisputedCountries {
            on
        } else {
            old.state.disputed_countries_enabled
        };
        let expanded = if setting == moc_core::Setting::ExpandedGoods {
            on
        } else {
            old.state.expanded_goods
        };
        let (scenario, end_date_disabled) = (old.state.scenario, old.state.end_date_disabled);
        let (tastes, taxes, ai) = (
            old.state.tastes_enabled,
            old.state.taxes_enabled,
            old.state.ai_enabled,
        );
        let world = Arc::clone(&old.world);
        let catalogue = self.catalogue_for(expanded);
        let mut fresh = GameSession::start(
            scenario,
            None,
            end_date_disabled,
            disputed,
            world,
            Arc::clone(&self.tech),
            Arc::clone(&catalogue),
            Arc::clone(&self.cultures),
            &self.tech_levels,
            viewport,
        );
        // What else was set for this game stays set.
        fresh.state.tastes_enabled = tastes;
        fresh.state.taxes_enabled = taxes;
        fresh.state.ai_enabled = ai;
        fresh.state.expanded_goods = catalogue.is_expanded();
        fresh.choosing_nation = true;
        self.session = Some(fresh);
    }

    /// The goods a game is played with: good types, or with every type of good a good of its own.
    ///
    /// The expanded catalogue is read the first time it is wanted. If it cannot be read the game has good
    /// types, and says so.
    fn catalogue_for(&mut self, expanded: bool) -> Arc<moc_core::Catalogue> {
        if !expanded {
            return Arc::clone(&self.catalogue);
        }
        if self.expanded_catalogue.is_none() {
            match moc_core::Catalogue::load_expanded(&self.assets) {
                Ok(catalogue) => {
                    log::info!("loaded {} expanded goods", catalogue.len());
                    self.expanded_catalogue = Some(Arc::new(catalogue));
                }
                Err(error) => {
                    log::error!("could not load the expanded goods: {error}");
                    self.set_status(tr!(
                        "status.catalogue_for.could_not_load_expanded_goods",
                        error = error
                    ));
                    return Arc::clone(&self.catalogue);
                }
            }
        }
        Arc::clone(self.expanded_catalogue.as_ref().expect("just loaded"))
    }

    /// Carries out what the UI asked for. Returns `true` to quit.
    fn apply(&mut self, action: Action, event_loop: &ActiveEventLoop) {
        match action {
            Action::ShowMainMenu => {
                // "Back" from the load screen must return the player to the
                // campaign they opened it from, not discard it.
                let return_to_game = matches!(
                    &self.screen,
                    Screen::LoadGame(screen) if screen.from_game
                ) && self.session.is_some();
                self.screen = if return_to_game {
                    Screen::InGame
                } else {
                    Screen::MainMenu
                };
            }
            Action::ToggleSettings => {
                self.settings_open = !self.settings_open;
                self.rebinding = None;
            }
            Action::SetSettingsTab(tab) => {
                self.settings_tab = tab;
                self.rebinding = None;
            }
            Action::SetGraphics(graphics) => {
                self.settings.graphics = graphics;
                self.settings.save();
                self.apply_settings();
            }
            Action::SetLanguage(code) => {
                self.settings.language = code;
                self.settings.save();
                self.change_language();
                if let Some(ui) = &self.ui {
                    let context = ui.context.clone();
                    self.apply_fonts(&context);
                }
            }
            Action::SetBehaviour(behaviour) => {
                self.settings.behaviour = behaviour;
                self.settings.save();
                self.apply_settings();
            }
            Action::Rebind(bind, slot) => {
                self.rebinding = Some(crate::settings::Rebind::Key(bind, slot));
            }
            Action::RebindPad(bind) => self.rebinding = Some(crate::settings::Rebind::Pad(bind)),
            Action::RebindAxis(index) => {
                self.rebinding = Some(crate::settings::Rebind::Axis(index))
            }
            Action::ClearPad(bind) => {
                self.settings.keys.clear_pad(bind);
                self.settings.save();
                self.apply_settings();
            }
            Action::SetPad(pad) => {
                self.settings.pad = pad;
                self.settings.save();
                self.apply_settings();
            }
            Action::ClearBind(bind, slot) => {
                self.settings.keys.clear(bind, slot);
                self.settings.save();
                self.apply_settings();
            }
            Action::ResetKeys => {
                self.settings.keys = crate::settings::Keys::default();
                self.rebinding = None;
                self.settings.save();
                self.apply_settings();
            }
            Action::SetVolumes(volumes) => self.music.set_volumes(volumes),
            Action::SkipTrack => self.music.skip(),
            Action::SetInterface(choice) => {
                self.interface.theme = choice;
                self.interface.save();
            }
            Action::SetMapChoice(choice) => {
                self.interface.map = choice;
                self.interface.save();
            }
            Action::SetColourblind(on) => {
                self.interface.colourblind = on;
                self.interface.save();
            }
            Action::SetVision(vision) => {
                self.interface.vision = vision;
                self.interface.save();
            }
            Action::SetTerrain(on) => {
                self.interface.terrain = on;
                self.interface.save();
            }
            Action::ShowNewGame => self.screen = Screen::NewGame(NewGameScreen::default()),
            Action::ShowLoadGame => {
                let from_game = matches!(self.screen, Screen::InGame) && self.session.is_some();
                self.show_load_game(from_game);
            }

            Action::StartGame {
                scenario,
                player,
                disable_end_date,
                enable_disputed_countries,
            } => {
                let Some(world) = self.loader.ready().cloned() else {
                    self.set_status(tr!("status.apply.world_map_still_loading"));
                    return;
                };
                let session = GameSession::start(
                    scenario,
                    player,
                    disable_end_date,
                    enable_disputed_countries,
                    world,
                    Arc::clone(&self.tech),
                    Arc::clone(&self.catalogue),
                    Arc::clone(&self.cultures),
                    &self.tech_levels,
                    self.viewport(),
                );
                let mut session = session;
                // Opened with nobody in charge: the player picks a nation off the map or the country list.
                session.choosing_nation = player.is_none();
                self.start_session(session);
            }
            Action::ChooseNation(tag) => {
                if let Some(session) = &mut self.session {
                    match session.choose_nation(tag) {
                        Ok(message) => self.set_status(message),
                        Err(message) => self.set_status(message),
                    }
                }
            }
            Action::SetSetting(setting, on) => self.apply_setting(setting, on),
            Action::Observe => {
                if let Some(session) = &mut self.session {
                    session.choose_to_observe();
                }
            }
            Action::LoadSave(path) => self.load_save(&path),
            Action::DeleteSave(path) => {
                if let Err(error) = self.saves.delete(&path) {
                    log::error!("failed to delete save: {error}");
                    self.set_status(tr!(
                        "status.apply.could_not_delete_that_save",
                        error = error
                    ));
                }
                let from_game = matches!(&self.screen, Screen::LoadGame(s) if s.from_game);
                self.show_load_game(from_game);
            }
            Action::SaveGame(name) => self.save_game(&name),
            Action::AbandonGame => self.abandon_session(),

            Action::SetSpeed(speed) => {
                if let Some(session) = &mut self.session {
                    session.state.clock.set_speed(speed);
                }
            }
            Action::TogglePause => {
                if let Some(session) = &mut self.session {
                    session.state.clock.toggle_pause();
                }
            }
            Action::RenameProvince(province, name) => {
                if let Some(session) = &mut self.session {
                    session.rename_province(province, &name);
                }
            }
            Action::ToggleTechScreen => self.toggle_tech_screen(),
            Action::RunConsoleCommand(line) => {
                if let Some(session) = &mut self.session {
                    ui::console::run(&mut self.console, session, &line);
                    // A command can change what the province selector wants
                    // highlighted or what map mode was showing; simplest to
                    // always ask for a recolour rather than track which
                    // commands need one.
                    session.mark_province_colors_dirty();
                }
            }
            Action::Build(province, building, count) => {
                if let Some(session) = &mut self.session {
                    // Reported through the console log, which is where every
                    // other outcome with a reason already goes: "cannot afford"
                    // and "no room" are worth reading, and a silently ignored
                    // click is not.
                    let result = session.build(province, building, count);
                    self.console.log_result(result);
                }
            }
            Action::AddTrade(direction, good, amount, partner) => {
                if let Some(session) = &mut self.session {
                    let result = match session.state.player {
                        Some(tag) => session
                            .add_trade(tag, direction, good, amount, partner)
                            .map(|id| format!("Trade {id} is in.")), // no-tr: console reply or log text
                        None => Err("Take a country first to trade for it.".to_owned()), // no-tr: console reply or log text
                    };
                    self.console.log_result(result);
                }
            }
            Action::TransitRequest(grantor, share, payment, restricted) => {
                if let Some(session) = &mut self.session {
                    let result = session.request_transit(grantor, share, payment, restricted);
                    self.console.log_result(result);
                }
            }
            Action::SetTariff(good, on, rate) => {
                if let Some(session) = &mut self.session {
                    let result = session.set_tariff(good, on, rate);
                    self.console.log_result(result);
                }
            }
            Action::SetCanalToll {
                canal,
                country,
                good,
                toll,
            } => {
                if let Some(session) = &mut self.session {
                    let result = session.set_canal_toll(&canal, country, good, toll);
                    self.console.log_result(result);
                }
            }
            Action::LiftTariff(id) => {
                if let Some(session) = &mut self.session {
                    let result = session.lift_tariff(id);
                    self.console.log_result(result);
                }
            }
            Action::SetBan {
                direction,
                good,
                partner,
            } => {
                if let Some(session) = &mut self.session {
                    let result = session.set_ban(direction, good, partner);
                    self.console.log_result(result);
                }
            }
            Action::LiftBan(id) => {
                if let Some(session) = &mut self.session {
                    let result = session.lift_ban(id);
                    self.console.log_result(result);
                }
            }
            Action::Embargo(against, to_them, from_them) => {
                if let Some(session) = &mut self.session {
                    let result = session.embargo(against, to_them, from_them);
                    self.console.log_result(result);
                }
            }
            Action::LiftEmbargo(against) => {
                if let Some(session) = &mut self.session {
                    let result = session.lift_embargo(against);
                    self.console.log_result(result);
                }
            }
            Action::Campaign(target, kind) => {
                if let Some(session) = &mut self.session {
                    let result = session.campaign(target, kind);
                    self.console.log_result(result);
                }
            }
            Action::ProposeRelease(holder, payment, days) => {
                if let Some(session) = &mut self.session {
                    let result = session.propose_release(holder, payment, days);
                    self.console.log_result(result);
                }
            }
            Action::ReleaseAnswer(id, reply) => {
                if let Some(session) = &mut self.session {
                    let result = session.answer_release(id, reply);
                    self.console.log_result(result);
                }
            }
            Action::ReleaseEnd(id) => {
                if let Some(session) = &mut self.session {
                    let result = session.end_release(id);
                    self.console.log_result(result);
                }
            }
            Action::TransitAnswer(id, reply) => {
                if let Some(session) = &mut self.session {
                    let result = session.answer_transit(id, reply);
                    self.console.log_result(result);
                }
            }
            Action::TransitEnd(id) => {
                if let Some(session) = &mut self.session {
                    let result = session.end_transit(id);
                    self.console.log_result(result);
                }
            }
            Action::SetTradeAmount(id, amount) => {
                if let Some(session) = &mut self.session {
                    let result = session
                        .set_trade_amount(id, amount)
                        .map(|()| format!("Trade {id} changed.")); // no-tr: console reply or log text
                    self.console.log_result(result);
                }
            }
            Action::SetMode(province, building, good, mode) => {
                if let Some(session) = &mut self.session {
                    let result = session.set_mode(province, building, &good, &mode);
                    self.console.log_result(result);
                }
            }
            Action::PlaceSubstation(province) => {
                if let Some(session) = &mut self.session {
                    let result = session.begin_substation(province);
                    self.console.log_result(result);
                }
            }
            Action::LayPipeline(province, kind) => {
                if let Some(session) = &mut self.session {
                    let result = session.begin_pipeline(province, &kind);
                    self.console.log_result(result);
                }
            }
            Action::RemovePipeline(index) => {
                if let Some(session) = &mut self.session {
                    let result = session.remove_pipeline(index);
                    self.console.log_result(result);
                }
            }
            Action::CancelPlacing => {
                if let Some(session) = &mut self.session {
                    session.cancel_placing();
                }
            }
            Action::PlaceExchange => {
                if let Some(session) = &mut self.session {
                    session.start_placing_exchange();
                }
            }
            Action::TradeShares(company, percent, buy) => {
                if let Some(session) = &mut self.session
                    && let Some(message) = session.trade_shares(company, percent, buy)
                {
                    self.status = Some((message, Instant::now()));
                }
            }
            Action::DigCanalFrom(province) => {
                if let Some(session) = &mut self.session {
                    session.begin_canal(province);
                }
            }
            Action::ShortenCanal => {
                if let Some(session) = &mut self.session {
                    session.shorten_canal();
                }
            }
            Action::StartDigging => {
                if let Some(session) = &mut self.session {
                    let result = session.start_digging();
                    let message = match &result {
                        Ok(message) | Err(message) => message.clone(),
                    };
                    self.status = Some((message, Instant::now()));
                    self.console.log_result(result);
                }
            }
            Action::GiveUpCanal(id) => {
                if let Some(session) = &mut self.session {
                    let result = session.give_up_canal(id);
                    let message = match &result {
                        Ok(message) | Err(message) => message.clone(),
                    };
                    self.status = Some((message, Instant::now()));
                    self.console.log_result(result);
                }
            }
            Action::RemoveLink(from, to) => {
                if let Some(session) = &mut self.session {
                    let result = session.remove_link(from, to);
                    self.console.log_result(result);
                }
            }
            Action::RedirectLink(from, old) => {
                if let Some(session) = &mut self.session {
                    let result = session.begin_redirect(from, old);
                    self.console.log_result(result);
                }
            }
            Action::BuildSubtype(province, building, good, count) => {
                if let Some(session) = &mut self.session {
                    let result = session.build_subtype(province, building, &good, count);
                    self.console.log_result(result);
                }
            }
            Action::SwitchSubtype(province, building, from, to, count) => {
                if let Some(session) = &mut self.session {
                    let result = session.switch_subtype(province, building, &from, &to, count);
                    self.console.log_result(result);
                }
            }
            Action::MoveBuildings(province, building, from, to, count) => {
                if let Some(session) = &mut self.session {
                    let result = session.move_buildings(province, building, &from, &to, count);
                    self.console.log_result(result);
                }
            }
            Action::SetSubsidy(province, building, group, count, rate) => {
                if let Some(session) = &mut self.session {
                    let result = session.set_subsidy(province, building, &group, count, rate);
                    self.console.log_result(result);
                }
            }
            Action::SetTaxPolicy(policy) => {
                if let Some(session) = &mut self.session {
                    session.set_tax_policy(policy);
                }
            }
            Action::OpenBudget => {
                self.command_bar.open = ui::commandbar::Panel::Market;
                self.command_bar.economy.tab = ui::economy::BUDGET_TAB;
            }
            Action::SetCompanyBuilding(allotment) => {
                if let Some(session) = &mut self.session {
                    session.set_company_building(allotment);
                }
            }
            Action::SetStateCompanyBuilding(state, allotment) => {
                if let Some(session) = &mut self.session {
                    session.set_state_company_building(state, allotment);
                }
            }
            Action::OfferForBuildings {
                province,
                building,
                good,
                company,
                count,
                price,
            } => {
                if let Some(session) = &mut self.session {
                    session.offer_for_buildings(province, building, good, company, count, price);
                }
            }
            Action::OfferBuildingsForSale {
                province,
                building,
                good,
                count,
            } => {
                if let Some(session) = &mut self.session {
                    session.offer_for_sale(province, building, good, count);
                }
            }
            Action::ShowSidebarTab(tab) => {
                self.sidebar.tab = tab;
                // The tab is shown in the province panel, which needs a province.
                if self
                    .session
                    .as_ref()
                    .is_some_and(|session| session.selected_province().is_none())
                {
                    self.set_status(tr!("status.apply.select_province_map_first"));
                }
            }
            Action::SelectProvince(province) => {
                if let Some(session) = &mut self.session {
                    session.select_province(province);
                }
            }
            Action::ClearSelection => {
                if let Some(session) = &mut self.session {
                    session.clear_selection();
                }
            }
            Action::SetMapMode(mode) => {
                if let Some(session) = &mut self.session {
                    session.set_map_mode(mode);
                }
            }
            Action::Quit => event_loop.exit(),
        }
    }

    // --- Frame -------------------------------------------------------------

    fn redraw(&mut self, event_loop: &ActiveEventLoop) {
        let now = Instant::now();
        let delta = (now - self.last_frame).as_secs_f64();
        self.last_frame = now;

        self.loader.poll();
        self.process_pads(delta as f32);
        self.remember_where_the_player_is();

        let (Some(window), Some(renderer), Some(ui)) =
            (&self.window, &mut self.renderer, &mut self.ui)
        else {
            return;
        };

        // Simulation and camera advance only in the world view; a menu should
        // not quietly run the clock.
        if matches!(self.screen, Screen::InGame)
            && let Some(session) = &mut self.session
        {
            // The clock stays stopped until a nation has been chosen.
            if session.choosing_nation {
                session.state.clock.set_speed(moc_core::Speed::Paused);
            }
            // A day at a time: the screen is drawn and the player heard between one day and the next.
            session.update(session.state.clock.at_most_a_day(delta));
            self.input.update(&mut session.camera, delta as f32);
            // A drag from where a canal's way ends draws it on, province by province, instead of moving the map.
            let under = session.province_at(session.camera.screen_to_world(self.input.cursor()));
            if let Some(province) = under
                && self.input.drawing()
                && let Err(message) = session.extend_canal(province)
            {
                self.status = Some((message, Instant::now()));
            }
            self.input
                .set_draws(under.is_some_and(|province| session.canal_ends_at(province)));

            // A click on the map selects the province under it. Resolved here
            // rather than in the event handler because it needs the camera as
            // it stands this frame, after any panning has been applied.
            if let Some(cursor) = self.input.take_click() {
                let world = session.camera.screen_to_world(cursor);
                if session.choosing_nation {
                    // A new campaign has nobody in charge: a click on a country is the choice of nation.
                    match session.choose_nation_at(world) {
                        Ok(message) => self.status = Some((message, Instant::now())),
                        Err(message) => self.status = Some((message, Instant::now())),
                    }
                } else if self.console.open && self.input.ctrl_held() {
                    // Ctrl-click while the console is open is a shortcut for
                    // `tag`: aiming at a country switches to playing as it
                    // without typing its code out.
                    let result = session.set_player_at(world);
                    self.console.log_result(result);
                } else if self.console.province_selector {
                    // The debug console's province selector wants a click to
                    // toggle membership in its own set, not open the sidebar.
                    if let Some(id) = session.province_at(world) {
                        self.console.toggle_province(id);
                        session.mark_province_colors_dirty();
                    }
                } else if let Some((from, old)) = session.redirecting_link {
                    // Redirecting a line: the click names where it goes instead.
                    if let Some(to) = session.province_at(world) {
                        let result = session.redirect_link(from, old, to);
                        self.console.log_result(result);
                    }
                } else if session.placing_exchange {
                    // Opening a stock exchange: the click names the province it stands in.
                    if let Some(to) = session.province_at(world) {
                        let message = match session.place_exchange(to) {
                            Ok(message) | Err(message) => message,
                        };
                        self.status = Some((message, Instant::now()));
                    }
                } else if session.placing_canal.is_some() {
                    // Digging a canal: the click takes its way on to that province.
                    if let Some(to) = session.province_at(world)
                        && let Err(message) = session.extend_canal(to)
                    {
                        self.status = Some((message, Instant::now()));
                    }
                } else if let Some((from, kind)) = session.placing_pipeline {
                    // Laying a pipeline: the click names the province it runs to.
                    if let Some(to) = session.province_at(world) {
                        let result = session.place_pipeline(from, kind, to);
                        // A refusal has to be seen where the click was made, not only in the console.
                        let message = match &result {
                            Ok(message) | Err(message) => message.clone(),
                        };
                        self.status = Some((message, Instant::now()));
                        self.console.log_result(result);
                    }
                } else if let Some(from) = session.placing_substation {
                    // Placing a substation: the click names the province its wire
                    // runs to, rather than opening a sidebar.
                    if let Some(to) = session.province_at(world) {
                        let result = session.place_substation(from, to);
                        self.console.log_result(result);
                    }
                } else {
                    session.select_at(world);
                }
            }
        }

        // --- Build the UI ---------------------------------------------------
        // The screen and dialog are moved out for the duration of the closure
        // so it can hold them mutably while still reading the rest of `self`.
        let context = ui.context.clone();
        let mut raw_input = ui.winit.take_egui_input(window);
        // What a controller did goes to the interface as if it were the mouse and keyboard.
        raw_input.events.append(&mut self.pending_ui_events);
        let pad_pointer = self.pad_cursor.map(|at| {
            let scale = context.pixels_per_point();
            egui::pos2(at.x / scale, at.y / scale)
        });
        let mut actions = Vec::new();
        let mut screen = std::mem::replace(&mut self.screen, Screen::MainMenu);
        let mut dialog = std::mem::take(&mut self.dialog);
        let mut sidebar = std::mem::take(&mut self.sidebar);
        let mut tech_screen = std::mem::take(&mut self.tech_screen);
        let mut console = std::mem::take(&mut self.console);
        let mut command_bar = std::mem::take(&mut self.command_bar);
        let mut nation_picker = std::mem::take(&mut self.nation_picker);
        let status = active_status(&self.status).map(str::to_owned);

        // The look: the player's choice, or by the period of the campaign (the one being picked on the new game
        // screen, if that is where they are).
        let scenario = match &screen {
            Screen::NewGame(state) => state.scenario,
            _ => self.session.as_ref().map(|session| session.state.scenario),
        };
        ui::theme::set_kind(self.interface.theme.resolve(scenario));
        ui::theme::set_map_choice(self.interface.map);
        // Colours are adapted for the player's colour vision, if they have said it needs it: the interface's and
        // the map's.
        moc_render::colour_vision::set(self.interface.effective_vision());
        ui::theme::refresh(&context);
        // The map takes on the look too, once there is one.
        let look = (
            ui::theme::kind(),
            self.interface.map,
            self.interface.terrain,
            self.interface.effective_vision(),
        );
        // The relief pictures are read in the background and go up once there is a map for them to go on.
        if !renderer.has_relief() {
            if let Some(receiver) = &self.relief_loading
                && let Ok(images) = receiver.try_recv()
            {
                self.relief_loading = None;
                self.relief_images = Some(images);
            }
            if let Some(images) = &self.relief_images {
                renderer.set_relief(images);
                if renderer.has_relief() {
                    self.relief_images = None;
                    renderer.set_relief_style(ui::theme::relief_style(look.0, look.1, look.2));
                }
            }
        }
        if self.map_look.is_some_and(|applied| applied != look) {
            renderer.set_map_style(ui::theme::map_style(look.0, look.1));
            renderer.set_relief_style(ui::theme::relief_style(look.0, look.1, look.2));
            if let Some(session) = &mut self.session {
                session.mark_colors_dirty();
                upload_water(renderer, session, look);
            }
            self.map_look = Some(look);
        }
        let interface = self.interface;
        // The music follows the player: one list for the menus and another for a campaign.
        self.music.update(if matches!(screen, Screen::InGame) {
            crate::audio::Setting::Game
        } else {
            crate::audio::Setting::Title
        });
        // Whether the player's new buildings follow their habits.
        if let Some(session) = &mut self.session {
            session.assume_preferences = self.settings.behaviour.assume_preferences;
            // Read afresh each frame: the weekly tick and the console change what stands too.
            session.forget_habits();
        }
        // Paintings with nudity are 18+ content, shown only to those who have said they are adults.
        self.paintings
            .set_adult(self.settings.behaviour.allows_adult_content());
        // The menu comes back whenever the player leaves the title screen.
        if !matches!(screen, Screen::MainMenu) {
            self.paintings.set_menu_hidden(false);
        }
        let ask_age = self.settings.behaviour.adult.is_none() && matches!(screen, Screen::MainMenu);
        let behaviour = self.settings.behaviour;
        let mut settings_open = self.settings_open;
        let settings_tab = self.settings_tab;
        let volumes = self.music.volumes();
        let playing = self.music.now_playing().map(|track| track.credit());
        let music_available = self.music.is_available();

        let output = context.run_ui(raw_input, |root| {
            match &mut screen {
                Screen::MainMenu => {
                    ui::menus::main_menu(root, &mut actions, self.has_saves, &mut self.paintings)
                }
                Screen::NewGame(state) => {
                    ui::menus::new_game(root, state, &self.loader, &mut actions);
                }
                Screen::LoadGame(state) => ui::menus::load_game(root, state, &mut actions),
                Screen::InGame => {
                    if let Some(session) = &self.session {
                        ui::hud::draw(
                            root,
                            session,
                            &mut dialog,
                            &mut sidebar,
                            &mut tech_screen,
                            &mut console,
                            &mut command_bar,
                            &mut nation_picker,
                            status.as_deref(),
                            &mut actions,
                        );
                    }
                }
            }
            if ask_age {
                ui::settings::age_prompt(root, behaviour, &mut actions);
            }
            if let Some(at) = pad_pointer {
                draw_pad_pointer(root, at);
            }
            if settings_open {
                ui::settings::window(
                    root,
                    &mut ui::settings::View {
                        tab: settings_tab,
                        interface,
                        scenario,
                        volumes,
                        playing: playing.clone(),
                        music_available,
                        settings: &self.settings,
                        pads: &self.pad_names,
                        rebinding: self.rebinding,
                        languages: &self.language_rows,
                    },
                    &mut settings_open,
                    &mut actions,
                );
            }
        });

        self.settings_open = settings_open;
        self.screen = screen;
        self.dialog = dialog;
        self.sidebar = sidebar;
        self.tech_screen = tech_screen;
        self.console = console;
        self.command_bar = command_bar;
        self.nation_picker = nation_picker;
        ui.winit
            .handle_platform_output(window, output.platform_output);

        // --- Draw -----------------------------------------------------------
        let pixels_per_point = context.pixels_per_point();
        let paint_jobs = context.tessellate(output.shapes, pixels_per_point);
        let (width, height) = renderer.gpu.size();
        let screen_descriptor = egui_wgpu::ScreenDescriptor {
            size_in_pixels: [width, height],
            pixels_per_point,
        };

        if let Some(session) = &mut self.session {
            {
                let (map, gpu) = renderer.map_mut_and_gpu();
                if let Some(map) = map {
                    session.sync_map_colors(map);
                    session.sync_borders(map, gpu);
                }
            }
            if let Some(provinces) = renderer.provinces_mut() {
                let highlight = self
                    .console
                    .province_selector
                    .then_some(self.console.selected_set());
                session.sync_province_colors(provinces, highlight);
            }
            if let Some(subprovinces) = renderer.subprovinces_mut() {
                session.sync_subprovince_colors(subprovinces);
            }
        }

        let camera = match &self.session {
            Some(session) => &session.camera,
            None => &self.menu_camera,
        };

        let mut frame = match renderer.begin_frame() {
            Ok(frame) => frame,
            Err(reason) => {
                // Every skip reason is recoverable; the next frame tries again.
                log::trace!("frame skipped: {reason}");
                window.request_redraw();
                return;
            }
        };

        renderer.draw_world(&mut frame, camera, ui::theme::menu_clear());

        for (id, delta) in &output.textures_delta.set {
            ui.renderer
                .update_texture(&renderer.gpu.device, &renderer.gpu.queue, *id, delta);
        }
        let upload_commands = ui.renderer.update_buffers(
            &renderer.gpu.device,
            &renderer.gpu.queue,
            &mut frame.encoder,
            &paint_jobs,
            &screen_descriptor,
        );
        // These staging copies must run before the pass that reads them, so they
        // are submitted as their own earlier submission.
        if !upload_commands.is_empty() {
            renderer.gpu.queue.submit(upload_commands);
        }

        {
            // The UI draws on top of the already-resolved map, so this pass
            // loads rather than clears and is not multisampled.
            let mut pass = frame
                .encoder
                .begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("ui"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: &frame.view,
                        depth_slice: None,
                        resolve_target: None,
                        ops: wgpu::Operations {
                            load: wgpu::LoadOp::Load,
                            store: wgpu::StoreOp::Store,
                        },
                    })],
                    depth_stencil_attachment: None,
                    timestamp_writes: None,
                    occlusion_query_set: None,
                    multiview_mask: None,
                })
                // egui's renderer requires a `'static` pass; the pass is
                // dropped at the end of this block, well before the encoder.
                .forget_lifetime();
            ui.renderer
                .render(&mut pass, &paint_jobs, &screen_descriptor);
        }

        for id in &output.textures_delta.free {
            ui.renderer.free_texture(id);
        }

        renderer.finish(frame);
        // With a cap on the frame rate the next frame is asked for by `about_to_wait`, when it is due.
        if self.settings.graphics.max_fps == 0 {
            window.request_redraw();
        }

        for action in actions {
            self.apply(action, event_loop);
        }
    }

    /// Opens the game menu, or closes what is open over the map: what Escape does, and what a controller's menu
    /// button does.
    fn toggle_menu(&mut self) {
        if self.settings_open {
            self.settings_open = false;
            self.rebinding = None;
            return;
        }
        if !matches!(self.screen, Screen::InGame) {
            return;
        }
        let Some(session) = &mut self.session else {
            return;
        };
        if session.is_placing() {
            session.cancel_placing();
        } else {
            self.dialog = match self.dialog {
                Dialog::None => Dialog::Paused,
                _ => Dialog::None,
            };
        }
    }

    /// Does what a bind says, in a campaign. Moving and zooming the map are not done here but by the map's input,
    /// which is told when their keys or buttons are held.
    fn run_bind(&mut self, bind: crate::settings::Bind) {
        use crate::settings::Bind;
        if !matches!(self.screen, Screen::InGame) {
            return;
        }
        match bind {
            Bind::TechScreen => self.toggle_tech_screen(),
            Bind::OpenMenu => self.toggle_menu(),
            _ => {
                let Some(session) = &mut self.session else {
                    return;
                };
                match bind {
                    Bind::TogglePause => session.state.clock.toggle_pause(),
                    Bind::Faster => session.state.clock.faster(),
                    Bind::Slower => session.state.clock.slower(),
                    Bind::FitWorld => session.camera.fit_world(),
                    Bind::Speed1 => session.state.clock.set_speed(Speed::Speed1),
                    Bind::Speed2 => session.state.clock.set_speed(Speed::Speed2),
                    Bind::Speed3 => session.state.clock.set_speed(Speed::Speed3),
                    Bind::Speed4 => session.state.clock.set_speed(Speed::Speed4),
                    Bind::Speed5 => session.state.clock.set_speed(Speed::Speed5),
                    _ => {}
                }
            }
        }
    }

    /// Handles the keyboard shortcuts that belong to the game rather than a
    /// widget.
    fn handle_shortcut(&mut self, code: KeyCode) {
        if code == KeyCode::Escape {
            self.toggle_menu();
        } else if let Some(bind) = self.settings.keys.bind_for(code) {
            self.run_bind(bind);
        }
    }

    /// Whether the player is in a menu or a window rather than over the map, which decides what a controller's
    /// D-pad and sticks do: move about the menus, or move the map.
    fn ui_mode(&self) -> bool {
        !matches!(self.screen, Screen::InGame) || self.settings_open || self.dialog != Dialog::None
    }

    /// The size of the window, in pixels, and how many pixels make a point of the interface.
    fn pad_screen(&self) -> (glam::Vec2, f32) {
        let size = self
            .renderer
            .as_ref()
            .map_or((1600, 900), |renderer| renderer.gpu.size());
        let scale = self
            .ui
            .as_ref()
            .map_or(1.0, |ui| ui.context.pixels_per_point());
        (glam::Vec2::new(size.0 as f32, size.1 as f32), scale)
    }

    /// Queues a key press and release for the interface.
    fn queue_key(&mut self, key: egui::Key, shift: bool) {
        for pressed in [true, false] {
            self.pending_ui_events.push(egui::Event::Key {
                key,
                physical_key: Some(key),
                pressed,
                repeat: false,
                modifiers: egui::Modifiers {
                    shift,
                    ..Default::default()
                },
            });
        }
    }

    /// The controller's click button goes down or comes up: a click of the pointer, on the interface and the map,
    /// or, if a widget has been moved to with the D-pad, a press of it.
    fn pad_click(&mut self, pressed: bool) {
        let (size, scale) = self.pad_screen();
        let position = self.pad_cursor.unwrap_or(size / 2.0);
        self.pad_cursor = Some(position);
        let focused = self
            .ui
            .as_ref()
            .is_some_and(|ui| ui.context.memory(|memory| memory.focused().is_some()));
        if pressed && focused && self.ui_mode() {
            self.pad_click_was_key = true;
            self.queue_key(egui::Key::Enter, false);
            return;
        }
        if !pressed && self.pad_click_was_key {
            self.pad_click_was_key = false;
            return;
        }
        let at = egui::pos2(position.x / scale, position.y / scale);
        self.pending_ui_events.push(egui::Event::PointerMoved(at));
        self.pending_ui_events.push(egui::Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        });
        if matches!(self.screen, Screen::InGame)
            && self.dialog == Dialog::None
            && !self.settings_open
        {
            let over_ui = self
                .ui
                .as_ref()
                .is_some_and(|ui| ui.context.egui_wants_pointer_input());
            let camera = match &mut self.session {
                Some(session) => &mut session.camera,
                None => &mut self.menu_camera,
            };
            self.input.pointer_to(position, camera);
            self.input.button(
                winit::event::MouseButton::Left,
                if pressed {
                    winit::event::ElementState::Pressed
                } else {
                    winit::event::ElementState::Released
                },
                over_ui,
            );
        }
    }

    /// A controller button goes down.
    fn pad_pressed(&mut self, button: crate::pad::PadButton) {
        use crate::settings::{Bind, Rebind};
        match self.rebinding {
            Some(Rebind::Pad(bind)) => {
                self.settings.keys.set_pad(bind, button);
                self.settings.save();
                self.rebinding = None;
                self.apply_settings();
                return;
            }
            // A button given while a key or an axis is waited for gives up the wait.
            Some(_) => {
                self.rebinding = None;
                return;
            }
            None => {}
        }
        let Some(bind) = self.settings.keys.bind_for_pad(button) else {
            return;
        };
        let ui_mode = self.ui_mode();
        match bind {
            Bind::Select => self.pad_click(true),
            Bind::OpenMenu => self.toggle_menu(),
            // In a menu the D-pad goes from one widget to the next; over the map it moves the map.
            Bind::PanLeft | Bind::PanUp if ui_mode => self.queue_key(egui::Key::Tab, true),
            Bind::PanRight | Bind::PanDown if ui_mode => self.queue_key(egui::Key::Tab, false),
            Bind::PanLeft
            | Bind::PanRight
            | Bind::PanUp
            | Bind::PanDown
            | Bind::ZoomIn
            | Bind::ZoomOut => {
                if !ui_mode {
                    self.input.hold(bind, true);
                }
            }
            other => self.run_bind(other),
        }
    }

    /// A controller button comes up.
    fn pad_released(&mut self, button: crate::pad::PadButton) {
        use crate::settings::Bind;
        let Some(bind) = self.settings.keys.bind_for_pad(button) else {
            return;
        };
        match bind {
            Bind::Select => self.pad_click(false),
            // Always let go, whatever is open now, or the map would go on moving.
            Bind::PanLeft
            | Bind::PanRight
            | Bind::PanUp
            | Bind::PanDown
            | Bind::ZoomIn
            | Bind::ZoomOut => self.input.hold(bind, false),
            _ => {}
        }
    }

    /// Takes in what the controllers did since the last frame, and moves the map and the pointer with the sticks.
    fn process_pads(&mut self, delta: f32) {
        use crate::pad::{PadEvent, with_deadzone};
        for event in self.pads.poll() {
            match event {
                PadEvent::Connected(name) => {
                    self.pad_names = self.pads.devices();
                    self.set_status(tr!(
                        "status.process_pads.controller_connected_name",
                        name = name
                    ));
                }
                PadEvent::Disconnected(name) => {
                    self.pad_names = self.pads.devices();
                    self.input.release_all();
                    self.set_status(tr!(
                        "status.process_pads.controller_disconnected_name",
                        name = name
                    ));
                }
                PadEvent::Pressed(button) => self.pad_pressed(button),
                PadEvent::Released(button) => self.pad_released(button),
                PadEvent::Axis(axis, value) => {
                    if let Some(crate::settings::Rebind::Axis(index)) = self.rebinding
                        && value.abs() > 0.6
                    {
                        self.settings.pad.axes[index] = axis;
                        self.settings.save();
                        self.rebinding = None;
                        self.apply_settings();
                    }
                }
            }
        }

        let pad = self.settings.pad;
        let read = |index: usize| with_deadzone(self.pads.axis(pad.axes[index]), pad.deadzone);
        let (move_x, move_y, point_x, point_y) = (read(0), read(1), read(2), read(3));
        let ui_mode = self.ui_mode();

        // Over the map the first stick moves it. Up is up unless the player has turned it round.
        let up = if pad.invert_y { -move_y } else { move_y };
        self.input.set_analog(if ui_mode {
            glam::Vec2::ZERO
        } else {
            glam::Vec2::new(move_x, up) * pad.pan_speed
        });

        // The second stick moves the pointer, and so does the first in a menu, where it has nothing else to do.
        let mut push = glam::Vec2::new(point_x, -point_y);
        if ui_mode {
            push += glam::Vec2::new(move_x, -move_y);
        }
        let push = push.clamp_length_max(1.0);
        if push != glam::Vec2::ZERO {
            let (size, scale) = self.pad_screen();
            let from = self.pad_cursor.unwrap_or(size / 2.0);
            let to = (from + push * POINTER_PIXELS_PER_SECOND * pad.pointer_speed * delta)
                .clamp(glam::Vec2::ZERO, size - glam::Vec2::ONE);
            self.pad_cursor = Some(to);
            self.pending_ui_events
                .push(egui::Event::PointerMoved(egui::pos2(
                    to.x / scale,
                    to.y / scale,
                )));
            if matches!(self.screen, Screen::InGame)
                && self.dialog == Dialog::None
                && !self.settings_open
            {
                let camera = match &mut self.session {
                    Some(session) => &mut session.camera,
                    None => &mut self.menu_camera,
                };
                self.input.pointer_to(to, camera);
            }
        }
    }
}

/// How fast a stick pushed all the way moves the pointer, in pixels a second.
const POINTER_PIXELS_PER_SECOND: f32 = 900.0;

/// Draws the controller's pointer: a ring with a dot, in the colours of the interface, over everything.
fn draw_pad_pointer(context: &egui::Context, at: egui::Pos2) {
    let painter = context.layer_painter(egui::LayerId::new(
        egui::Order::Tooltip,
        egui::Id::new("controller pointer"),
    ));
    painter.circle_stroke(
        at,
        11.0,
        egui::Stroke::new(4.0, egui::Color32::from_black_alpha(190)),
    );
    painter.circle_stroke(at, 11.0, egui::Stroke::new(2.0, ui::theme::accent_hi()));
    painter.circle_filled(at, 3.0, ui::theme::accent_hi());
}

impl ApplicationHandler for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }

        let attributes = Window::default_attributes()
            .with_title("March of Civilizations")
            .with_inner_size(winit::dpi::LogicalSize::new(1600.0, 900.0))
            .with_min_inner_size(winit::dpi::LogicalSize::new(1024.0, 640.0));

        let window = match event_loop.create_window(attributes) {
            Ok(window) => Arc::new(window),
            Err(error) => {
                log::error!("could not create the game window: {error}");
                event_loop.exit();
                return;
            }
        };

        let gpu = match GpuContext::new(window.clone()) {
            Ok(gpu) => gpu,
            Err(error) => {
                log::error!("could not initialise the graphics device: {error}");
                event_loop.exit();
                return;
            }
        };

        let context = egui::Context::default();
        ui::theme::install(&context);
        self.apply_fonts(&context);
        let winit_state = egui_winit::State::new(
            context.clone(),
            egui::ViewportId::ROOT,
            &window,
            Some(window.scale_factor() as f32),
            None,
            Some(gpu.device.limits().max_texture_dimension_2d as usize),
        );
        let egui_renderer = egui_wgpu::Renderer::new(
            &gpu.device,
            gpu.surface_format(),
            egui_wgpu::RendererOptions {
                // The UI draws over the resolved image, so it is not
                // multisampled even though the map is.
                msaa_samples: 1,
                ..Default::default()
            },
        );

        let (width, height) = gpu.size();
        self.menu_camera.set_viewport(width, height);
        self.renderer = Some(Renderer::new(gpu));
        self.ui = Some(Ui {
            context,
            winit: winit_state,
            renderer: egui_renderer,
        });
        self.window = Some(window);
        self.last_frame = Instant::now();
        self.apply_settings();

        log::info!("assets loaded from {}", self.assets.display());
        log::info!("saves stored in {}", self.saves.directory().display());
    }

    fn window_event(
        &mut self,
        event_loop: &ActiveEventLoop,
        _window_id: WindowId,
        event: WindowEvent,
    ) {
        let (Some(window), Some(ui)) = (self.window.clone(), &mut self.ui) else {
            return;
        };

        // egui sees every event first and reports what it consumed.
        let response = ui.winit.on_window_event(&window, &event);
        let ui_has_pointer = response.consumed || ui.context.egui_wants_pointer_input();
        let ui_has_keyboard = response.consumed || ui.context.egui_wants_keyboard_input();

        match &event {
            WindowEvent::CloseRequested => {
                event_loop.exit();
                return;
            }
            WindowEvent::Resized(size) => {
                if let Some(renderer) = &mut self.renderer {
                    renderer.resize(size.width, size.height);
                }
                self.menu_camera.set_viewport(size.width, size.height);
                if let Some(session) = &mut self.session {
                    session.camera.set_viewport(size.width, size.height);
                }
            }
            WindowEvent::CursorMoved { .. } => self.pad_cursor = None,
            WindowEvent::Focused(false) => {
                self.input.release_all();
                if self.settings.behaviour.pause_when_unfocused
                    && let Some(session) = &mut self.session
                    && matches!(self.screen, Screen::InGame)
                {
                    session.state.clock.set_speed(Speed::Paused);
                }
            }
            WindowEvent::KeyboardInput { event, .. } => {
                if event.state.is_pressed()
                    && let PhysicalKey::Code(code) = event.physical_key
                {
                    if let Some(waiting) = self.rebinding {
                        // The next key pressed is the new one. Escape gives up, and a key that cannot be given a
                        // job (the game's own, or a modifier) is passed over so the player can try another. A
                        // wait for a controller button or axis is given up by a key.
                        if code == KeyCode::Escape
                            || !matches!(waiting, crate::settings::Rebind::Key(..))
                        {
                            self.rebinding = None;
                        } else if let crate::settings::Rebind::Key(bind, slot) = waiting
                            && crate::settings::key_name(code).is_some()
                        {
                            self.settings.keys.set(bind, slot, code);
                            self.settings.save();
                            self.rebinding = None;
                            self.apply_settings();
                        }
                    } else if code == KeyCode::Backquote {
                        // Bypasses the `ui_has_keyboard` gate below on
                        // purpose: this is what closes the console again
                        // while its own input field holds focus.
                        self.toggle_console();
                    } else if code == KeyCode::KeyR && self.console.open && self.input.ctrl_held() {
                        // Also bypasses the gate: the console's input field
                        // holds focus whenever it is open, so waiting for
                        // `!ui_has_keyboard` would mean this could never fire.
                        self.console.clear_log();
                    } else if !ui_has_keyboard {
                        self.handle_shortcut(code);
                    }
                }
            }
            WindowEvent::RedrawRequested => {
                self.redraw(event_loop);
                return;
            }
            _ => {}
        }

        // Map navigation only applies in the world view, and only when no
        // dialog is open over it.
        if matches!(self.screen, Screen::InGame) && self.dialog == Dialog::None {
            let camera = match &mut self.session {
                Some(session) => &mut session.camera,
                None => &mut self.menu_camera,
            };
            self.input
                .handle_event(&event, camera, ui_has_pointer, ui_has_keyboard);
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        let Some(window) = &self.window else {
            return;
        };
        match crate::settings::next_frame_at(
            self.last_frame,
            self.settings.graphics.max_fps,
            Instant::now(),
        ) {
            // Too soon: sleep until the frame is due rather than spin.
            Some(due) => {
                event_loop.set_control_flow(winit::event_loop::ControlFlow::WaitUntil(due))
            }
            None => {
                event_loop.set_control_flow(winit::event_loop::ControlFlow::Wait);
                window.request_redraw();
            }
        }
    }
}

/// Loads the technology tree and the per-nation starting levels.
///
/// Neither is fatal to miss. The tree is content, and a build with the files
/// absent or mid-edit should still start a campaign — it simply has no
/// technology in it, which the tech screen says plainly rather than showing an
/// empty grid and leaving the player to guess.
/// Reads the goods catalogue and price list.
///
/// A failure here leaves an empty catalogue rather than stopping the game: no
/// goods means nothing can be specialised and nothing has a price, which is a
/// poorer game but still a running one.
fn load_catalogue(assets: &std::path::Path) -> moc_core::Catalogue {
    match moc_core::Catalogue::load(assets) {
        Ok(catalogue) => {
            log::info!("loaded {} goods", catalogue.len());
            catalogue
        }
        Err(error) => {
            log::error!("could not load the goods catalogue: {error}");
            moc_core::Catalogue::default()
        }
    }
}

/// Reads the culture and language catalogue.
///
/// Missing is survivable the same way a missing goods catalogue is: every state
/// falls to the placeholder and the game still runs, which is a poorer world but
/// a running one.
fn load_cultures(assets: &std::path::Path) -> moc_core::Cultures {
    match moc_core::Cultures::load(assets) {
        Ok(cultures) => {
            log::info!(
                "loaded {} cultures speaking {} languages", // no-tr: console reply or log text
                cultures.cultures().len(),
                cultures.languages().len()
            );
            cultures
        }
        Err(error) => {
            log::error!("could not load the culture catalogue: {error}");
            moc_core::Cultures::default()
        }
    }
}

fn load_technology(assets: &std::path::Path) -> (TechTree, StartingLevels) {
    let tree = match TechTree::load(assets) {
        Ok(tree) => {
            log::info!("technology tree: {} technologies", tree.len());
            tree
        }
        Err(error) => {
            log::warn!("no technology tree: {error}");
            TechTree::default()
        }
    };
    let levels = match StartingLevels::load(assets) {
        Ok(levels) => {
            log::info!("starting technology levels for {:?}", levels.years());
            levels
        }
        Err(error) => {
            log::warn!("no starting technology levels: {error}");
            StartingLevels::default()
        }
    };
    (tree, levels)
}

/// Whether the test language (English with every letter marked) is offered: only to those who ask, with
/// `MOC_PSEUDO=1`.
fn pseudo_language_wanted() -> bool {
    std::env::var_os("MOC_PSEUDO").is_some() // no-tr: console reply or log text
}

/// Reads the languages: those that come with the game in `assets/lang`, and any a player has added to a `lang` folder
/// in the data directory.
fn load_translations(assets: &std::path::Path) -> moc_core::i18n::Catalogue {
    let extra = moc_core::data_root().map(|root| root.join("lang"));
    moc_core::i18n::Catalogue::load(&assets.join("lang"), extra.as_deref())
}

/// Shows the game in a language, by its code: that one if the game has it, the test language if it was asked for, and
/// English otherwise.
fn use_language(translations: &moc_core::i18n::Catalogue, code: &str) {
    if code == moc_core::i18n::PSEUDO && pseudo_language_wanted() {
        moc_core::i18n::use_pseudo();
    } else if let Some(language) = translations.get(code) {
        moc_core::i18n::use_language(language.clone());
    } else {
        moc_core::i18n::use_english();
    }
}

/// The rows of the Language tab: English first, then each language with how much of the game it has translated: the
/// interface and the data text together.
fn language_rows(
    assets: &std::path::Path,
    translations: &moc_core::i18n::Catalogue,
) -> Vec<ui::settings::LanguageRow> {
    use moc_core::i18n;
    let registry = &i18n::load_full_registry(assets);
    let everything = i18n::Coverage {
        total: registry.len(),
        translated: registry.len(),
        ..i18n::Coverage::default()
    };
    let mut rows = vec![ui::settings::LanguageRow {
        code: i18n::ENGLISH.to_owned(),
        name: "English".to_owned(), // no-tr: a language is named in itself
        coverage: everything,
    }];
    rows.extend(
        translations
            .languages()
            .iter()
            .map(|language| ui::settings::LanguageRow {
                code: language.info.code.clone(),
                name: language.info.name.clone(),
                coverage: language.coverage(registry),
            }),
    );
    if pseudo_language_wanted() {
        rows.push(ui::settings::LanguageRow {
            code: i18n::PSEUDO.to_owned(),
            name: moc_core::tr!("settings.language.testing"),
            coverage: everything,
        });
    }
    rows
}
