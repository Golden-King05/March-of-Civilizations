//! The in-game overlay: the top bar, the pause menu and the save dialog.

use moc_core::{Speed, save};
use moc_map::ProvinceId;

use super::{Action, format_population, theme};
use crate::session::{GameSession, SelectionDetails};

/// Share of the window width the province sidebar takes.
const SIDEBAR_FRACTION: f32 = 3.0 / 8.0;

/// Bounds on that width, so the sidebar stays usable on a small window and
/// does not swallow an ultrawide one.
const SIDEBAR_MIN: f32 = 320.0;
const SIDEBAR_MAX: f32 = 900.0;

/// Transient state of the province sidebar.
///
/// Only the in-progress rename lives here. Everything the sidebar displays is
/// read from the session, so closing and reopening it shows current facts
/// rather than a stale snapshot.
#[derive(Debug, Default)]
pub struct Sidebar {
    /// The name being typed, and the province it belongs to. Holding the id
    /// means selecting a different province while renaming abandons the edit
    /// rather than silently applying it to the wrong province.
    editing: Option<(ProvinceId, String)>,
}

impl Sidebar {
    /// Abandons any in-progress rename.
    pub fn cancel_edit(&mut self) {
        self.editing = None;
    }

    fn is_editing(&self, province: ProvinceId) -> bool {
        matches!(self.editing, Some((id, _)) if id == province)
    }
}

/// Which modal dialog is open over the world view, if any.
#[derive(Debug, Default, PartialEq)]
pub enum Dialog {
    #[default]
    None,
    /// The escape menu.
    Paused,
    /// Naming a save. Carries the text being edited; empty means the dialog
    /// has not prefilled it from the session yet.
    Save { name: String },
}

/// Draws the whole in-game overlay.
///
/// A thin dispatcher over each panel's own state, one parameter apiece rather
/// than a bundling struct — there is no shared behaviour between them for a
/// struct to earn its keep, so `too_many_arguments` is allowed rather than
/// worked around.
#[allow(clippy::too_many_arguments)]
pub fn draw(
    ui: &mut egui::Ui,
    session: &GameSession,
    dialog: &mut Dialog,
    sidebar: &mut Sidebar,
    tech_screen: &mut super::tech::TechScreen,
    console: &mut super::console::Console,
    bar: &mut super::commandbar::CommandBar,
    status: Option<&str>,
    actions: &mut Vec<Action>,
) {
    // Panels attach to the surrounding `Ui`; toasts and dialogs float above
    // everything and attach to the context.
    let ctx = ui.ctx().clone();

    // First, so the names sit on the background layer under every panel.
    crate::culture_labels::draw(&ctx, session);
    top_bar(ui, session, dialog, actions);
    // Before the sidebar: the bar and anything it has open are bottom panels,
    // and a side panel added first would run the full height of the window and
    // sit over them.
    super::commandbar::draw(ui, session, bar, actions);
    // Before the sidebar and the tech screen: both of those are side panels
    // or a central panel too, and a `CentralPanel` — which the tech screen
    // is — must always be the last one added.
    super::console::draw(ui, console, actions);
    if let Some(details) = session.selection_details() {
        province_sidebar(ui, sidebar, &details, actions);
    } else {
        // Nothing selected: drop any half-finished rename rather than having it
        // reappear against the next province clicked.
        sidebar.cancel_edit();
    }
    super::tech::draw(ui, session, tech_screen, actions);
    if let Some(message) = status {
        status_toast(&ctx, message);
    }
    match dialog {
        Dialog::None => {}
        Dialog::Paused => pause_menu(&ctx, dialog, actions),
        Dialog::Save { .. } => save_dialog(&ctx, session, dialog, actions),
    }
}

