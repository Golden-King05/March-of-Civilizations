//! The debug console: a backtick-toggled command line for driving the
//! simulation directly.
//!
//! Not part of the game as a player sees it — it exists for testing and
//! content work, the same job a console serves in most engines. Two commands
//! exist so far:
//!
//! - `alltech [tag]` completes a nation's whole technology tree instantly.
//!   With no tag it targets the player's own country.
//! - `provinceselector` toggles a tool for picking provinces off the map by
//!   clicking them — highlighted in blue — and copying their ids as a
//!   comma-separated list, for filing a bug against a specific province or
//!   authoring map content that needs one.

use std::collections::BTreeSet;

use moc_core::CountryTag;
use moc_map::ProvinceId;

use super::{Action, theme};
use crate::session::GameSession;

/// One line of console output.
#[derive(Debug, Clone)]
struct ConsoleLine {
    text: String,
    kind: LineKind,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LineKind {
    /// Echo of what the player typed.
    Command,
    Info,
    Error,
}

/// Transient state of the console and the province selector tool it drives.
#[derive(Debug, Default)]
pub struct Console {
    pub open: bool,
    input: String,
    log: Vec<ConsoleLine>,
    /// Whether the province selector tool is active. Kept independent of
    /// `open`: closing the console panel with another press of the toggle key
    /// leaves the tool running, so a player can pick provinces off an
    /// unobstructed map and only reopen the console to copy the result.
    pub province_selector: bool,
    /// Selected provinces, in the order they were clicked — more useful to
    /// read back than a sorted list when the point is to paste it somewhere.
    selection: Vec<ProvinceId>,
    /// The same provinces, for an O(log n) membership test on every click and
    /// to hand the renderer something it can query directly.
    selected: BTreeSet<ProvinceId>,
}

impl Console {
    pub fn toggle(&mut self) {
        self.open = !self.open;
    }

    /// The current selection, for the renderer to highlight.
    pub fn selected_set(&self) -> &BTreeSet<ProvinceId> {
        &self.selected
    }

    /// Adds or removes a province from the selection.
    ///
    /// Only meaningful while [`Console::province_selector`] is active; the
    /// caller — the map click handler — is what decides a click should be
    /// routed here rather than to the normal single-province sidebar
    /// selection.
    pub fn toggle_province(&mut self, id: ProvinceId) {
        if self.selected.remove(&id) {
            self.selection.retain(|&existing| existing != id);
        } else {
            self.selected.insert(id);
            self.selection.push(id);
        }
    }

    /// The selection as a comma-separated list of ids, ready to paste
    /// elsewhere. Empty when nothing is selected.
    fn copy_text(&self) -> String {
        self.selection
            .iter()
            .map(|id| id.0.to_string())
            .collect::<Vec<_>>()
            .join(",")
    }

