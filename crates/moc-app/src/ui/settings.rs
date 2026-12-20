//! The settings window: one place for how the game looks, sounds, is drawn and is played.
//!
//! Its tabs are the look of the interface and the map, the volumes, the graphics (frame rate cap, vertical sync, full
//! screen, the size of the interface), the keys, and how the game behaves. Each change is an [`Action`] that the app
//! applies and saves, so the window itself holds nothing but which tab is showing.

use super::{Action, kit, menus, theme};
use crate::audio::Volumes;
use crate::settings::{
    Behaviour, Bind, FRAME_RATE_CHOICES, Graphics, PadSettings, Rebind, Settings, key_name,
};
use moc_core::ScenarioId;

const TABS: [&str; 7] = [
    "Interface",
    "Sound",
    "Graphics",
    "Controls",
    "Controller",
    "Accessibility",
    "Game",
];

/// What the window shows.
pub struct View<'a> {
    pub tab: usize,
    pub interface: theme::Interface,
    pub scenario: Option<ScenarioId>,
    pub volumes: Volumes,
    /// The credit of the track playing, if one is.
    pub playing: Option<String>,
    pub music_available: bool,
    pub settings: &'a Settings,
    /// The names of the controllers and joysticks that are plugged in.
    pub pads: &'a [String],
    /// What the screen is waiting for the player to press or move, if anything.
    pub rebinding: Option<Rebind>,
}

/// Draws the window while `open`.
pub fn window(
    ctx: &egui::Context,
    view: &mut View<'_>,
    open: &mut bool,
    actions: &mut Vec<Action>,
) {
    egui::Window::new("Settings")
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
        .open(open)
        .show(ctx, |ui| {
            ui.set_width(900.0);
            let mut tab = view.tab.min(TABS.len() - 1);
            if kit::tabs(ui, &mut tab, &TABS) {
                actions.push(Action::SetSettingsTab(tab));
            }
            kit::rule(ui);
            ui.add_space(6.0);
            // A tab is as tall as it needs to be, but the window does not shrink and grow under the pointer, and on a
            // short screen a tab that is too tall scrolls instead of running off it.
            let room = (ctx.content_rect().height() - 190.0).max(240.0);
            ui.set_min_height(540.0_f32.min(room));
            egui::ScrollArea::vertical()
                .max_height(room)
                .auto_shrink([false, true])
                .show(ui, |ui| match tab {
                    0 => interface_tab(ui, view, actions),
                    1 => sound_tab(ui, view, actions),
                    2 => graphics_tab(ui, view.settings.graphics, actions),
                    3 => controls_tab(ui, view, actions),
                    4 => controller_tab(ui, view, actions),
                    5 => accessibility_tab(ui, view, actions),
                    _ => game_tab(ui, view.settings.behaviour, actions),
                });
        });
}

fn note(ui: &mut egui::Ui, text: &str) {
    ui.label(egui::RichText::new(text).color(theme::text_dim()));
}

fn interface_tab(ui: &mut egui::Ui, view: &View<'_>, actions: &mut Vec<Action>) {
    note(
        ui,
        "How the game looks. It is remembered for every campaign.",
    );
    ui.add_space(8.0);
    ui.columns(2, |columns| {
        menus::look_column(&mut columns[0], view.interface, view.scenario, actions);
        menus::map_column(&mut columns[1], view.interface, actions);
    });
}

fn accessibility_tab(ui: &mut egui::Ui, view: &View<'_>, actions: &mut Vec<Action>) {
    note(ui, "Ways to make the game easier to see and use.");
    ui.add_space(8.0);
    colour_vision_section(ui, view.interface, actions);
}