fn top_bar(
    ui: &mut egui::Ui,
    session: &GameSession,
    dialog: &mut Dialog,
    actions: &mut Vec<Action>,
) {
    // Tall enough for the two-line date readout: the date at 18pt over the
    // campaign length at 12pt, plus the frame's margins.
    egui::Panel::top("top bar")
        .exact_size(58.0)
        .frame(
            egui::Frame::new()
                .fill(theme::PANEL)
                .inner_margin(egui::Margin::symmetric(14, 6))
                .stroke(egui::Stroke::new(1.0, theme::BORDER)),
        )
        .show(ui, |ui| {
            ui.horizontal_centered(|ui| {
                if ui
                    .add_sized([40.0, 34.0], egui::Button::new("☰"))
                    .on_hover_text("Menu (Esc)")
                    .clicked()
                {
                    *dialog = Dialog::Paused;
                }

                ui.separator();
                nation_readout(ui, session);
                ui.separator();
                if ui
                    .add_sized([44.0, 30.0], egui::Button::new("Tech"))
                    .on_hover_text("Technology (T)")
                    .clicked()
                {
                    actions.push(Action::ToggleTechScreen);
                }

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    speed_controls(ui, session, actions);
                    ui.separator();
                    date_readout(ui, session);
                });
            });
        });
}

fn nation_readout(ui: &mut egui::Ui, session: &GameSession) {
    match session.state.player_country() {
        Some(country) => {
            let [r, g, b] = country.color.0;
            // A colour swatch matching the country's map colour, so the top bar
            // and the political map agree at a glance.
            let (rect, _) = ui.allocate_exact_size(egui::vec2(16.0, 16.0), egui::Sense::hover());
            ui.painter().rect_filled(
                rect,
                egui::CornerRadius::same(3),
                egui::Color32::from_rgb(r, g, b),
            );
            ui.label(egui::RichText::new(&country.name).size(17.0).strong())
                .on_hover_text(format!(
                    "{}\nPopulation {}",
                    country.tag,
                    format_population(country.population)
                ));
        }
        None => {
            ui.label(
                egui::RichText::new("Observer")
                    .size(17.0)
                    .color(theme::TEXT_DIM)
                    .italics(),
            );
        }
    }
}

fn date_readout(ui: &mut egui::Ui, session: &GameSession) {
    let date = session.state.date;
    ui.vertical(|ui| {
        // The two lines are one readout, so they sit tight against each other
        // rather than taking the default gap between separate widgets.
        ui.spacing_mut().item_spacing.y = 0.0;
        ui.label(
            egui::RichText::new(date.to_long_string())
                .size(18.0)
                .color(theme::ACCENT)
                .strong(),
        );
        ui.label(
            egui::RichText::new(if session.state.is_finished() {
                "Campaign ended".to_owned()
            } else {
                super::format_playtime(session.state.days_elapsed)
            })
            .size(12.0)
            .color(theme::TEXT_DIM),
        );
    });
}

fn speed_controls(ui: &mut egui::Ui, session: &GameSession, actions: &mut Vec<Action>) {
    let clock = &session.state.clock;

    // Highest speed on the right, matching the direction the numbers run.
    for level in (1..=5u8).rev() {
        let speed = Speed::from_level(level);
        let active = clock.speed() == speed;
        if ui
            .add_sized(
                [30.0, 30.0],
                egui::Button::selectable(active, level.to_string()),
            )
            .on_hover_text(format!("Speed {level}"))
            .clicked()
        {
            actions.push(Action::SetSpeed(speed));
        }
    }

    let (glyph, tooltip) = if clock.is_paused() {
        ("▶", "Resume (Space)")
    } else {
        ("⏸", "Pause (Space)")
    };
    if ui
        .add_sized([40.0, 32.0], egui::Button::new(glyph))
        .on_hover_text(tooltip)
        .clicked()
    {
        actions.push(Action::TogglePause);
    }
}

/// The province sidebar: the name and everything known about the selection.
///
/// A panel rather than a floating window, so it claims its own space and the
/// map is never hidden behind something the player has to move out of the way.
fn province_sidebar(
    ui: &mut egui::Ui,
    sidebar: &mut Sidebar,
    details: &SelectionDetails<'_>,
    actions: &mut Vec<Action>,
) {
    // The root `Ui` still spans the full window width here — the top bar only
    // claimed height from it — so this is the window's width, not what is left.
    let width = sidebar_width(ui.max_rect().width());

    egui::Panel::left("province sidebar")
        .exact_size(width)
        .frame(
            egui::Frame::new()
                .fill(theme::PANEL)
                .inner_margin(egui::Margin::symmetric(18, 16))
                .stroke(egui::Stroke::new(1.0, theme::BORDER)),
        )
        .show(ui, |ui| {
            sidebar_header(ui, sidebar, details, actions);
            ui.add_space(6.0);
            ui.separator();
            ui.add_space(8.0);

            egui::ScrollArea::vertical()
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    sidebar_body(ui, details);
                });
        });
}