    fn push(&mut self, kind: LineKind, text: impl Into<String>) {
        self.log.push(ConsoleLine {
            text: text.into(),
            kind,
        });
    }
}

/// Parses and runs one command line against a session, logging what happened.
///
/// Takes the console for `provinceselector`'s toggle and selection to act on;
/// everything that changes the game itself goes through `session` — `alltech`
/// is the one example so far, but the split is what keeps this function the
/// single place a new command has to touch both.
pub fn run(console: &mut Console, session: &mut GameSession, line: &str) {
    let line = line.trim();
    if line.is_empty() {
        return;
    }
    console.push(LineKind::Command, format!("> {line}"));

    let mut parts = line.split_whitespace();
    let name = parts.next().unwrap_or_default();
    let args: Vec<&str> = parts.collect();

    let result = match name.to_ascii_lowercase().as_str() {
        "alltech" => run_alltech(&args, session),
        "provinceselector" | "provinceselect" => run_province_selector(console, session, &args),
        "help" => Ok(
            "alltech [tag] — complete a nation's technology tree (the player's own with no tag)\n\
             provinceselector — toggle picking provinces off the map by clicking them"
                .to_owned(),
        ),
        _ => Err(format!("Unknown command `{name}`. Type `help` for a list.")),
    };

    match result {
        Ok(message) => console.push(LineKind::Info, message),
        Err(message) => console.push(LineKind::Error, message),
    }
}

fn run_alltech(args: &[&str], session: &mut GameSession) -> Result<String, String> {
    let tag = match args.first() {
        Some(raw) => CountryTag::new(raw)
            .map_err(|_| format!("`{raw}` is not a valid three-letter country tag."))?,
        None => session.state.player.ok_or_else(|| {
            "No player country to target — observing, so specify a tag: `alltech USA`.".to_owned()
        })?,
    };

    // Read from the tree before taking a mutable borrow of the country, since
    // both live on `session` and the borrow checker cannot see they are
    // disjoint through a method call.
    let all = session.tech.all();
    let count = session.tech.len();
    let Some(country) = session.state.countries.get_mut(&tag) else {
        return Err(format!("`{tag}` is not a country on this map."));
    };
    country.technologies = all;
    country.research = None;
    Ok(format!(
        "{} now holds all {count} technologies.",
        country.name
    ))
}

fn run_province_selector(
    console: &mut Console,
    session: &mut GameSession,
    args: &[&str],
) -> Result<String, String> {
    if !args.is_empty() {
        return Err("`provinceselector` takes no arguments.".to_owned());
    }
    console.province_selector = !console.province_selector;
    if console.province_selector {
        // The tool and the ordinary sidebar both want the province overlay to
        // themselves; closing the sidebar's selection is what stops it
        // reappearing over the selector's own bottom bar.
        session.clear_selection();
    }
    Ok(if console.province_selector {
        "Province selector on — click provinces on the map to select them. \
         Run `provinceselector` again to turn it off."
            .to_owned()
    } else {
        "Province selector off.".to_owned()
    })
}

/// Draws the console panel, if open, and the province selector's bottom bar,
/// if that tool is active — independently, since either can be visible
/// without the other.
pub fn draw(ui: &mut egui::Ui, console: &mut Console, actions: &mut Vec<Action>) {
    if console.province_selector {
        selector_bar(ui, console);
    }
    if console.open {
        panel(ui, console, actions);
    }
}

fn panel(ui: &mut egui::Ui, console: &mut Console, actions: &mut Vec<Action>) {
    egui::Panel::top("console")
        .exact_size((ui.available_height() * 0.4).clamp(220.0, 420.0))
        .frame(
            egui::Frame::new()
                .fill(theme::BACKGROUND.gamma_multiply(0.97))
                .inner_margin(egui::Margin::symmetric(14, 10))
                .stroke(egui::Stroke::new(1.0, theme::BORDER)),
        )
        .show(ui, |ui| {
            egui::ScrollArea::vertical()
                .auto_shrink([false, false])
                .stick_to_bottom(true)
                .max_height(ui.available_height() - 34.0)
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    if console.log.is_empty() {
                        ui.label(
                            egui::RichText::new("Type `help` for a list of commands.")
                                .size(13.0)
                                .color(theme::TEXT_DIM)
                                .italics(),
                        );
                    }
                    for line in &console.log {
                        let color = match line.kind {
                            LineKind::Command => theme::TEXT_DIM,
                            LineKind::Info => theme::TEXT,
                            LineKind::Error => theme::DANGER,
                        };
                        ui.label(
                            egui::RichText::new(&line.text)
                                .size(13.0)
                                .family(egui::FontFamily::Monospace)
                                .color(color),
                        );
                    }
                });

            ui.add_space(4.0);
            ui.horizontal(|ui| {
                let field = ui.add(
                    egui::TextEdit::singleline(&mut console.input)
                        .desired_width(ui.available_width() - 70.0)
                        .font(egui::FontId::monospace(15.0))
                        .hint_text("Command…"),
                );
                // Focus it the moment the console opens, but only while
                // nothing else holds focus — the same guard the rename field
                // and the save dialog use, so this does not fight them for it.
                if ui.memory(|memory| memory.focused().is_none()) {
                    field.request_focus();
                }
                let submitted = ui.input(|input| input.key_pressed(egui::Key::Enter));
                if (ui.button("Run").clicked() || submitted) && !console.input.trim().is_empty() {
                    actions.push(Action::RunConsoleCommand(std::mem::take(
                        &mut console.input,
                    )));
                }
            });
        });
}