/// Colourblind mode: a switch, the kind, and a strip showing how some colours are changed.
fn colour_vision_section(
    ui: &mut egui::Ui,
    interface: theme::Interface,
    actions: &mut Vec<Action>,
) {
    use moc_render::colour_vision::{self, Vision};

    ui.label(
        egui::RichText::new("Colourblind mode")
            .font(theme::display(20.0))
            .color(theme::text()),
    );
    ui.add_space(4.0);
    let mut on = interface.colourblind;
    if ui
        .checkbox(&mut on, "Adapt the colours of the interface and the map")
        .changed()
    {
        actions.push(Action::SetColourblind(on));
    }
    note(
        ui,
        "Colours that look alike to you are pulled apart, on the map and in the panels. Choose the kind that fits you.",
    );
    ui.add_space(6.0);
    ui.add_enabled_ui(interface.colourblind, |ui| {
        for vision in Vision::ALL {
            let picked = interface.vision == vision;
            if ui
                .selectable_label(picked, format!("{}: {}", vision.name(), vision.blurb()))
                .clicked()
            {
                actions.push(Action::SetVision(vision));
            }
        }
    });

    // The same colours, as they are (above) and as they are shown with this setting (below).
    ui.add_space(8.0);
    let samples: [[u8; 3]; 8] = [
        [200, 40, 40],
        [230, 140, 40],
        [230, 210, 50],
        [40, 160, 60],
        [40, 150, 140],
        [40, 80, 200],
        [170, 60, 170],
        [128, 128, 128],
    ];
    let shown = interface.effective_vision();
    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            ui.add_sized(
                [110.0, 20.0],
                egui::Label::new(
                    egui::RichText::new("As they are")
                        .small()
                        .color(theme::text_dim()),
                ),
            );
            ui.add_sized(
                [110.0, 20.0],
                egui::Label::new(
                    egui::RichText::new("As shown")
                        .small()
                        .color(theme::text_dim()),
                ),
            );
        });
        for sample in samples {
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                for adapted in [false, true] {
                    let rgb = if adapted {
                        colour_vision::adapt_srgb8_for(shown, sample)
                    } else {
                        sample
                    };
                    let (rect, _) =
                        ui.allocate_exact_size(egui::vec2(46.0, 18.0), egui::Sense::hover());
                    ui.painter().rect_filled(
                        rect,
                        egui::CornerRadius::same(3),
                        egui::Color32::from_rgb(rgb[0], rgb[1], rgb[2]),
                    );
                }
            });
        }
    });
}

fn sound_tab(ui: &mut egui::Ui, view: &View<'_>, actions: &mut Vec<Action>) {
    note(
        ui,
        "How loud the game is. It is remembered for every campaign.",
    );
    ui.add_space(8.0);
    let volumes = view.volumes;
    let mut changed = volumes;
    ui.spacing_mut().slider_width = 320.0;
    egui::Grid::new("sound_volumes")
        .num_columns(2)
        .spacing([18.0, 8.0])
        .show(ui, |ui| {
            let row = |ui: &mut egui::Ui, name: &str, value: &mut f32, hint: Option<&str>| {
                ui.label(egui::RichText::new(name).color(theme::text()));
                ui.vertical(|ui| {
                    let mut percent = *value * 100.0;
                    if ui
                        .add(
                            egui::Slider::new(&mut percent, 0.0..=100.0)
                                .suffix("%")
                                .fixed_decimals(0),
                        )
                        .changed()
                    {
                        *value = percent / 100.0;
                    }
                    if let Some(hint) = hint {
                        ui.label(egui::RichText::new(hint).small().color(theme::text_dim()));
                    }
                });
                ui.end_row();
            };
            row(ui, "Master", &mut changed.master, None);
            row(ui, "Music", &mut changed.music, None);
            row(
                ui,
                "Sound effects",
                &mut changed.effects,
                Some("Nothing makes a sound yet; kept for when it does."),
            );
            row(
                ui,
                "Interface",
                &mut changed.interface,
                Some("Clicks and chimes of the menus, likewise."),
            );
        });
    if changed != volumes {
        actions.push(Action::SetVolumes(changed));
    }

    ui.add_space(12.0);
    kit::rule(ui);
    ui.add_space(8.0);
    if !view.music_available {
        note(
            ui,
            "There is no music to play: no sound device was found, or no tracks are installed.",
        );
    } else if let Some(credit) = &view.playing {
        ui.label(
            egui::RichText::new("Now playing")
                .small()
                .color(theme::text_dim()),
        );
        ui.label(egui::RichText::new(credit).color(theme::text()));
        ui.add_space(4.0);
        if ui.button("Next track").clicked() {
            actions.push(Action::SkipTrack);
        }
    } else {
        note(ui, "Starting the next track\u{2026}");
    }
}

fn frame_rate_label(fps: u32) -> String {
    if fps == 0 {
        "Unlimited".to_owned()
    } else {
        format!("{fps}")
    }
}