/// How wide the sidebar should be for a given window width.
fn sidebar_width(window_width: f32) -> f32 {
    (window_width * SIDEBAR_FRACTION).clamp(SIDEBAR_MIN, SIDEBAR_MAX)
}

/// The name, the rename control, and the close button.
fn sidebar_header(
    ui: &mut egui::Ui,
    sidebar: &mut Sidebar,
    details: &SelectionDetails<'_>,
    actions: &mut Vec<Action>,
) {
    ui.horizontal(|ui| {
        ui.label(
            egui::RichText::new("Province")
                .size(12.0)
                .color(theme::TEXT_DIM),
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            // Plain words rather than symbols: egui's bundled fonts do not
            // cover most of the icon glyphs, and a missing one renders as an
            // empty box.
            if ui
                .add_sized([64.0, 24.0], egui::Button::new("Close"))
                .on_hover_text("Close the province panel")
                .clicked()
            {
                actions.push(Action::ClearSelection);
            }
        });
    });

    if sidebar.is_editing(details.province) {
        rename_editor(ui, sidebar, details, actions);
        return;
    }

    ui.horizontal(|ui| {
        ui.label(
            egui::RichText::new(details.name)
                .size(26.0)
                .color(theme::TEXT)
                .strong(),
        );
        if ui
            .add_sized([80.0, 28.0], egui::Button::new("Rename"))
            .on_hover_text("Give this province a name for this campaign")
            .clicked()
        {
            sidebar.editing = Some((details.province, details.name.to_owned()));
        }
    });

    if details.renamed {
        ui.label(
            egui::RichText::new(format!(
                "Renamed this campaign — was “{}”",
                details.original
            ))
            .size(12.0)
            .color(theme::TEXT_DIM)
            .italics(),
        );
    }
}

/// The name field shown while renaming.
fn rename_editor(
    ui: &mut egui::Ui,
    sidebar: &mut Sidebar,
    details: &SelectionDetails<'_>,
    actions: &mut Vec<Action>,
) {
    let Some((province, text)) = sidebar.editing.as_mut() else {
        return;
    };
    let province = *province;

    let field = ui.add(
        egui::TextEdit::singleline(text)
            .desired_width(f32::INFINITY)
            .font(egui::FontId::proportional(22.0))
            .hint_text("Province name"),
    );
    // Focus the field the moment the editor opens, but only while nothing else
    // holds focus, or it would fight the buttons below for it.
    if ui.memory(|memory| memory.focused().is_none()) {
        field.request_focus();
    }

    let submitted = ui.input(|input| input.key_pressed(egui::Key::Enter));
    let cancelled = ui.input(|input| input.key_pressed(egui::Key::Escape));

    let mut finish = None;
    ui.horizontal(|ui| {
        if ui.button("Save").clicked() || submitted {
            finish = Some(Some(text.clone()));
        }
        if ui.button("Cancel").clicked() || cancelled {
            finish = Some(None);
        }
        // Only offered once a rename exists, so it is never a no-op button.
        if details.renamed
            && ui
                .button("Reset")
                .on_hover_text("Restore the map's own name")
                .clicked()
        {
            finish = Some(Some(String::new()));
        }
    });

    if let Some(outcome) = finish {
        if let Some(name) = outcome {
            actions.push(Action::RenameProvince(province, name));
        }
        sidebar.editing = None;
    }
}