fn selector_bar(ui: &mut egui::Ui, console: &mut Console) {
    egui::Panel::bottom("province selector bar")
        .exact_size(48.0)
        .frame(
            egui::Frame::new()
                .fill(theme::PANEL)
                .inner_margin(egui::Margin::symmetric(14, 8))
                .stroke(egui::Stroke::new(1.0, theme::BORDER)),
        )
        .show(ui, |ui| {
            ui.horizontal_centered(|ui| {
                ui.label(
                    egui::RichText::new(format!(
                        "Province selector — {} selected",
                        console.selection.len()
                    ))
                    .size(14.0),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let copy =
                        ui.add_enabled(!console.selection.is_empty(), egui::Button::new("Copy"));
                    if copy.clicked() {
                        ui.ctx().copy_text(console.copy_text());
                    }
                });
            });
        });
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;
    use std::sync::Arc;

    use moc_core::{Country, CountryTag, ScenarioId, StartingLevels, TechTree};

    use super::*;
    use crate::world::WorldMap;

    fn tag(text: &str) -> CountryTag {
        CountryTag::new(text).unwrap()
    }

    /// A three-technology tree, exactly like the one `moc-core`'s own tests
    /// build — enough to tell "all of it" apart from "the starting handful".
    fn tiny_tree() -> TechTree {
        let path = std::env::temp_dir().join(format!(
            "moc-console-tree-{}-{:?}.csv",
            std::process::id(),
            std::thread::current().id()
        ));
        std::fs::write(
            &path,
            "key,name,category,year,months,requires,description\n\
             steam,Steam,industry,1800,6,,A root.\n\
             rail,Rail,industry,1836,6,steam,Needs steam.\n\
             rifle,Rifling,military,1840,6,steam,Also needs steam.\n",
        )
        .unwrap();
        let tree = TechTree::read(&path).unwrap();
        std::fs::remove_file(&path).unwrap();
        tree
    }

    /// A session with no map data at all — this module never touches the
    /// province raster or the base geometry, only `state` and `tech`.
    fn test_session() -> GameSession {
        let world = Arc::new(WorldMap {
            geometry: moc_geo::MapGeometry::default(),
            feature_tags: Vec::new(),
            countries: BTreeMap::new(),
            provinces: None,
            border_twins: std::collections::HashMap::new(),
            border_owner: Vec::new(),
        });
        GameSession::start(
            ScenarioId::GrandCampaign1836,
            None,
            false,
            true,
            world,
            Arc::new(tiny_tree()),
            &StartingLevels::default(),
            (100, 100),
        )
    }

    fn last_line(console: &Console) -> &str {
        &console
            .log
            .last()
            .expect("a command should log something")
            .text
    }

    fn last_kind(console: &Console) -> LineKind {
        console
            .log
            .last()
            .expect("a command should log something")
            .kind
    }

    #[test]
    fn alltech_gives_the_named_country_everything() {
        let mut console = Console::default();
        let mut session = test_session();
        session
            .state
            .insert_country(Country::new(tag("USA"), "United States"));

        run(&mut console, &mut session, "alltech USA");

        let country = session.state.country(tag("USA")).unwrap();
        assert_eq!(country.technologies.len(), session.tech.len());
        assert!(country.research.is_none());
        assert_eq!(last_kind(&console), LineKind::Info);
        assert!(last_line(&console).contains("United States"));
    }

    #[test]
    fn alltech_lowercases_and_uppercases_the_tag_the_same_way_country_tags_do() {
        let mut console = Console::default();
        let mut session = test_session();
        session
            .state
            .insert_country(Country::new(tag("USA"), "United States"));

        run(&mut console, &mut session, "alltech usa");

        assert_eq!(
            session
                .state
                .country(tag("USA"))
                .unwrap()
                .technologies
                .len(),
            session.tech.len()
        );
    }

    #[test]
    fn alltech_with_no_tag_targets_the_player() {
        let mut console = Console::default();
        let mut session = test_session();
        session
            .state
            .insert_country(Country::new(tag("USA"), "United States"));
        session.state.player = Some(tag("USA"));

        run(&mut console, &mut session, "alltech");

        assert_eq!(
            session
                .state
                .country(tag("USA"))
                .unwrap()
                .technologies
                .len(),
            session.tech.len()
        );
    }

    #[test]
    fn alltech_with_no_tag_and_no_player_is_reported_rather_than_silently_ignored() {
        let mut console = Console::default();
        let mut session = test_session();
        session
            .state
            .insert_country(Country::new(tag("USA"), "United States"));

        run(&mut console, &mut session, "alltech");

        assert_eq!(last_kind(&console), LineKind::Error);
        assert!(
            session
                .state
                .country(tag("USA"))
                .unwrap()
                .technologies
                .is_empty()
        );
    }

    #[test]
    fn alltech_for_a_country_the_map_does_not_have_is_an_error() {
        let mut console = Console::default();
        let mut session = test_session();

        run(&mut console, &mut session, "alltech ZZZ");

        assert_eq!(last_kind(&console), LineKind::Error);
        assert!(last_line(&console).contains("ZZZ"));
    }

    #[test]
    fn an_unrecognised_command_is_reported_rather_than_silently_dropped() {
        let mut console = Console::default();
        let mut session = test_session();

        run(&mut console, &mut session, "notarealcommand");

        assert_eq!(last_kind(&console), LineKind::Error);
        assert!(last_line(&console).contains("notarealcommand"));
    }

    #[test]
    fn a_blank_line_does_nothing() {
        let mut console = Console::default();
        let mut session = test_session();

        run(&mut console, &mut session, "   ");

        assert!(console.log.is_empty());
    }

    #[test]
    fn every_command_echoes_what_was_typed_before_its_result() {
        let mut console = Console::default();
        let mut session = test_session();

        run(&mut console, &mut session, "help");

        assert_eq!(console.log.len(), 2);
        assert_eq!(console.log[0].kind, LineKind::Command);
        assert_eq!(console.log[0].text, "> help");
    }

    #[test]
    fn province_selector_toggles_on_and_off() {
        let mut console = Console::default();
        let mut session = test_session();

        run(&mut console, &mut session, "provinceselector");
        assert!(console.province_selector);

        run(&mut console, &mut session, "provinceselector");
        assert!(!console.province_selector);
    }

    #[test]
    fn turning_on_the_province_selector_closes_the_sidebar() {
        let mut console = Console::default();
        let mut session = test_session();
        // Nothing to select without provinces, but the field itself is the
        // thing under test — force it as if a click had set it.
        session.selected = Some(moc_map::ProvinceId(4));

        run(&mut console, &mut session, "provinceselector");

        assert!(session.selected.is_none());
    }

    #[test]
    fn provinceselector_rejects_arguments() {
        let mut console = Console::default();
        let mut session = test_session();

        run(&mut console, &mut session, "provinceselector USA");

        assert_eq!(last_kind(&console), LineKind::Error);
        assert!(!console.province_selector);
    }

    #[test]
    fn toggling_a_province_twice_removes_it() {
        let mut console = Console::default();
        let a = moc_map::ProvinceId(1);
        let b = moc_map::ProvinceId(2);

        console.toggle_province(a);
        console.toggle_province(b);
        assert!(console.selected_set().contains(&a));
        assert!(console.selected_set().contains(&b));

        console.toggle_province(a);
        assert!(!console.selected_set().contains(&a));
        assert!(console.selected_set().contains(&b));
    }

    #[test]
    fn copy_text_joins_ids_with_commas_in_click_order_not_sorted_order() {
        let mut console = Console::default();
        console.toggle_province(moc_map::ProvinceId(50));
        console.toggle_province(moc_map::ProvinceId(3));
        console.toggle_province(moc_map::ProvinceId(9));

        assert_eq!(console.copy_text(), "50,3,9");
    }

    #[test]
    fn copy_text_is_empty_with_nothing_selected() {
        assert_eq!(Console::default().copy_text(), "");
    }

    #[test]
    fn removing_and_reselecting_a_province_puts_it_at_the_end() {
        // Click order should reflect what is currently selected, not history —
        // deselecting and reselecting a province is the same as picking it
        // fresh, and the copied list should read that way.
        let mut console = Console::default();
        console.toggle_province(moc_map::ProvinceId(1));
        console.toggle_province(moc_map::ProvinceId(2));
        console.toggle_province(moc_map::ProvinceId(1));
        console.toggle_province(moc_map::ProvinceId(1));

        assert_eq!(console.copy_text(), "2,1");
    }
}