fn graphics_tab(ui: &mut egui::Ui, graphics: Graphics, actions: &mut Vec<Action>) {
    note(
        ui,
        "How the game is drawn. A lower frame rate cap saves power and keeps a laptop cool.",
    );
    ui.add_space(8.0);
    let mut changed = graphics;

    ui.label(egui::RichText::new("Frame rate cap").strong());
    ui.horizontal_wrapped(|ui| {
        for fps in FRAME_RATE_CHOICES {
            if ui
                .selectable_label(graphics.max_fps == fps, frame_rate_label(fps))
                .clicked()
            {
                changed.max_fps = fps;
            }
        }
    });
    ui.add_space(10.0);

    ui.checkbox(&mut changed.vsync, "Vertical sync")
        .on_hover_text(
            "Wait for the screen before showing a frame. It stops tearing and caps the frame rate at the screen's own; \
             turn it off to draw as fast as the cap allows.",
        );
    ui.checkbox(&mut changed.fullscreen, "Full screen")
        .on_hover_text("Fill the screen without a window around the game.");
    ui.add_space(10.0);

    ui.label(egui::RichText::new("Size of the interface").strong());
    ui.horizontal_wrapped(|ui| {
        for scale in [0.75_f32, 0.9, 1.0, 1.25, 1.5, 1.75, 2.0] {
            if ui
                .selectable_label(
                    (graphics.ui_scale - scale).abs() < 0.01,
                    format!("{:.0}%", scale * 100.0),
                )
                .clicked()
            {
                changed.ui_scale = scale;
            }
        }
    });
    ui.add_space(4.0);
    note(ui, "Larger is easier to read on a big or distant screen.");

    if changed != graphics {
        actions.push(Action::SetGraphics(changed));
    }
}

fn key_button(ui: &mut egui::Ui, text: String, waiting: bool) -> egui::Response {
    let button = egui::Button::new(egui::RichText::new(text).color(if waiting {
        theme::accent_hi()
    } else {
        theme::text()
    }))
    .min_size(egui::vec2(96.0, 24.0))
    .stroke(egui::Stroke::new(
        if waiting { 1.5 } else { 1.0 },
        if waiting {
            theme::accent()
        } else {
            theme::border()
        },
    ));
    ui.add(button)
}

fn controls_tab(ui: &mut egui::Ui, view: &View<'_>, actions: &mut Vec<Action>) {
    note(
        ui,
        "Click a key to change it, then press the new one (Escape gives up). Right-click clears it. \
         Each bind has two places, and a key does one thing. Buttons of a controller or joystick are on the next tab.",
    );
    ui.add_space(8.0);

    let keys = &view.settings.keys;
    let half = Bind::ALL.len().div_ceil(2);
    ui.columns(2, |columns| {
        for (column, binds) in columns.iter_mut().zip(Bind::ALL.chunks(half)) {
            egui::Grid::new(column.next_auto_id())
                .num_columns(3)
                .spacing([10.0, 6.0])
                .show(column, |ui| {
                    for bind in binds {
                        ui.allocate_ui_with_layout(
                            egui::vec2(170.0, 24.0),
                            egui::Layout::left_to_right(egui::Align::Center),
                            |ui| {
                                ui.label(egui::RichText::new(bind.label()).color(theme::text()));
                            },
                        );
                        for (slot, key) in keys.of(*bind).into_iter().enumerate() {
                            let waiting = view.rebinding == Some(Rebind::Key(*bind, slot));
                            let text = if waiting {
                                "Press a key\u{2026}".to_owned()
                            } else {
                                key.and_then(key_name).unwrap_or("\u{2014}").to_owned()
                            };
                            let response = key_button(ui, text, waiting);
                            if response.clicked() {
                                actions.push(Action::Rebind(*bind, slot));
                            }
                            if response.secondary_clicked() {
                                actions.push(Action::ClearBind(*bind, slot));
                            }
                        }
                        ui.end_row();
                    }
                });
        }
    });

    ui.add_space(8.0);
    note(
        ui,
        "Fixed: Escape opens the menu, and the backquote key (`) opens the console.",
    );
    ui.add_space(6.0);
    if ui.button("Reset keys to the usual").clicked() {
        actions.push(Action::ResetKeys);
    }

    ui.add_space(10.0);
    kit::rule(ui);
    ui.add_space(8.0);
    let behaviour = view.settings.behaviour;
    let mut changed = behaviour;
    ui.spacing_mut().slider_width = 260.0;
    egui::Grid::new("map_speeds")
        .num_columns(2)
        .spacing([18.0, 8.0])
        .show(ui, |ui| {
            for (name, value) in [
                ("Map speed with the keys", &mut changed.pan_speed),
                ("Zoom with the wheel", &mut changed.zoom_speed),
            ] {
                ui.label(egui::RichText::new(name).color(theme::text()));
                let mut percent = *value * 100.0;
                if ui
                    .add(
                        egui::Slider::new(&mut percent, 25.0..=300.0)
                            .suffix("%")
                            .fixed_decimals(0),
                    )
                    .changed()
                {
                    *value = percent / 100.0;
                }
                ui.end_row();
            }
        });
    if changed != behaviour {
        actions.push(Action::SetBehaviour(changed));
    }
}