/// Everything below the name. The place per-province simulation data will go.
fn sidebar_body(ui: &mut egui::Ui, details: &SelectionDetails<'_>) {
    population(ui, details);
    ui.add_space(14.0);

    fact(ui, "State", details.state);
    fact(ui, "Region", details.region);
    fact(ui, "Continent", details.continent);
    if let Some(country) = details.country {
        fact(ui, "Country", country);
    }
    fact(
        ui,
        "Terrain",
        if details.is_water { "Water" } else { "Land" },
    );
    fact(
        ui,
        "Position",
        &format!("{:.2}°, {:.2}°", details.center[1], details.center[0]),
    );
    fact(ui, "Borders", &details.neighbours.to_string());
    // A capital is not decoration: it is one Public Works that nobody built,
    // and the only reason a holding with nothing standing can build anything.
    let seat = match (
        details.industry.country_capital,
        details.industry.state_capital,
    ) {
        (true, true) => Some("National and state"),
        (true, false) => Some("National"),
        (false, true) => Some("State"),
        (false, false) => None,
    };
    if let Some(seat) = seat {
        fact(ui, "Capital", seat);
    }

    cultures(ui, details);
    languages(ui, details);
    industry(ui, details);
}

/// What they speak.
///
/// Its own list, because a language belongs to the people in a place and not to their culture: the
/// province's Cherokee may be mostly English-speaking, and the Mexican Americans of one county
/// speak more Spanish than those of the next.
fn languages(ui: &mut egui::Ui, details: &SelectionDetails<'_>) {
    if details.languages.is_empty() {
        return;
    }
    ui.add_space(14.0);
    ui.label(
        egui::RichText::new("LANGUAGES")
            .size(11.0)
            .color(theme::ACCENT)
            .strong(),
    );
    ui.add_space(4.0);
    for share in &details.languages {
        ui.horizontal(|ui| {
            ui.label(
                egui::RichText::new(&share.name)
                    .size(13.0)
                    .color(if share.placeholder {
                        theme::TEXT_DIM
                    } else {
                        theme::TEXT
                    })
                    .italics(),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(
                    egui::RichText::new(format_population(share.people))
                        .size(13.0)
                        .color(theme::TEXT_DIM),
                );
            });
        });
    }
}

/// Who lives here.
///
/// At the state's grain, because that is where the distribution is authored: a
/// hundred Miami in Indiana are a fact about Indiana, and putting them in one
/// township would be inventing detail the file does not have.
fn cultures(ui: &mut egui::Ui, details: &SelectionDetails<'_>) {
    if details.cultures.is_empty() {
        return;
    }
    ui.add_space(14.0);
    ui.label(
        egui::RichText::new("PEOPLE")
            .size(11.0)
            .color(theme::ACCENT)
            .strong(),
    );
    ui.add_space(4.0);
    for share in &details.cultures {
        ui.horizontal(|ui| {
            ui.label(
                egui::RichText::new(&share.name)
                    .size(13.0)
                    // The placeholder is dimmed and named for what it is, so
                    // nobody mistakes "Unwritten" for a people.
                    .color(if share.placeholder {
                        theme::TEXT_DIM
                    } else {
                        theme::TEXT
                    })
                    .italics(),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(
                    egui::RichText::new(format_population(share.people))
                        .size(13.0)
                        .color(theme::TEXT_DIM),
                );
            });
        });
        if !share.languages.is_empty() {
            ui.label(
                egui::RichText::new(format!("    {}", share.languages.join(", ")))
                    .size(11.0)
                    .color(theme::TEXT_DIM),
            );
        }
    }
}

/// What can be built here, and how much of it already is.
///
/// The pools shown are the *holding's* — this province's state as held by
/// whoever holds this province — rather than the state's whole endowment. In
/// an undivided state the two are the same; in a divided one, showing the
/// state's total would be showing a player capacity that belongs to somebody
/// else.
fn industry(ui: &mut egui::Ui, details: &SelectionDetails<'_>) {
    let industry = &details.industry;
    ui.add_space(16.0);
    ui.label(
        egui::RichText::new("Industry")
            .size(13.0)
            .color(theme::TEXT_DIM),
    );
    ui.add_space(4.0);

    if !industry.climate.is_empty() {
        fact(ui, "Climate", &industry.climate);
    }
    fact(
        ui,
        "Productive land",
        &format!(
            "{} / {}",
            industry.land_used, industry.pools.productive_land
        ),
    );
    fact(
        ui,
        "Marine space",
        &if industry.pools.marine_space == 0 {
            "landlocked".to_owned()
        } else {
            format!("{} / {}", industry.marine_used, industry.pools.marine_space)
        },
    );
    fact(
        ui,
        "Can farm",
        &format!("{} crops, {} herds", industry.crops, industry.pastures),
    );

    ui.add_space(8.0);
    if industry.deposits.is_empty() {
        ui.label(
            egui::RichText::new("Nothing under this province.")
                .size(13.0)
                .color(theme::TEXT_DIM)
                .italics(),
        );
    } else {
        for (good, size, access) in &industry.deposits {
            // How it lies decides which mine can work it, so it is worth saying.
            let how = match access.as_str() {
                "surface" => ", surface only",
                "underground" => ", underground only",
                _ => "",
            };
            fact(ui, &pretty(good), &format!("size {size}{how}"));
        }
    }
}

/// Turns a good's key into something readable, for a panel that has no
/// catalogue to look the display name up in.
fn pretty(key: &str) -> String {
    let mut out = String::with_capacity(key.len());
    for (index, word) in key.split('_').enumerate() {
        if index > 0 {
            out.push(' ');
        }
        let mut characters = word.chars();
        if let Some(first) = characters.next() {
            out.extend(first.to_uppercase());
            out.push_str(characters.as_str());
        }
    }
    out
}

/// The province's population, and its share of everything it belongs to.
///
/// The shares are the point. A bare head-count says little; the same number
/// shown as a fraction of its state, its country and its continent is what
/// tells a player whether they have just clicked on a backwater or on the
/// province the whole country hangs off.
fn population(ui: &mut egui::Ui, details: &SelectionDetails<'_>) {
    let people = details.population;

    ui.label(
        egui::RichText::new("Population")
            .size(13.0)
            .color(theme::TEXT_DIM),
    );
    ui.label(
        egui::RichText::new(format_population(people.province))
            .size(30.0)
            .color(theme::TEXT)
            .strong(),
    );

    if people.province == 0 {
        ui.label(
            egui::RichText::new(if details.is_water {
                "Nobody lives at sea."
            } else {
                "Uninhabited on this map."
            })
            .size(12.0)
            .color(theme::TEXT_DIM)
            .italics(),
        );
        return;
    }

    ui.add_space(6.0);
    share(ui, "of", details.state, people.province, people.state);
    if let Some(total) = people.country {
        let name = details.country.unwrap_or("its country");
        share(ui, "of", name, people.province, total);
    }
    share(ui, "of", details.region, people.province, people.region);
    share(
        ui,
        "of",
        details.continent,
        people.province,
        people.continent,
    );
    share(ui, "of", "the world", people.province, people.world);

    if let Some(schooling) = &details.schooling {
        ui.add_space(6.0);
        let shares: Vec<String> = moc_core::Level::ALL
            .iter()
            .filter(|level| schooling.share[level.index()] >= 0.0005)
            .map(|level| {
                format!(
                    "{} {:.1}%",
                    level.name(),
                    schooling.share[level.index()] * 100.0
                )
            })
            .collect();
        ui.label(
            egui::RichText::new(format!("Schooling — {}", shares.join(", ")))
                .size(12.0)
                .color(theme::TEXT_DIM),
        );
        for school in &schooling.schools {
            ui.label(
                egui::RichText::new(format!(
                    "{}: {} students, {} of {} teachers, {:.0}% efficient",
                    school.level.name(),
                    format_population(school.students.round() as u64),
                    format_population(school.teachers.round() as u64),
                    format_population(school.required.round() as u64),
                    school.efficiency * 100.0
                ))
                .size(11.0)
                .color(theme::TEXT_DIM),
            );
        }
    }

    if details.work.semicontacted > 0 {
        ui.add_space(6.0);
        ui.label(
            egui::RichText::new(format!(
                "Semi-contacted: {} people, self-sufficient, selling what they grow",
                format_population(u64::from(details.work.semicontacted))
            ))
            .size(12.0)
            .color(theme::TEXT_DIM),
        );
    }
    if details.work.uncontacted > 0 {
        ui.add_space(6.0);
        ui.label(
            egui::RichText::new(format!(
                "Uncontacted: {} people, self-sufficient and outside the economy",
                format_population(u64::from(details.work.uncontacted))
            ))
            .size(12.0)
            .color(theme::TEXT_DIM),
        );
    }
    // Homesteads are not built or pulled down; they are where self-sufficient people
    // with no job are working their own land.
    if details.work.self_sufficient > 0.0005 {
        ui.add_space(6.0);
        ui.label(
            egui::RichText::new(format!(
                "Homesteads: {} people ({:.0}% of the province is self-sufficient)",
                format_population(details.work.homesteaders.round() as u64),
                details.work.self_sufficient * 100.0
            ))
            .size(12.0)
            .color(theme::TEXT_DIM),
        );
    }
    // Jobs are this province's: its buildings hire from the people who live here.
    if details.work.jobs > 0.0 {
        ui.add_space(6.0);
        ui.label(
            egui::RichText::new(format!(
                "Jobs: {} filled of {}",
                format_population(details.work.workers.round() as u64),
                format_population(details.work.jobs.round() as u64)
            ))
            .size(12.0)
            .color(theme::TEXT_DIM),
        );
    }
}