fn controller_tab(ui: &mut egui::Ui, view: &View<'_>, actions: &mut Vec<Action>) {
    if view.pads.is_empty() {
        note(
            ui,
            "No controller or joystick found. Plug one in and it is picked up at once; nothing needs restarting.",
        );
    } else {
        ui.label(
            egui::RichText::new(format!("Connected: {}", view.pads.join(", ")))
                .color(theme::good()),
        );
    }
    note(
        ui,
        "A controller works in the menus too: the second stick moves a pointer, the click button clicks, and the D-pad \
         moves from one button to the next. Click a button below, then press the one you want. Right-click clears it.",
    );
    ui.add_space(8.0);

    let keys = &view.settings.keys;
    let half = Bind::ALL.len().div_ceil(2);
    ui.columns(2, |columns| {
        for (column, binds) in columns.iter_mut().zip(Bind::ALL.chunks(half)) {
            egui::Grid::new(column.next_auto_id())
                .num_columns(2)
                .spacing([10.0, 6.0])
                .show(column, |ui| {
                    for bind in binds {
                        ui.allocate_ui_with_layout(
                            egui::vec2(190.0, 24.0),
                            egui::Layout::left_to_right(egui::Align::Center),
                            |ui| {
                                ui.label(egui::RichText::new(bind.label()).color(theme::text()));
                            },
                        );
                        let waiting = view.rebinding == Some(Rebind::Pad(*bind));
                        let text = if waiting {
                            "Press a button\u{2026}".to_owned()
                        } else {
                            keys.pad_of(*bind)
                                .map_or_else(|| "\u{2014}".to_owned(), |button| button.label())
                        };
                        let response = key_button(ui, text, waiting);
                        if response.clicked() {
                            actions.push(Action::RebindPad(*bind));
                        }
                        if response.secondary_clicked() {
                            actions.push(Action::ClearPad(*bind));
                        }
                        ui.end_row();
                    }
                });
        }
    });

    ui.add_space(10.0);
    kit::rule(ui);
    ui.add_space(8.0);
    let pad = view.settings.pad;
    let mut changed = pad;
    ui.columns(2, |columns| {
        let ui = &mut columns[0];
        ui.spacing_mut().slider_width = 180.0;
        egui::Grid::new("pad_sliders")
            .num_columns(2)
            .spacing([14.0, 6.0])
            .show(ui, |ui| {
                for (name, value, low, high) in [
                    ("Dead zone", &mut changed.deadzone, 0.0, 0.5),
                    ("Stick moves the map", &mut changed.pan_speed, 0.25, 3.0),
                    ("Stick moves the pointer", &mut changed.pointer_speed, 0.25, 3.0),
                ] {
                    ui.label(egui::RichText::new(name).color(theme::text()));
                    let mut percent = *value * 100.0;
                    if ui
                        .add(
                            egui::Slider::new(&mut percent, low * 100.0..=high * 100.0)
                                .suffix("%")
                                .fixed_decimals(0),
                        )
                        .changed()
                    {
                        *value = percent / 100.0;
                    }
                    ui.end_row();
                }
            });
        ui.checkbox(&mut changed.invert_y, "Push up to move the map down");

        let ui = &mut columns[1];
        note(
            ui,
            "Axes. A pad the game knows needs nothing here. For a joystick or flight stick, click one and move the axis you want.",
        );
        egui::Grid::new("pad_axes")
            .num_columns(2)
            .spacing([14.0, 6.0])
            .show(ui, |ui| {
                for (index, name) in PadSettings::AXIS_NAMES.iter().enumerate() {
                    ui.label(egui::RichText::new(*name).color(theme::text()));
                    let waiting = view.rebinding == Some(Rebind::Axis(index));
                    let text = if waiting {
                        "Move the axis\u{2026}".to_owned()
                    } else {
                        pad.axes[index].label()
                    };
                    if key_button(ui, text, waiting).clicked() {
                        actions.push(Action::RebindAxis(index));
                    }
                    ui.end_row();
                }
            });
    });
    if changed != pad {
        actions.push(Action::SetPad(changed));
    }
}