/// One `1.4% of Illinois — 12,700,000` row.
fn share(ui: &mut egui::Ui, joiner: &str, name: &str, part: u64, whole: u64) {
    if whole == 0 {
        return;
    }
    let percent = part as f64 / whole as f64 * 100.0;
    ui.horizontal(|ui| {
        ui.label(
            egui::RichText::new(format!("{} {joiner} {name}", percentage(percent)))
                .size(13.0)
                .color(theme::TEXT_DIM),
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(
                egui::RichText::new(format_population(whole))
                    .size(13.0)
                    .color(theme::TEXT_DIM),
            );
        });
    });
}

/// Formats a percentage with enough digits to stay meaningful.
///
/// A province is often a thousandth of its continent, so a fixed one decimal
/// place would render most of this panel as `0.0%`.
fn percentage(value: f64) -> String {
    match value {
        value if value >= 10.0 => format!("{value:.0}%"),
        value if value >= 1.0 => format!("{value:.1}%"),
        value if value >= 0.01 => format!("{value:.2}%"),
        value if value > 0.0 => "<0.01%".to_owned(),
        _ => "0%".to_owned(),
    }
}

/// One labelled row of the sidebar.
fn fact(ui: &mut egui::Ui, label: &str, value: &str) {
    ui.horizontal(|ui| {
        ui.label(egui::RichText::new(label).size(13.0).color(theme::TEXT_DIM));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(egui::RichText::new(value).size(15.0).color(theme::TEXT));
        });
    });
}

fn status_toast(ctx: &egui::Context, message: &str) {
    egui::Area::new(egui::Id::new("status toast"))
        .anchor(egui::Align2::CENTER_BOTTOM, egui::vec2(0.0, -32.0))
        .interactable(false)
        .show(ctx, |ui| {
            egui::Frame::new()
                .fill(theme::PANEL_RAISED)
                .stroke(egui::Stroke::new(1.0, theme::BORDER))
                .corner_radius(egui::CornerRadius::same(6))
                .inner_margin(egui::Margin::symmetric(16, 10))
                .show(ui, |ui| {
                    ui.label(egui::RichText::new(message).size(15.0));
                });
        });
}

fn pause_menu(ctx: &egui::Context, dialog: &mut Dialog, actions: &mut Vec<Action>) {
    let mut close = false;

    egui::Window::new("Menu")
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
        .show(ctx, |ui| {
            ui.set_min_width(240.0);
            ui.vertical_centered_justified(|ui| {
                if ui
                    .add_sized([220.0, 38.0], egui::Button::new("Resume"))
                    .clicked()
                {
                    close = true;
                }
                if ui
                    .add_sized([220.0, 38.0], egui::Button::new("Save Game"))
                    .clicked()
                {
                    // An empty name means "prefill from the session", which the
                    // save dialog does on its first draw.
                    *dialog = Dialog::Save {
                        name: String::new(),
                    };
                }
                if ui
                    .add_sized([220.0, 38.0], egui::Button::new("Load Game"))
                    .clicked()
                {
                    actions.push(Action::ShowLoadGame);
                }
                ui.add_space(8.0);
                if ui
                    .add_sized(
                        [220.0, 38.0],
                        egui::Button::new(
                            egui::RichText::new("Abandon Campaign").color(theme::DANGER),
                        ),
                    )
                    .on_hover_text("Return to the main menu. Unsaved progress is lost.")
                    .clicked()
                {
                    actions.push(Action::AbandonGame);
                }
                if ui
                    .add_sized([220.0, 38.0], egui::Button::new("Quit to Desktop"))
                    .clicked()
                {
                    actions.push(Action::Quit);
                }
            });
        });

    if close {
        *dialog = Dialog::None;
    }
}

fn save_dialog(
    ctx: &egui::Context,
    session: &GameSession,
    dialog: &mut Dialog,
    actions: &mut Vec<Action>,
) {
    let Dialog::Save { name } = dialog else {
        return;
    };
    // The pause menu opens this with an empty name; fill it in on first draw so
    // the dialog does not need to know the session.
    if name.is_empty() {
        *name = session.save_name.clone();
    }

    let mut submit = false;
    let mut cancel = false;

    egui::Window::new("Save Campaign")
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
        .show(ctx, |ui| {
            ui.set_min_width(340.0);
            ui.label("Save name");
            let field = ui.add(
                egui::TextEdit::singleline(name)
                    .desired_width(f32::INFINITY)
                    .hint_text("Campaign name"),
            );
            // Focus the field when the dialog opens, but only while nothing
            // else holds focus — re-requesting it every frame would fight the
            // buttons for it and make Enter impossible to observe.
            if ui.memory(|memory| memory.focused().is_none()) {
                field.request_focus();
            }

            // Validate as the player types, using the same rule the save layer
            // enforces, so an invalid name is caught before the write.
            let validity = save::sanitize_name(name);
            if let Err(problem) = &validity {
                ui.colored_label(theme::DANGER, problem.to_string());
            } else {
                ui.label(
                    egui::RichText::new("Overwrites any existing save with the same name.")
                        .size(12.0)
                        .color(theme::TEXT_DIM),
                );
            }

            ui.add_space(10.0);
            ui.horizontal(|ui| {
                if ui.button("Cancel").clicked() {
                    cancel = true;
                }
                // Enter saves, as long as the name is one the save layer will
                // accept.
                let enter = ui.input(|input| input.key_pressed(egui::Key::Enter));
                let clicked = ui
                    .add_enabled(validity.is_ok(), egui::Button::new("Save"))
                    .clicked();
                if (clicked || enter) && validity.is_ok() {
                    submit = true;
                }
            });
        });

    if submit {
        actions.push(Action::SaveGame(name.clone()));
    }
    if cancel || submit {
        *dialog = Dialog::None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_sidebar_takes_three_eighths_of_a_normal_window() {
        assert_eq!(sidebar_width(1600.0), 600.0);
        assert_eq!(sidebar_width(1920.0), 720.0);
    }

    #[test]
    fn the_sidebar_stays_usable_at_the_extremes() {
        // On a small window three eighths would be too narrow to read, and on
        // an ultrawide it would swallow the map.
        assert_eq!(sidebar_width(640.0), SIDEBAR_MIN);
        assert_eq!(sidebar_width(3440.0), SIDEBAR_MAX);
        // And it never exceeds the window it sits in.
        for width in [400.0, 800.0, 1280.0, 2560.0, 5120.0] {
            assert!(
                sidebar_width(width) <= width,
                "the sidebar is wider than a {width}px window"
            );
        }
    }

    #[test]
    fn renaming_is_tied_to_the_province_it_started_on() {
        // Selecting a different province mid-rename must not apply the typed
        // name to the new one.
        let mut sidebar = Sidebar {
            editing: Some((ProvinceId(7), "Königsberg".to_owned())),
        };

        assert!(sidebar.is_editing(ProvinceId(7)));
        assert!(!sidebar.is_editing(ProvinceId(8)));

        sidebar.cancel_edit();
        assert!(!sidebar.is_editing(ProvinceId(7)));
    }
}