fn game_tab(ui: &mut egui::Ui, behaviour: Behaviour, actions: &mut Vec<Action>) {
    note(ui, "How the game runs.");
    ui.add_space(8.0);
    let mut changed = behaviour;
    ui.checkbox(
        &mut changed.pause_when_unfocused,
        "Pause when the window loses focus",
    )
    .on_hover_text(
        "The clock stops when you switch to another program, so nothing happens while you are away.",
    );
    ui.add_space(14.0);
    kit::rule(ui);
    ui.add_space(8.0);
    ui.label(egui::RichText::new("Age").strong());
    let mut adult = behaviour.adult == Some(true);
    if ui
        .checkbox(&mut adult, "I am 18 or older: show 18+ content")
        .changed()
    {
        changed.adult = Some(adult);
    }
    note(
        ui,
        "Some famous paintings in the game, and some features of it, include material for adults. Leave this off \
         and none of it is shown.",
    );
    if changed != behaviour {
        actions.push(Action::SetBehaviour(changed));
    }
}

/// Asked once, the first time the game is opened: whether the player is an adult, which decides if the title screen
/// may show paintings with nudity. The answer is kept, and can be changed in Settings.
pub fn age_prompt(ctx: &egui::Context, behaviour: Behaviour, actions: &mut Vec<Action>) {
    egui::Window::new("Before you begin")
        .collapsible(false)
        .resizable(false)
        .title_bar(true)
        .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
        .show(ctx, |ui| {
            ui.set_width(480.0);
            ui.label(
                egui::RichText::new(
                    "Some of the famous paintings in this game, and some of its features, include 18+ material. \
                     If you are 18 or older, you can choose to see it. If you would rather not, or if you are \
                     under 18, choose under 18 and it will not be shown.",
                )
                .color(theme::text()),
            );
            ui.add_space(8.0);
            ui.label(
                egui::RichText::new("Are you 18 or older?")
                    .font(theme::strong(16.0))
                    .color(theme::text()),
            );
            note(ui, "You can change your answer later in Settings, under Game.");
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                if kit::button_primary(ui, "I am 18 or older").clicked() {
                    actions.push(Action::SetBehaviour(Behaviour {
                        adult: Some(true),
                        ..behaviour
                    }));
                }
                if ui.button("I am under 18").clicked() {
                    actions.push(Action::SetBehaviour(Behaviour {
                        adult: Some(false),
                        ..behaviour
                    }));
                }
            });
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_tab_draws_and_none_acts_on_its_own() {
        let ctx = egui::Context::default();
        theme::install(&ctx);
        let settings = Settings::default();
        for tab in 0..TABS.len() {
            for rebinding in [
                None,
                Some(Rebind::Key(Bind::PanLeft, 1)),
                Some(Rebind::Pad(Bind::Select)),
                Some(Rebind::Axis(2)),
            ] {
                let mut view = View {
                    tab,
                    interface: theme::Interface::default(),
                    scenario: None,
                    volumes: Volumes::default(),
                    playing: Some("A track \u{2014} someone, somewhere".to_owned()),
                    music_available: true,
                    settings: &settings,
                    pads: &["Test pad".to_owned()],
                    rebinding,
                };
                let mut actions = Vec::new();
                let mut open = true;
                // Twice, since egui lays out on the second pass what it measured on the first.
                for _ in 0..2 {
                    let _ = ctx.run_ui(egui::RawInput::default(), |ui| {
                        window(ui.ctx(), &mut view, &mut open, &mut actions);
                    });
                }
                assert!(open);
                assert!(
                    actions.is_empty(),
                    "tab {tab} did something unasked: {actions:?}"
                );
            }
        }
    }
}
