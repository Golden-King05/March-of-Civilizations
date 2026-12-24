//! The debug console: a backtick-toggled command line for driving the
//! simulation directly.
//!
//! i18n-exempt: a tool for the people who make the game, written in English only.
//!
//! Not part of the game as a player sees it — it exists for testing and
//! content work, the same job a console serves in most engines. Commands so
//! far:
//!
//! - `alltech [tag]` completes a nation's whole technology tree instantly.
//!   With no tag it targets the player's own country.
//! - `provinceselector` toggles a tool for picking provinces off the map by
//!   clicking them — highlighted in blue — and copying their ids as a
//!   comma-separated list, for filing a bug against a specific province or
//!   authoring map content that needs one.
//! - `annex <tag>` removes a country and hands everything it holds to the
//!   player. `annex continent|region|state|province <id>` does the same for
//!   just the one administrative unit named, leaving the rest of whoever held
//!   it alone.
//! - `tag <tag>` switches control to a different country mid-campaign.
//! - `observer` gives up control of any country.
//! - `build <building> <count> [good]` lays out building sites in the selected province,
//!   against that province's own pools and deposits. The building is named by its
//!   key: field, pasture, fishery, hunting_post, quarry, mineshaft and so on. With a
//!   good, they are that building subtype, at its price.
//! - `place <building> <count> [good]` puts them up finished and free.
//! - `capital state|country [province]` moves a seat of government, free. A
//!   capital counts as one Public Works that nobody built, so moving one moves
//!   a state's ability to build anything at all.
//! - `error` lists every error the game has logged this session.
//! - `copyerrorlog` copies that same list to the clipboard, for pasting into
//!   a bug report.
//! - `clearerrorlog` empties the error log itself — distinct from Ctrl+R,
//!   which only clears what the console panel is showing. Useful before
//!   reproducing one specific bug, so `error` afterwards shows just that.
//!
//! Ctrl+R while the console is open clears its history, independent of any
//! command.

use std::collections::BTreeSet;

use moc_core::CountryTag;
use moc_map::{Continent, ProvinceId, RegionId, StateId};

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
    /// Text `copyerrorlog` has asked to be copied to the clipboard, applied
    /// the next time the console is drawn. Commands run without a UI
    /// context, so they cannot call `copy_text` themselves — the same reason
    /// the province selector's own copy button lives in `draw` rather than
    /// in a command.
    pending_clipboard: Option<String>,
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

    /// Logs the result of something that changed the game outside the
    /// command line — the ctrl-click country switch, so far — the same way a
    /// typed command reports its own result.
    pub fn log_result(&mut self, result: Result<String, String>) {
        match result {
            Ok(message) => self.push(LineKind::Info, message),
            Err(message) => self.push(LineKind::Error, message),
        }
    }

    /// Clears the console's command history — the Ctrl+R shortcut, for
    /// starting a session's log fresh without closing and reopening the
    /// panel.
    pub fn clear_log(&mut self) {
        self.log.clear();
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
        "annex" => run_annex(&args, session),
        "tag" => run_tag(&args, session),
        "observer" => run_observer(&args, session),
        "build" => run_build(&args, session),
        "place" => run_place(&args, session),
        "capital" => run_capital(&args, session),
        "fad" => run_trend(moc_core::TasteKind::Fad, &args, session),
        "disfavour" | "disfavor" => run_trend(moc_core::TasteKind::Disfavour, &args, session),
        "trends" => run_trends(&args, session),
        "tastes" => run_tastes(&args, session),
        "ai" => run_ai(&args, session),
        "trade" => run_trade(&args, session),
        "canal" => run_canal(&args, session),
        "subsidy" => run_subsidy(&args, session),
        "diplomacy" => run_diplomacy(&args, session),
        "error" => run_error(&args),
        "copyerrorlog" => run_copyerrorlog(console, &args),
        "clearerrorlog" => run_clearerrorlog(&args),
        "help" => Ok(
            "alltech [tag] — complete a nation's technology tree (the player's own with no tag)\n\
             provinceselector — toggle picking provinces off the map by clicking them\n\
             annex <tag> — remove a country and hand everything it holds to the player\n\
             annex continent|region|state|province <id> — annex just that one unit\n\
             tag <tag> — switch control to a different country\n\
             observer — give up control of any country\n\
             build <building> <n> [good] — lay out sites in the selected province, as that building subtype\n\
             place <building> <n> [good] — put up finished buildings in the selected province, free\n\
             capital state|country [province] — move a seat of government\n\
             fad <good> [group] [strength] — start a craze for a good: group is `everyone`, `culture:<key>` or\n\
             `religion:<key>`, strength how much more is bought at its height (default 0.5, and it is bought first of anything after food)\n\
             disfavour <good> [group] [strength] — put a good out of fashion (strength 0.5 is half as much)\n\
             trends — list the fads and disfavours under way\n\
             tastes — list the taboos and fixations peoples and faiths have for good\n\
             trade lands [tag] — the parts of a country the sea divides, and whether its ports can carry what they need\n\
             trade capacity|list|world [tag|good] — trade capacity by state, your standing orders, the world market's prices\n\
             subsidy [list] | subsidy <building> <good> <count> <percent> [ways] — pay toward a group's output in the selected province\n\
             trade tariffs [tag], `trade tariff <good|all> <country|all> <percent>`, `trade untariff <id>` — what a country charges on imports\n\
             trade bans, `trade ban import|export <good> [country|all]`, `trade unban <id>` — goods not let in or out\n\
             trade import|export <good> <amount> [world|tag] — a standing order a week; `trade set <id> <amount>`, `trade cancel <id>`\n\
             diplomacy [list|notices] — your agreements and offers; `diplomacy request <tag> <share%> <payment> [restricted]` asks\n\
             a country for a share of its ports, `diplomacy accept|reject|end <id>`, `diplomacy counter <id> <share%> <payment>`\n\
             diplomacy embargo <tag> to|from|both, `lift <tag>`, `release <tag> <payment> <days>` (offer money and a promise to have\n\
             an embargo lifted), `improve|worsen|stop <tag>` (their opinion of you), `opinion <tag>`\n\
             canal [list] — the canals, who holds them, their tolls and last week's traffic\n\
             canal toll <canal> flat|share <amount> [tag|all] [good|all], `canal toll <canal> bar [tag|all] [good|all]`, `canal toll <canal> clear <tag|all> <good|all>` — for\n\
             a canal you hold: a price a unit, or a percentage of the traders' gain\n\
             ai [tag] — what the countries nobody plays have done: built, set, reworked, pulled down\n\
             error — list every error the game has logged this session\n\
             copyerrorlog — copy that list to the clipboard\n\
             clearerrorlog — empty the error log itself\n\
             Ctrl+R while the console is open clears its history"
                .to_owned(),
        ),
        _ => Err(format!("Unknown command `{name}`. Type `help` for a list.")),
    };

    console.log_result(result);
}

/// `fad cooking_oil [group] [strength]` and `disfavour ...`: starts a trend today.
fn run_trend(
    kind: moc_core::TasteKind,
    args: &[&str],
    session: &mut GameSession,
) -> Result<String, String> {
    let name = kind.key();
    let Some(&good) = args.first() else {
        return Err(format!(
            "`{name}` needs a good: `{name} cooking_oil`, optionally with a group and a strength."
        ));
    };
    let Some(id) = session.catalogue.id_of(good) else {
        return Err(format!("`{good}` is not a good."));
    };
    if !moc_core::taste::is_bought(id, &session.catalogue) {
        return Err(format!(
            "Households do not buy `{good}`, so a {name} for it would change nothing."
        ));
    }
    let group = match args.get(1) {
        Some(text) => moc_core::Group::parse(text).ok_or_else(|| {
            format!("`{text}` is not a group: `everyone`, `culture:<key>` or `religion:<key>`.")
        })?,
        None => moc_core::Group::Everyone,
    };
    let default = if kind.is_liking() { 0.5 } else { 0.8 };
    let strength = match args.get(2) {
        Some(text) => text
            .parse::<f32>()
            .ok()
            .filter(|value| *value > 0.0 && value.is_finite())
            .ok_or_else(|| format!("`{text}` is not a strength above zero."))?,
        None => default,
    };
    session.state.start_trend(
        kind,
        group.clone(),
        good,
        strength,
        (
            moc_core::taste::DEFAULT_RISE_WEEKS,
            moc_core::taste::DEFAULT_HOLD_WEEKS,
            moc_core::taste::DEFAULT_FALL_WEEKS,
        ),
    )?;
    Ok(format!(
        "A {name} for {good} among {group} begins today, at strength {strength}."
    ))
}

/// `trends`: the fads and disfavours under way, and how strong each is today.
fn run_trends(args: &[&str], session: &GameSession) -> Result<String, String> {
    if !args.is_empty() {
        return Err("`trends` takes no arguments.".to_owned());
    }
    let today = session.state.date;
    if session.state.trends.is_empty() {
        return Ok("No fad or disfavour is under way or to come.".to_owned());
    }
    Ok(session
        .state
        .trends
        .iter()
        .map(|trend| {
            format!(
                "{} for {} among {}: strength {} at its height, {:.0}% now, from {}",
                trend.kind.key(),
                trend.good,
                trend.group,
                trend.strength,
                trend.intensity(today) * 100.0,
                trend.start.to_long_string(),
            )
        })
        .collect::<Vec<_>>()
        .join("\n"))
}

/// `ai [tag]`: what the countries nobody plays have done with their economies. Without a tag, the ten that have
/// done the most.
fn run_ai(args: &[&str], session: &GameSession) -> Result<String, String> {
    let line = |tag: moc_core::CountryTag, tally: crate::ai::Tally| {
        format!(
            "{tag} ({}): built {}, set {}, reworked {}, pulled down {}",
            crate::ai_trade::Personality::of(tag).name(),
            tally.built,
            tally.set,
            tally.reworked,
            tally.demolished
        )
    };
    if !session.state.ai_enabled {
        return Ok(
            "The countries nobody plays are not running themselves in this game.".to_owned(),
        );
    }
    match args {
        [] => {
            let mut all: Vec<_> = session.ai.tallies().collect();
            all.sort_by_key(|(_, tally)| {
                std::cmp::Reverse(tally.built + tally.set + tally.reworked + tally.demolished)
            });
            if all.is_empty() {
                return Ok("No country has done anything yet: they act once a week.".to_owned());
            }
            Ok(all
                .into_iter()
                .take(10)
                .map(|(tag, tally)| line(tag, tally))
                .collect::<Vec<_>>()
                .join("\n"))
        }
        [tag] => {
            let tag = moc_core::CountryTag::new(&tag.to_ascii_uppercase())
                .map_err(|_| format!("`{tag}` is not a country tag."))?;
            let personality = crate::ai_trade::Personality::of(tag);
            Ok(format!(
                "{}\nIn trade it is {}: it {}.",
                line(tag, session.ai.tally(tag)),
                personality.name(),
                personality.describe()
            ))
        }
        _ => Err("`ai` takes a country tag, or nothing.".to_owned()),
    }
}

/// `trade ...`: trade capacity, standing orders and the world market.
///
/// - `trade` or `trade capacity [tag]`: what a country's ports let it carry, state by state.
/// - `trade list [tag]`: the country's orders and what each earned or lost last week.
/// - `trade import|export <good> <amount> [world|tag]`: puts an order in for the player's country.
/// - `trade set <id> <amount>` and `trade cancel <id>`: changes or takes out an order.
/// - `trade world [good]`: the world market's prices.
fn run_trade(args: &[&str], session: &mut GameSession) -> Result<String, String> {
    let owner = |session: &GameSession| {
        session
            .state
            .player
            .ok_or_else(|| "Take a country first: `tag <tag>`.".to_owned())
    };
    let tag_of = |text: &str| {
        moc_core::CountryTag::new(&text.to_ascii_uppercase())
            .map_err(|_| format!("`{text}` is not a country tag."))
    };
    match args {
        [] | ["capacity"] => trade_capacity(session, owner(session)?),
        ["capacity", tag] => trade_capacity(session, tag_of(tag)?),
        ["lands"] => trade_lands(session, owner(session)?),
        ["lands", tag] => trade_lands(session, tag_of(tag)?),
        ["list"] => trade_list(session, owner(session)?),
        ["list", tag] => trade_list(session, tag_of(tag)?),
        ["world"] => trade_world(session, None),
        ["world", good] => trade_world(session, Some(good)),
        [kind @ ("import" | "export"), good, amount, rest @ ..] if rest.len() <= 1 => {
            let direction = if *kind == "import" {
                moc_core::TradeDirection::Import
            } else {
                moc_core::TradeDirection::Export
            };
            let good = session
                .catalogue()
                .id_of(good)
                .ok_or_else(|| format!("`{good}` is not a good."))?;
            let amount: f32 = amount
                .parse()
                .map_err(|_| format!("`{amount}` is not an amount."))?;
            let partner = match rest {
                [] | ["world"] => moc_core::TradePartner::World,
                [tag] => moc_core::TradePartner::Country(tag_of(tag)?),
                _ => unreachable!("the pattern allows at most one"),
            };
            let tag = owner(session)?;
            let id = session.add_trade(tag, direction, good, amount, partner)?;
            Ok(format!("Trade {id} is in."))
        }
        ["set", id, amount] => {
            let id: u32 = id.parse().map_err(|_| format!("`{id}` is not a trade."))?;
            let amount: f32 = amount
                .parse()
                .map_err(|_| format!("`{amount}` is not an amount."))?;
            session.set_trade_amount(id, amount)?;
            Ok(if amount > 0.0 {
                format!("Trade {id} is now for {amount} a week.")
            } else {
                format!("Trade {id} is cancelled.")
            })
        }
        ["cancel", id] => {
            let id: u32 = id.parse().map_err(|_| format!("`{id}` is not a trade."))?;
            session.set_trade_amount(id, 0.0)?;
            Ok(format!("Trade {id} is cancelled."))
        }
        ["tariffs"] => trade_tariffs(session, owner(session)?),
        ["tariffs", tag] => trade_tariffs(session, tag_of(tag)?),
        // `trade tariff <good|all> <country|all> <percent>`
        ["tariff", good, on, percent] => {
            let good = if *good == "all" {
                None
            } else {
                Some(
                    session
                        .catalogue()
                        .id_of(good)
                        .ok_or_else(|| format!("`{good}` is not a good."))?,
                )
            };
            let on = if *on == "all" { None } else { Some(tag_of(on)?) };
            let rate: f32 = percent
                .trim_end_matches('%')
                .parse::<f32>()
                .map_err(|_| format!("`{percent}` is not a percentage."))?
                / 100.0;
            session.set_tariff(good, on, rate)
        }
        ["bans"] => {
            let player = owner(session)?;
            let catalogue = session.catalogue();
            let lines: Vec<String> = session
                .state
                .tariffs
                .bans
                .all()
                .iter()
                .filter(|ban| ban.by == player || ban.partner == Some(player))
                .map(|ban| {
                    format!(
                        "  {}: {} bans the {} of {} ({})",
                        ban.id,
                        ban.by,
                        match ban.direction {
                            moc_core::trade::Direction::Import => "import",
                            moc_core::trade::Direction::Export => "export",
                        },
                        catalogue
                            .get(ban.good)
                            .map_or("?".to_owned(), |good| good.name.to_lowercase()),
                        ban.partner
                            .map_or("everywhere".to_owned(), |partner| partner.to_string())
                    )
                })
                .collect();
            Ok(if lines.is_empty() {
                "No bans.".to_owned()
            } else {
                lines.join("\n")
            })
        }
        // `trade ban import|export <good> [country|all]`
        ["ban", way @ ("import" | "export"), good, rest @ ..] => {
            let direction = if *way == "import" {
                moc_core::trade::Direction::Import
            } else {
                moc_core::trade::Direction::Export
            };
            let good = session
                .catalogue()
                .id_of(good)
                .ok_or_else(|| format!("`{good}` is not a good."))?;
            let partner = match rest.first() {
                None | Some(&"all") => None,
                Some(tag) => Some(tag_of(tag)?),
            };
            session.set_ban(direction, good, partner)
        }
        ["unban", id] => {
            let id: u32 = id.parse().map_err(|_| format!("`{id}` is not a ban."))?;
            session.lift_ban(id)
        }
        ["untariff", id] => {
            let id: u32 = id.parse().map_err(|_| format!("`{id}` is not a tariff."))?;
            session.lift_tariff(id)
        }
        _ => Err(
            "`trade [capacity|list|world|import|export|set|cancel|tariffs|tariff|untariff|bans|ban|unban] ...`: see `help`."
                .to_owned(),
        ),
    }
}

/// `canal [list]`: the canals and their traffic. `canal toll ...`: the player's tolls on a canal they hold.
fn run_canal(args: &[&str], session: &mut GameSession) -> Result<String, String> {
    use moc_core::shipping::Toll;
    const USAGE: &str = "`canal [list]`, `canal toll <canal> flat|share <amount> [tag|all] [good|all]`, \
                         `canal toll <canal> bar [tag|all] [good|all]` or `canal toll <canal> clear <tag|all> <good|all>`.";
    let describe = |toll: Toll| match toll {
        Toll::Flat(price) => format!("{price} a unit"),
        Toll::Share(share) => format!("{:.0}% of the gain", share * 100.0),
        Toll::Barred => "not let through".to_owned(),
    };
    match args {
        [] | ["list"] => {
            let Some(sea) = session.state.sea.clone() else {
                return Ok("The map has no measured sea routes.".to_owned());
            };
            let mut text = String::new();
            let holders = session.state.canal_holders().into_owned();
            for (canal, holder) in sea.canals().iter().zip(holders) {
                let Some(holder) = holder else {
                    continue;
                };
                let rows = session
                    .state
                    .canal_passages
                    .iter()
                    .filter(|passage| passage.canal == canal.key);
                let (mut through, mut round, mut takings) = (0.0f32, 0.0f32, 0.0f32);
                for passage in rows {
                    if passage.used {
                        through += passage.units;
                        takings += passage.units * passage.paid;
                    } else {
                        round += passage.units;
                    }
                }
                let toll = session
                    .state
                    .canal_tolls
                    .standard(&canal.key)
                    .map_or("not set".to_owned(), describe);
                text.push_str(&format!(
                    "{} ({holder}): {toll}; through {through:.0}, round {round:.0}, takings {takings:.2}\n",
                    canal.key
                ));
                for rule in session.state.canal_tolls.of(&canal.key) {
                    if rule.country.is_none() && rule.good.is_none() {
                        continue;
                    }
                    let whom = rule
                        .country
                        .map_or("everyone".to_owned(), |country| country.to_string());
                    let goods = rule
                        .good
                        .and_then(|good| session.catalogue().get(good))
                        .map_or("every good".to_owned(), |good| good.name.to_lowercase());
                    text.push_str(&format!("  {goods} of {whom}: {}\n", describe(rule.toll)));
                }
            }
            if text.is_empty() {
                text = "No canal is open that shortens a voyage.".to_owned();
            }
            Ok(text.trim_end().to_owned())
        }
        ["toll", canal, kind, rest @ ..] => {
            let (amount, rest) = match *kind {
                "clear" => (None, rest),
                "bar" => (Some(Toll::Barred), rest),
                "flat" | "share" => {
                    let (amount, rest) = rest.split_first().ok_or(USAGE)?;
                    let number: f32 = amount
                        .trim_end_matches('%')
                        .parse()
                        .map_err(|_| format!("`{amount}` is not an amount."))?;
                    let toll = if *kind == "share" {
                        Toll::Share(number / 100.0)
                    } else {
                        Toll::Flat(number)
                    };
                    (Some(toll), rest)
                }
                _ => return Err(USAGE.to_owned()),
            };
            let country = match rest.first() {
                None | Some(&"all") => None,
                Some(tag) => Some(
                    moc_core::CountryTag::new(&tag.to_uppercase())
                        .map_err(|_| format!("`{tag}` is not a country tag."))?,
                ),
            };
            let good = match rest.get(1) {
                None | Some(&"all") => None,
                Some(key) => Some(
                    session
                        .catalogue()
                        .id_of(key)
                        .ok_or_else(|| format!("`{key}` is not a good."))?,
                ),
            };
            session.set_canal_toll(canal, country, good, amount)
        }
        _ => Err(USAGE.to_owned()),
    }
}

/// `subsidy ...`: what the government pays toward its buildings' output.
///
/// - `subsidy` or `subsidy list`: every subsidy the player's country pays.
/// - `subsidy <building> <good> <count> <percent> [way,way]`: in the selected province, pay `percent` of the value of what
///   `count` of the buildings of that group make (zero stops it).
fn run_subsidy(args: &[&str], session: &mut GameSession) -> Result<String, String> {
    let player = session
        .state
        .player
        .ok_or_else(|| "Take a country first: `tag <tag>`.".to_owned())?;
    if args.is_empty() || args == ["list"] {
        let catalogue = session.catalogue();
        let lines: Vec<String> = session
            .state
            .subsidies
            .of(player)
            .map(|subsidy| {
                format!(
                    "  province {}: {} of {} {} ({}) at {:.0}%",
                    subsidy.plot.province,
                    subsidy.count,
                    subsidy.building.key(),
                    catalogue
                        .get(subsidy.good)
                        .map_or("?".to_owned(), |good| good.key.clone()),
                    if subsidy.modes.is_empty() {
                        "plain"
                    } else {
                        &subsidy.modes
                    },
                    subsidy.rate * 100.0
                )
            })
            .collect();
        let paid = session
            .state
            .country(player)
            .map_or(0.0, |country| country.market.raised().subsidies);
        return Ok(if lines.is_empty() {
            "You pay no subsidies.".to_owned()
        } else {
            format!("Subsidies paid last week: {paid:.0}.\n{}", lines.join("\n"))
        });
    }
    let [kind, good, count, percent, rest @ ..] = args else {
        return Err(
            "Usage: subsidy <building> <good> <count> <percent> [ways], in the selected province."
                .to_owned(),
        );
    };
    let Some(building) = moc_core::Building::ALL
        .into_iter()
        .find(|building| building.key() == kind.to_ascii_lowercase())
    else {
        return Err(format!("`{kind}` is not a building."));
    };
    let count: u32 = count
        .parse()
        .map_err(|_| format!("`{count}` is not a number."))?;
    let rate: f32 = percent
        .trim_end_matches('%')
        .parse::<f32>()
        .map_err(|_| format!("`{percent}` is not a percentage."))?
        / 100.0;
    let province = session
        .selected
        .ok_or_else(|| "Select a province first.".to_owned())?;
    let group = crate::session::GroupRef {
        good: Some((*good).to_owned()),
        modes: moc_core::industry::normalize_modes(rest.first().copied().unwrap_or("")),
    };
    session.set_subsidy(province, building, &group, count, rate)
}

/// The tariffs a country charges, and the ones that fall on it.
fn trade_tariffs(session: &GameSession, tag: moc_core::CountryTag) -> Result<String, String> {
    let catalogue = session.catalogue();
    let name_of = |good: Option<moc_core::economy::GoodId>| {
        good.and_then(|good| catalogue.get(good))
            .map_or("everything".to_owned(), |good| good.name.to_lowercase())
    };
    let mut lines = Vec::new();
    for tariff in session.state.tariffs.of(tag) {
        lines.push(format!(
            "  {}: {:.0}% on {} from {}{}",
            tariff.id,
            tariff.rate * 100.0,
            name_of(tariff.good),
            tariff
                .on
                .map_or("everywhere".to_owned(), |on| on.to_string()),
            if tariff.statutory { " (law)" } else { "" }
        ));
    }
    let mut against = Vec::new();
    for tariff in session.state.tariffs.against(tag) {
        against.push(format!(
            "  {} charges {:.0}% on your {}",
            tariff.by,
            tariff.rate * 100.0,
            name_of(tariff.good)
        ));
    }
    let raised = session
        .state
        .country(tag)
        .map_or(0.0, |country| country.market.duties());
    // By law: its general rates, and the bloc it trades freely in.
    let law = session.state.tariffs.schedule_of(tag).map(|schedule| {
        let bloc = session
            .state
            .tariffs
            .bloc_of(tag)
            .map_or(String::new(), |bloc| {
                format!(", and nothing on the other members of the {bloc}")
            });
        format!(
            "By law {tag} charges {:.1}% on primary goods and {:.1}% on manufactured ones{bloc}.",
            schedule.primary * 100.0,
            schedule.manufactured * 100.0
        )
    });
    if lines.is_empty() && against.is_empty() && law.is_none() {
        return Ok(format!("{tag} charges no tariffs, and none fall on it."));
    }
    let mut text = format!("{tag}'s tariffs raised {raised:.0} last week.");
    if let Some(law) = law {
        text.push('\n');
        text.push_str(&law);
    }
    if !lines.is_empty() {
        text.push_str("\nIt charges:\n");
        text.push_str(&lines.join("\n"));
    }
    if !against.is_empty() {
        text.push_str("\nFalling on it:\n");
        text.push_str(&against.join("\n"));
    }
    Ok(text)
}

fn trade_lands(session: &GameSession, tag: moc_core::CountryTag) -> Result<String, String> {
    let Some(reports) = session.state.lands.get(&tag) else {
        return Ok(format!(
            "{tag} is all in one piece: nothing has to be carried between its parts."
        ));
    };
    let mut lines = vec![format!("{tag} is in {} pieces:", reports.len())];
    for report in reports {
        let place = session.land_name(report);
        lines.push(if report.home {
            format!(
                "  {place} (home): {:.0} people, {:.0} trade capacity, {:.0} carried for the rest",
                report.people, report.port, report.need
            )
        } else {
            format!(
                "  {place}: {:.0} people, {:.0} trade capacity of its own; needs {:.0} carried a week, {:.0}% of it served",
                report.people,
                report.port,
                report.need,
                report.served * 100.0
            )
        });
    }
    Ok(lines.join("\n"))
}

fn trade_capacity(session: &GameSession, tag: moc_core::CountryTag) -> Result<String, String> {
    let mut states = session.trade_capacity_by_state(tag);
    if states.is_empty() {
        return Ok(format!(
            "{tag} has no trade capacity: no port has run yet. A port needs a coast and ships to run on."
        ));
    }
    states.sort_by(|a, b| b.1.total_cmp(&a.1));
    let total: f32 = states.iter().map(|(_, capacity)| capacity).sum();
    let used: f32 = session
        .state
        .trades
        .of(tag)
        .map(|trade| trade.last.delivered)
        .sum();
    let mut lines = vec![format!(
        "{tag}: {used:.0} of {total:.0} trade capacity used, in {} states",
        states.len()
    )];
    lines.extend(
        states
            .into_iter()
            .take(10)
            .map(|(state, capacity)| format!("  state {}: {capacity:.1}", state.0)),
    );
    Ok(lines.join("\n"))
}

fn trade_list(session: &GameSession, tag: moc_core::CountryTag) -> Result<String, String> {
    let catalogue = session.catalogue();
    let orders: Vec<_> = session.state.trades.of(tag).collect();
    if orders.is_empty() {
        return Ok(format!("{tag} has no trades."));
    }
    let mut net = 0.0;
    let mut lines = Vec::new();
    for trade in orders {
        let name = catalogue
            .get(trade.good)
            .map_or("?", |good| good.name.as_str());
        let partner = match trade.partner {
            moc_core::TradePartner::World => "the world market".to_owned(),
            moc_core::TradePartner::Country(other) => other.to_string(),
        };
        net += trade.profit();
        lines.push(format!(
            "{}: {} {} {name}, {} a week, {:.1} delivered at {:.1} (worth {:.1} at home), {:+.0}",
            trade.id,
            trade.direction.name(),
            if trade.direction == moc_core::TradeDirection::Import {
                "from"
            } else {
                "to"
            },
            trade.amount,
            trade.last.delivered,
            trade.last.price,
            trade.last.domestic,
            trade.profit(),
        ) + &format!(" ({partner})"));
    }
    lines.push(format!(
        "Against selling and buying at home: {net:+.0} a week."
    ));
    Ok(lines.join("\n"))
}

fn trade_world(session: &GameSession, good: Option<&&str>) -> Result<String, String> {
    let catalogue = session.catalogue();
    let name = |id| catalogue.get(id).map_or("?", |good| good.name.as_str());
    let line = |id, quote: moc_core::trade::WorldQuote| {
        format!(
            "{}: {:.1} (began at {:.1}), {:.0} offered, {:.0} wanted",
            name(id),
            quote.price,
            quote.anchor,
            quote.offered,
            quote.wanted
        )
    };
    if let Some(key) = good {
        let id = catalogue
            .id_of(key)
            .ok_or_else(|| format!("`{key}` is not a good."))?;
        let quote = session.state.world_market.quote(id);
        return Ok(if quote.price > 0.0 {
            line(id, quote)
        } else {
            format!("{} has not been traded on the world market yet.", name(id))
        });
    }
    let mut all: Vec<_> = session.state.world_market.quotes().collect();
    if all.is_empty() {
        return Ok("Nothing has been traded on the world market yet.".to_owned());
    }
    all.sort_by(|a, b| (b.1.offered + b.1.wanted).total_cmp(&(a.1.offered + a.1.wanted)));
    Ok(all
        .into_iter()
        .take(15)
        .map(|(id, quote)| line(id, quote))
        .collect::<Vec<_>>()
        .join("\n"))
}

/// `diplomacy ...`: transit access agreements and the offers that lead to them.
fn run_diplomacy(args: &[&str], session: &mut GameSession) -> Result<String, String> {
    let share_of = |text: &str| -> Result<f32, String> {
        text.trim_end_matches('%')
            .parse::<f32>()
            .map(|percent| percent / 100.0)
            .map_err(|_| format!("`{text}` is not a share: say 20 for 20%."))
    };
    let tag_of = |text: &str| -> Result<moc_core::CountryTag, String> {
        moc_core::CountryTag::new(&text.to_ascii_uppercase())
            .map_err(|_| format!("`{text}` is not a country tag."))
    };
    let id_of = |text: &str| -> Result<u32, String> {
        text.parse()
            .map_err(|_| format!("`{text}` is not an agreement."))
    };
    match args {
        [] | ["list"] => {
            let player = session
                .state
                .player
                .ok_or_else(|| "Take a country first: `tag <tag>`.".to_owned())?;
            let all: Vec<_> = session.state.diplomacy.of(player).collect();
            if all.is_empty() {
                return Ok("No agreements and no offers.".to_owned());
            }
            Ok(all
                .into_iter()
                .map(|transit| {
                    let other = transit.other(player);
                    let role = if transit.requester == player {
                        "you use their ports"
                    } else {
                        "they use yours"
                    };
                    let state = if transit.is_active() {
                        "in force".to_owned()
                    } else if transit.awaits(player) {
                        "waiting for YOUR answer".to_owned()
                    } else {
                        "waiting for their answer".to_owned()
                    };
                    format!(
                        "{}: {other}, {role}, {:.0}% of the ports for {} GSC a week, {state}",
                        transit.id,
                        transit.share * 100.0,
                        transit.payment
                    )
                })
                .collect::<Vec<_>>()
                .join("\n"))
        }
        ["notices"] => {
            let player = session
                .state
                .player
                .ok_or_else(|| "Take a country first: `tag <tag>`.".to_owned())?;
            let notices: Vec<_> = session.state.diplomacy.notices_for(player).collect();
            if notices.is_empty() {
                return Ok("Nothing to report.".to_owned());
            }
            Ok(notices
                .iter()
                .rev()
                .take(10)
                .map(|notice| notice.text.clone())
                .collect::<Vec<_>>()
                .join("\n"))
        }
        ["request", tag, share, payment, rest @ ..] if rest.len() <= 1 => {
            let grantor = tag_of(tag)?;
            let payment: i64 = payment
                .parse()
                .map_err(|_| format!("`{payment}` is not a price."))?;
            let restricted = match rest {
                [] | ["free"] => false,
                ["restricted"] => true,
                [other] => {
                    return Err(format!(
                        "`{other}`: say `restricted` or `free` (the default)."
                    ));
                }
                _ => unreachable!("the pattern allows at most one"),
            };
            session.request_transit(grantor, share_of(share)?, payment, restricted)
        }
        ["accept", id] => {
            let id = id_of(id)?;
            if session.state.diplomacy.release(id).is_some() {
                session.answer_release(id, moc_core::ReleaseReply::Accept)
            } else {
                session.answer_transit(id, moc_core::TransitReply::Accept)
            }
        }
        ["reject", id] => {
            let id = id_of(id)?;
            if session.state.diplomacy.release(id).is_some() {
                session.answer_release(id, moc_core::ReleaseReply::Reject)
            } else {
                session.answer_transit(id, moc_core::TransitReply::Reject)
            }
        }
        ["end", id] => {
            let id = id_of(id)?;
            if session.state.diplomacy.release(id).is_some() {
                session.end_release(id)
            } else {
                session.end_transit(id)
            }
        }
        ["counter", id, share, payment, rest @ ..] if rest.len() <= 1 => {
            let payment: i64 = payment
                .parse()
                .map_err(|_| format!("`{payment}` is not a price."))?;
            let restricted = matches!(rest, ["restricted"]);
            session.answer_transit(
                id_of(id)?,
                moc_core::TransitReply::Counter {
                    share: share_of(share)?,
                    payment,
                    restricted,
                },
            )
        }
        // Talks about an embargo: `counter <id> <payment> <days>` has no share.
        ["counter-release", id, payment, days] => {
            let payment: i64 = payment
                .parse()
                .map_err(|_| format!("`{payment}` is not a price."))?;
            let guarantee_days: u32 = days
                .parse()
                .map_err(|_| format!("`{days}` is not a number of days."))?;
            session.answer_release(
                id_of(id)?,
                moc_core::ReleaseReply::Counter {
                    payment,
                    guarantee_days,
                },
            )
        }
        ["embargo", tag, how] => {
            let (to_them, from_them) = match *how {
                "to" => (true, false),
                "from" => (false, true),
                "both" => (true, true),
                other => {
                    return Err(format!(
                        "`{other}`: `to` (you sell them nothing), `from` (they sell you nothing) or `both`."
                    ));
                }
            };
            session.embargo(tag_of(tag)?, to_them, from_them)
        }
        ["lift", tag] => session.lift_embargo(tag_of(tag)?),
        ["improve", tag] => session.campaign(tag_of(tag)?, Some(moc_core::Campaign::Improve)),
        ["worsen", tag] => session.campaign(tag_of(tag)?, Some(moc_core::Campaign::Worsen)),
        ["stop", tag] => session.campaign(tag_of(tag)?, None),
        ["release", tag, payment, days] => {
            let payment: i64 = payment
                .parse()
                .map_err(|_| format!("`{payment}` is not a price."))?;
            let days: u32 = days
                .parse()
                .map_err(|_| format!("`{days}` is not a number of days."))?;
            session.propose_release(tag_of(tag)?, payment, days)
        }
        ["opinion", tag] => {
            let tag = tag_of(tag)?;
            let value = session
                .opinion_of_player(tag)
                .ok_or_else(|| "Take a country first.".to_owned())?;
            Ok(format!(
                "{tag} thinks of you: {} ({value:+.1}).",
                moc_core::diplomacy::describe_opinion(value)
            ))
        }
        _ => Err(
            "`diplomacy [list|notices|request|accept|reject|counter|end] ...`: see `help`."
                .to_owned(),
        ),
    }
}

/// `tastes`: the taboos and fixations peoples and faiths have for good.
fn run_tastes(args: &[&str], session: &GameSession) -> Result<String, String> {
    if !args.is_empty() {
        return Err("`tastes` takes no arguments.".to_owned());
    }
    let rules = session.state.tastes.rules();
    if rules.is_empty() {
        return Ok("No people or faith has a taboo or a fixation.".to_owned());
    }
    Ok(rules
        .iter()
        .map(|rule| {
            if rule.kind == moc_core::TasteKind::Taboo {
                match &rule.source {
                    Some(source) => format!(
                        "taboo: {} will never consume {} that comes from {}",
                        rule.group, rule.good, source
                    ),
                    None => format!("taboo: {} will never consume {}", rule.group, rule.good),
                }
            } else {
                format!(
                    "{}: {} consumes {} {}% more",
                    rule.kind.key(),
                    rule.group,
                    rule.good,
                    (rule.strength * 100.0).round()
                )
            }
        })
        .collect::<Vec<_>>()
        .join("\n"))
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

/// The tier keywords `annex` accepts before an id, lowercase.
const ANNEX_TIERS: [&str; 4] = ["continent", "region", "state", "province"];

fn run_annex(args: &[&str], session: &mut GameSession) -> Result<String, String> {
    let player = session.state.player.ok_or_else(|| {
        "No player country to annex into — observing, so there is nothing to annex for.".to_owned()
    })?;

    let Some(&first) = args.first() else {
        return Err(
            "`annex` needs a target: a country tag (`annex USA`) or a tier and id \
             (`annex state 12`)."
                .to_owned(),
        );
    };
    let tier = first.to_ascii_lowercase();

    if ANNEX_TIERS.contains(&tier.as_str()) {
        let Some(&id) = args.get(1) else {
            return Err(format!("`annex {tier}` needs an id: `annex {tier} <id>`."));
        };
        if args.len() > 2 {
            return Err(format!("`annex {tier} {id}` takes no further arguments."));
        }
        let provinces = resolve_tier(session, &tier, id)?;
        session.annex_provinces(&provinces, player)
    } else {
        if args.len() > 1 {
            return Err(format!(
                "`annex {first}` looks like a country tag, which takes no further arguments."
            ));
        }
        let target = CountryTag::new(first)
            .map_err(|_| format!("`{first}` is not a valid three-letter country tag."))?;
        session.annex_country(target, player)
    }
}

/// Resolves a tier keyword and id into the provinces it names.
fn resolve_tier(session: &GameSession, tier: &str, id: &str) -> Result<Vec<ProvinceId>, String> {
    let Some(provinces) = session.world.provinces.as_ref() else {
        return Err("This map has no province layer to annex from.".to_owned());
    };
    let hierarchy = &provinces.hierarchy;

    match tier {
        "province" => {
            let raw: u32 = id
                .parse()
                .map_err(|_| format!("`{id}` is not a valid province id."))?;
            let province = ProvinceId(raw);
            if hierarchy.province(province).is_none() {
                return Err(format!("No province with id {raw}."));
            }
            Ok(vec![province])
        }
        "state" => {
            let raw: u16 = id
                .parse()
                .map_err(|_| format!("`{id}` is not a valid state id."))?;
            let state = StateId(raw);
            if hierarchy.state(state).is_none() {
                return Err(format!("No state with id {raw}."));
            }
            Ok(hierarchy.provinces_of_state(state).to_vec())
        }
        "region" => {
            let raw: u16 = id
                .parse()
                .map_err(|_| format!("`{id}` is not a valid region id."))?;
            let region = RegionId(raw);
            if hierarchy.region(region).is_none() {
                return Err(format!("No region with id {raw}."));
            }
            Ok(hierarchy.provinces_of_region(region))
        }
        "continent" => {
            let continent = parse_continent(id).ok_or_else(|| {
                format!("`{id}` is not a continent. Try a name like `africa` or `north_america`.")
            })?;
            Ok(hierarchy.provinces_of_continent(continent))
        }
        _ => unreachable!("checked by the caller against `ANNEX_TIERS`"),
    }
}

/// Matches a continent by its stable key (`north_america`) or its display
/// name (`North America`), case-insensitively either way, so both what a
/// player would guess and what the game itself shows work.
fn parse_continent(text: &str) -> Option<Continent> {
    let key = text.trim().to_ascii_lowercase().replace(' ', "_");
    Continent::ALL.into_iter().find(|continent| {
        continent.key() == key || continent.name().eq_ignore_ascii_case(text.trim())
    })
}

fn run_tag(args: &[&str], session: &mut GameSession) -> Result<String, String> {
    let Some(&raw) = args.first() else {
        return Err("`tag` needs a country: `tag USA`.".to_owned());
    };
    if args.len() > 1 {
        return Err(format!("`tag {raw}` takes no further arguments."));
    }
    let target = CountryTag::new(raw)
        .map_err(|_| format!("`{raw}` is not a valid three-letter country tag."))?;
    session.set_player(target)
}

fn run_observer(args: &[&str], session: &mut GameSession) -> Result<String, String> {
    if !args.is_empty() {
        return Err("`observer` takes no arguments.".to_owned());
    }
    Ok(session.set_observer())
}

/// `build <building> <count>` — puts up buildings in the selected
/// province.
///
/// Deliberately operates on the *selected* province rather than taking a name:
/// a pool belongs to a province and an owner together, and clicking a province
/// is how a player names both at once.
/// `capital state|country [province]` — moves a seat of government.
///
/// Free by design. Where a country sits is a decision rather than an expense,
/// and a capital is load-bearing: it counts as one Public Works that nobody
/// built, so moving one moves a state's ability to build anything at all.
fn run_capital(args: &[&str], session: &mut GameSession) -> Result<String, String> {
    let scope = args
        .first()
        .copied()
        .ok_or("Usage: capital state|country [province]")?;
    let province = match args.get(1) {
        Some(text) => ProvinceId(
            text.parse::<u32>()
                .map_err(|_| format!("`{text}` is not a province id"))?,
        ),
        None => session
            .selected_province()
            .ok_or("Select a province, or name one")?,
    };
    match scope {
        "state" => session.set_state_capital(province),
        "country" => session.set_country_capital(province),
        other => Err(format!("`{other}` is neither state nor country")),
    }
}

fn run_build(args: &[&str], session: &mut GameSession) -> Result<String, String> {
    let (kind, count, good) = match args {
        [kind, count] => (kind, count, None),
        [kind, count, good] => (kind, count, Some(good.to_ascii_lowercase())),
        _ => {
            return Err(
                "Usage: build <building> <count> [good], e.g. build mineshaft 2 iron".to_owned(),
            );
        }
    };
    let kind = kind.to_ascii_lowercase();
    let Some(building) = moc_core::Building::ALL
        .into_iter()
        .find(|building| building.key() == kind)
    else {
        let keys: Vec<&str> = moc_core::Building::ALL
            .into_iter()
            .map(moc_core::Building::key)
            .collect();
        return Err(format!(
            "`{kind}` is not a building. Try one of: {}.",
            keys.join(", ")
        ));
    };
    let count: u32 = count
        .parse()
        .map_err(|_| format!("`{count}` is not a number."))?;

    let Some(province) = session.selected else {
        return Err("Select a province first — buildings go up in the selected one.".to_owned());
    };
    match good {
        Some(good) => session.build_subtype(province, building, &good, count),
        None => session.build(province, building, count),
    }
}

/// Puts up finished buildings in the selected province at no cost, for trying things out.
fn run_place(args: &[&str], session: &mut GameSession) -> Result<String, String> {
    let (kind, count, good) = match args {
        [kind, count] => (kind, count, None),
        [kind, count, good] => (kind, count, Some(good.to_ascii_lowercase())),
        _ => {
            return Err(
                "Usage: place <building> <count> [good], e.g. place mineshaft 4 coal".to_owned(),
            );
        }
    };
    let kind = kind.to_ascii_lowercase();
    let Some(building) = moc_core::Building::ALL
        .into_iter()
        .find(|building| building.key() == kind)
    else {
        return Err(format!("`{kind}` is not a building."));
    };
    let count: u32 = count
        .parse()
        .map_err(|_| format!("`{count}` is not a number."))?;
    let Some(province) = session.selected else {
        return Err("Select a province first — buildings go up in the selected one.".to_owned());
    };
    let placed = session.place_finished(province, building, count)?;
    // Set to it at once: putting up is free and instant here, so switching is too.
    match good {
        Some(good) => session.specialise(province, building, &good, count),
        None => Ok(placed),
    }
}

fn run_error(args: &[&str]) -> Result<String, String> {
    if !args.is_empty() {
        return Err("`error` takes no arguments.".to_owned());
    }
    let errors = crate::errorlog::snapshot();
    if errors.is_empty() {
        return Ok("No errors logged this session.".to_owned());
    }
    Ok(errors.join("\n"))
}

fn run_copyerrorlog(console: &mut Console, args: &[&str]) -> Result<String, String> {
    if !args.is_empty() {
        return Err("`copyerrorlog` takes no arguments.".to_owned());
    }
    let errors = crate::errorlog::snapshot();
    if errors.is_empty() {
        return Err("No errors logged this session — nothing to copy.".to_owned());
    }
    let count = errors.len();
    console.pending_clipboard = Some(errors.join("\n"));
    Ok(format!(
        "Copied {count} error{} to the clipboard.",
        if count == 1 { "" } else { "s" }
    ))
}

fn run_clearerrorlog(args: &[&str]) -> Result<String, String> {
    if !args.is_empty() {
        return Err("`clearerrorlog` takes no arguments.".to_owned());
    }
    let count = crate::errorlog::clear();
    Ok(if count == 0 {
        "Error log was already empty.".to_owned()
    } else {
        format!(
            "Cleared {count} error{} from the log.",
            if count == 1 { "" } else { "s" }
        )
    })
}

/// Draws the console panel, if open, and the province selector's bottom bar,
/// if that tool is active — independently, since either can be visible
/// without the other.
pub fn draw(ui: &mut egui::Ui, console: &mut Console, actions: &mut Vec<Action>) {
    // `copyerrorlog` runs without a UI context to call `copy_text` from, so
    // it leaves the text here for the next draw to actually copy.
    if let Some(text) = console.pending_clipboard.take() {
        ui.ctx().copy_text(text);
    }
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
                .fill(theme::background().gamma_multiply(0.97))
                .inner_margin(egui::Margin::symmetric(14, 10))
                .stroke(egui::Stroke::new(1.0, theme::border())),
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
                                .color(theme::text_dim())
                                .italics(),
                        );
                    }
                    for line in &console.log {
                        let color = match line.kind {
                            LineKind::Command => theme::text_dim(),
                            LineKind::Info => theme::text(),
                            LineKind::Error => theme::danger(),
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
                .fill(theme::panel())
                .inner_margin(egui::Margin::symmetric(14, 8))
                .stroke(egui::Stroke::new(1.0, theme::border())),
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
        test_session_with(
            moc_core::Catalogue::default(),
            moc_core::Cultures::default(),
        )
    }

    fn test_session_with(
        catalogue: moc_core::Catalogue,
        cultures: moc_core::Cultures,
    ) -> GameSession {
        let world = Arc::new(WorldMap {
            geometry: moc_geo::MapGeometry::default(),
            feature_tags: Vec::new(),
            countries: BTreeMap::new(),
            provinces: None,
            border_twins: std::collections::HashMap::new(),
            border_owner: Vec::new(),
            water: None,
        });
        GameSession::start(
            ScenarioId::GrandCampaign1836,
            None,
            false,
            true,
            world,
            Arc::new(tiny_tree()),
            Arc::new(catalogue),
            Arc::new(cultures),
            &StartingLevels::default(),
            (100, 100),
        )
    }

    /// A session with the shipped goods and tastes.
    fn shipped_session() -> GameSession {
        let assets = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
        let catalogue = moc_core::Catalogue::load(&assets).unwrap();
        let cultures = moc_core::Cultures::load(&assets).unwrap();
        let mut session = test_session_with(catalogue, cultures);
        session.state.tastes = session.cultures.tastes().clone();
        session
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

    // --- annex -----------------------------------------------------------

    #[test]
    fn annex_removes_the_named_country_and_reports_it() {
        let mut console = Console::default();
        let mut session = test_session();
        session
            .state
            .insert_country(Country::new(tag("SOM"), "Somalia"));
        session
            .state
            .insert_country(Country::new(tag("ENG"), "England"));
        session.state.player = Some(tag("ENG"));

        run(&mut console, &mut session, "annex SOM");

        assert_eq!(last_kind(&console), LineKind::Info);
        assert!(last_line(&console).contains("Somalia"));
        assert!(session.state.country(tag("SOM")).is_none());
    }

    #[test]
    fn annex_lowercases_and_uppercases_the_tag_the_same_way_country_tags_do() {
        let mut console = Console::default();
        let mut session = test_session();
        session
            .state
            .insert_country(Country::new(tag("SOM"), "Somalia"));
        session
            .state
            .insert_country(Country::new(tag("ENG"), "England"));
        session.state.player = Some(tag("ENG"));

        run(&mut console, &mut session, "annex som");

        assert!(session.state.country(tag("SOM")).is_none());
    }

    #[test]
    fn annex_with_no_player_is_reported_rather_than_silently_ignored() {
        let mut console = Console::default();
        let mut session = test_session();
        session
            .state
            .insert_country(Country::new(tag("SOM"), "Somalia"));

        run(&mut console, &mut session, "annex SOM");

        assert_eq!(last_kind(&console), LineKind::Error);
        assert!(session.state.country(tag("SOM")).is_some());
    }

    #[test]
    fn annex_rejects_a_country_annexing_itself() {
        let mut console = Console::default();
        let mut session = test_session();
        session
            .state
            .insert_country(Country::new(tag("ENG"), "England"));
        session.state.player = Some(tag("ENG"));

        run(&mut console, &mut session, "annex ENG");

        assert_eq!(last_kind(&console), LineKind::Error);
        assert!(session.state.country(tag("ENG")).is_some());
    }

    #[test]
    fn annex_for_a_country_the_map_does_not_have_is_an_error() {
        let mut console = Console::default();
        let mut session = test_session();
        session
            .state
            .insert_country(Country::new(tag("ENG"), "England"));
        session.state.player = Some(tag("ENG"));

        run(&mut console, &mut session, "annex ZZZ");

        assert_eq!(last_kind(&console), LineKind::Error);
        assert!(last_line(&console).contains("ZZZ"));
    }

    #[test]
    fn annex_rejects_extra_arguments_after_a_country_tag() {
        let mut console = Console::default();
        let mut session = test_session();
        session
            .state
            .insert_country(Country::new(tag("SOM"), "Somalia"));
        session.state.player = Some(tag("ENG"));

        run(&mut console, &mut session, "annex SOM extra");

        assert_eq!(last_kind(&console), LineKind::Error);
        assert!(session.state.country(tag("SOM")).is_some());
    }

    #[test]
    fn annex_with_no_arguments_is_reported() {
        let mut console = Console::default();
        let mut session = test_session();
        session.state.player = Some(tag("ENG"));

        run(&mut console, &mut session, "annex");

        assert_eq!(last_kind(&console), LineKind::Error);
    }

    #[test]
    fn annex_tier_without_an_id_is_reported() {
        let mut console = Console::default();
        let mut session = test_session();
        session.state.player = Some(tag("ENG"));

        run(&mut console, &mut session, "annex state");

        assert_eq!(last_kind(&console), LineKind::Error);
    }

    #[test]
    fn annex_tier_rejects_extra_arguments_after_the_id() {
        let mut console = Console::default();
        let mut session = test_session();
        session.state.player = Some(tag("ENG"));

        run(&mut console, &mut session, "annex state 1 extra");

        assert_eq!(last_kind(&console), LineKind::Error);
    }

    #[test]
    fn annex_tier_with_no_province_layer_is_reported() {
        let mut console = Console::default();
        let mut session = test_session();
        session.state.player = Some(tag("ENG"));

        run(&mut console, &mut session, "annex state 1");

        assert_eq!(last_kind(&console), LineKind::Error);
        assert!(last_line(&console).contains("province layer"));
    }

    #[test]
    fn parse_continent_matches_the_key_and_the_display_name_case_insensitively() {
        assert_eq!(parse_continent("africa"), Some(Continent::Africa));
        assert_eq!(parse_continent("Africa"), Some(Continent::Africa));
        assert_eq!(
            parse_continent("north_america"),
            Some(Continent::NorthAmerica)
        );
        assert_eq!(
            parse_continent("North America"),
            Some(Continent::NorthAmerica)
        );
        assert_eq!(
            parse_continent("NORTH AMERICA"),
            Some(Continent::NorthAmerica)
        );
        assert_eq!(parse_continent("atlantis"), None);
    }

    /// A session with a real, tiny hierarchy — one province each in two
    /// states, on one continent — for exercising `annex`'s tier resolution,
    /// which `test_session`'s map-less fixture cannot reach.
    fn session_with_hierarchy() -> GameSession {
        let hierarchy = moc_map::Hierarchy::assemble(
            vec![
                moc_map::ProvinceRow {
                    color: moc_map::Rgb([1, 0, 0]),
                    name: "Alpha".to_owned(),
                    state: "west".to_owned(),
                    is_water: false,
                },
                moc_map::ProvinceRow {
                    color: moc_map::Rgb([2, 0, 0]),
                    name: "Beta".to_owned(),
                    state: "east".to_owned(),
                    is_water: false,
                },
            ],
            vec![
                moc_map::StateRow {
                    key: "west".to_owned(),
                    name: "West".to_owned(),
                    region: "reg".to_owned(),
                    country: Some("USA".to_owned()),
                },
                moc_map::StateRow {
                    key: "east".to_owned(),
                    name: "East".to_owned(),
                    region: "reg".to_owned(),
                    country: Some("FRA".to_owned()),
                },
            ],
            vec![moc_map::RegionRow {
                key: "reg".to_owned(),
                name: "Region".to_owned(),
                continent: "europe".to_owned(),
            }],
        )
        .expect("fixture hierarchy is valid");
        let raster =
            moc_map::ProvinceRaster::from_pixels(1, 1, &[moc_map::Rgb([0, 0, 0])], &hierarchy)
                .expect("a single dummy pixel is enough: annexing never reads the raster");

        let world = Arc::new(WorldMap {
            geometry: moc_geo::MapGeometry::default(),
            feature_tags: Vec::new(),
            countries: BTreeMap::new(),
            provinces: Some(crate::world::Provinces {
                sea: None,
                toll_history: Vec::new(),
                canals: Vec::new(),
                hierarchy,
                raster,
                overlay: moc_map::ProvinceOverlay::default(),
                population: moc_map::PopulationTable::default(),
                country_population: BTreeMap::new(),
                historical_names: moc_map::HistoricalNames::default(),
                resources: Default::default(),
                capitals: Default::default(),
                cultures: Default::default(),
                languages: Default::default(),
                subprovinces: Default::default(),
                sub_overlay: None,
            }),
            border_twins: std::collections::HashMap::new(),
            border_owner: Vec::new(),
            water: None,
        });

        let mut state = moc_core::GameState::new(ScenarioId::GrandCampaign1836);
        state.insert_country(Country::new(tag("USA"), "United States"));
        state.insert_country(Country::new(tag("FRA"), "France"));
        state.insert_country(Country::new(tag("ENG"), "England"));
        state.player = Some(tag("ENG"));

        GameSession::resume(
            state,
            world,
            Arc::new(tiny_tree()),
            Arc::new(moc_core::Catalogue::default()),
            Arc::new(moc_core::Cultures::default()),
            (100, 100),
        )
    }

    #[test]
    fn annex_state_moves_its_provinces() {
        let mut console = Console::default();
        let mut session = session_with_hierarchy();

        run(&mut console, &mut session, "annex state 0");

        assert_eq!(last_kind(&console), LineKind::Info);
        assert_eq!(session.state.province_owner(0), Some(tag("ENG")));
    }

    #[test]
    fn annex_province_rejects_an_unknown_id() {
        let mut console = Console::default();
        let mut session = session_with_hierarchy();

        run(&mut console, &mut session, "annex province 99");

        assert_eq!(last_kind(&console), LineKind::Error);
        assert_eq!(session.state.province_owner(99), None);
    }

    #[test]
    fn annex_continent_accepts_the_display_name_case_insensitively() {
        let mut console = Console::default();
        let mut session = session_with_hierarchy();

        run(&mut console, &mut session, "annex continent Europe");

        assert_eq!(last_kind(&console), LineKind::Info);
        assert_eq!(session.state.province_owner(0), Some(tag("ENG")));
        assert_eq!(session.state.province_owner(1), Some(tag("ENG")));
    }

    // --- tag / observer ----------------------------------------------------

    #[test]
    fn tag_switches_to_the_named_country() {
        let mut console = Console::default();
        let mut session = test_session();
        session
            .state
            .insert_country(Country::new(tag("USA"), "United States"));
        session.state.player = Some(tag("ENG"));

        run(&mut console, &mut session, "tag USA");

        assert_eq!(last_kind(&console), LineKind::Info);
        assert!(last_line(&console).contains("United States"));
        assert_eq!(session.state.player, Some(tag("USA")));
    }

    #[test]
    fn tag_lowercases_and_uppercases_the_tag_the_same_way_country_tags_do() {
        let mut console = Console::default();
        let mut session = test_session();
        session
            .state
            .insert_country(Country::new(tag("USA"), "United States"));

        run(&mut console, &mut session, "tag usa");

        assert_eq!(session.state.player, Some(tag("USA")));
    }

    #[test]
    fn tag_for_a_country_the_map_does_not_have_is_an_error() {
        let mut console = Console::default();
        let mut session = test_session();

        run(&mut console, &mut session, "tag ZZZ");

        assert_eq!(last_kind(&console), LineKind::Error);
        assert!(last_line(&console).contains("ZZZ"));
        assert_eq!(session.state.player, None);
    }

    #[test]
    fn tag_with_no_arguments_is_reported() {
        let mut console = Console::default();
        let mut session = test_session();

        run(&mut console, &mut session, "tag");

        assert_eq!(last_kind(&console), LineKind::Error);
    }

    #[test]
    fn tag_rejects_extra_arguments() {
        let mut console = Console::default();
        let mut session = test_session();
        session
            .state
            .insert_country(Country::new(tag("USA"), "United States"));

        run(&mut console, &mut session, "tag USA extra");

        assert_eq!(last_kind(&console), LineKind::Error);
        assert_eq!(session.state.player, None);
    }

    #[test]
    fn observer_clears_the_player() {
        let mut console = Console::default();
        let mut session = test_session();
        session
            .state
            .insert_country(Country::new(tag("USA"), "United States"));
        session.state.player = Some(tag("USA"));

        run(&mut console, &mut session, "observer");

        assert_eq!(last_kind(&console), LineKind::Info);
        assert_eq!(session.state.player, None);
    }

    #[test]
    fn observer_rejects_arguments() {
        let mut console = Console::default();
        let mut session = test_session();
        session
            .state
            .insert_country(Country::new(tag("USA"), "United States"));
        session.state.player = Some(tag("USA"));

        run(&mut console, &mut session, "observer USA");

        assert_eq!(last_kind(&console), LineKind::Error);
        // Nothing should have changed.
        assert_eq!(session.state.player, Some(tag("USA")));
    }

    // --- error / copyerrorlog ------------------------------------------------
    //
    // The error log these read from is one process-wide buffer (see
    // `errorlog`), shared with every other test in this binary. None of these
    // may assume it starts empty or ends up holding only what they put in
    // it — each seeds a uniquely marked line and asserts only that its own
    // marker shows up with the right text, which holds regardless of what
    // else is being recorded concurrently.

    #[test]
    fn error_rejects_arguments() {
        let mut console = Console::default();
        let mut session = test_session();

        run(&mut console, &mut session, "error USA");

        assert_eq!(last_kind(&console), LineKind::Error);
    }

    #[test]
    fn copyerrorlog_rejects_arguments() {
        let mut console = Console::default();
        let mut session = test_session();

        run(&mut console, &mut session, "copyerrorlog USA");

        assert_eq!(last_kind(&console), LineKind::Error);
        assert!(console.pending_clipboard.is_none());
    }

    #[test]
    fn error_lists_a_recorded_error() {
        let _guard = crate::errorlog::TEST_LOCK
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        crate::errorlog::record_error(
            "[test::error_lists_a_recorded_error] a specific problem".to_owned(),
        );
        let mut console = Console::default();
        let mut session = test_session();

        run(&mut console, &mut session, "error");

        assert_eq!(last_kind(&console), LineKind::Info);
        assert!(last_line(&console).contains("error_lists_a_recorded_error"));
        assert!(last_line(&console).contains("a specific problem"));
    }

    #[test]
    fn copyerrorlog_copies_a_recorded_error_to_the_clipboard() {
        let _guard = crate::errorlog::TEST_LOCK
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        crate::errorlog::record_error(
            "[test::copyerrorlog_copies_a_recorded_error_to_the_clipboard] copy me".to_owned(),
        );
        let mut console = Console::default();
        let mut session = test_session();

        run(&mut console, &mut session, "copyerrorlog");

        assert_eq!(last_kind(&console), LineKind::Info);
        assert!(last_line(&console).contains("Copied"));
        let clipboard = console
            .pending_clipboard
            .as_deref()
            .expect("copyerrorlog should have queued something to copy");
        assert!(clipboard.contains("copyerrorlog_copies_a_recorded_error_to_the_clipboard"));
        assert!(clipboard.contains("copy me"));
    }

    #[test]
    fn clearerrorlog_rejects_arguments() {
        let mut console = Console::default();
        let mut session = test_session();

        run(&mut console, &mut session, "clearerrorlog USA");

        assert_eq!(last_kind(&console), LineKind::Error);
    }

    #[test]
    fn clearerrorlog_empties_the_error_log() {
        let _guard = crate::errorlog::TEST_LOCK
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        crate::errorlog::record_error(
            "[test::clearerrorlog_empties_the_error_log] gone".to_owned(),
        );
        let mut console = Console::default();
        let mut session = test_session();

        run(&mut console, &mut session, "clearerrorlog");

        assert_eq!(last_kind(&console), LineKind::Info);
        assert!(last_line(&console).contains("Cleared"));
        assert!(crate::errorlog::snapshot().is_empty());
    }

    #[test]
    fn clearerrorlog_reports_when_already_empty() {
        let _guard = crate::errorlog::TEST_LOCK
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        crate::errorlog::clear();
        let mut console = Console::default();
        let mut session = test_session();

        run(&mut console, &mut session, "clearerrorlog");

        assert_eq!(last_kind(&console), LineKind::Info);
        assert!(last_line(&console).contains("already empty"));
    }

    #[test]
    fn error_reports_none_left_after_clearerrorlog() {
        // Exercises the two commands together, the way a player actually
        // would: clear the log, then confirm `error` agrees there is
        // nothing left to show.
        let _guard = crate::errorlog::TEST_LOCK
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        crate::errorlog::record_error(
            "[test::error_reports_none_left_after_clearerrorlog] stale".to_owned(),
        );
        let mut console = Console::default();
        let mut session = test_session();

        run(&mut console, &mut session, "clearerrorlog");
        run(&mut console, &mut session, "error");

        assert_eq!(last_kind(&console), LineKind::Info);
        assert!(last_line(&console).contains("No errors logged"));
    }

    #[test]
    fn clear_log_empties_the_history() {
        let mut console = Console::default();
        let mut session = test_session();
        run(&mut console, &mut session, "help");
        assert!(!console.log.is_empty());

        console.clear_log();

        assert!(console.log.is_empty());
    }

    #[test]
    fn fad_starts_a_craze_and_trends_lists_it() {
        let mut console = Console::default();
        let mut session = shipped_session();
        run(&mut console, &mut session, "trends");
        assert!(last_line(&console).contains("No fad"));

        run(
            &mut console,
            &mut session,
            "fad cooking_oil culture:amish 3",
        );
        assert_eq!(
            last_kind(&console),
            LineKind::Info,
            "{}",
            last_line(&console)
        );
        assert_eq!(session.state.trends.len(), 1);
        let trend = &session.state.trends[0];
        assert_eq!(trend.kind, moc_core::TasteKind::Fad);
        assert_eq!(trend.good, "cooking_oil");
        assert_eq!(trend.strength, 3.0);

        run(&mut console, &mut session, "disfavour cooking_oil");
        assert_eq!(session.state.trends.len(), 2);
        run(&mut console, &mut session, "trends");
        let listed = last_line(&console);
        assert!(
            listed.contains("fad for cooking_oil among culture:amish"),
            "{listed}"
        );
        assert!(
            listed.contains("disfavour for cooking_oil among everyone"),
            "{listed}"
        );
    }

    #[test]
    fn fad_refuses_what_it_cannot_do() {
        let mut console = Console::default();
        let mut session = shipped_session();
        for line in [
            "fad",
            "fad not_a_good",
            "fad tungsten",
            "fad cooking_oil nowhere",
            "fad cooking_oil everyone loads",
            "fad cooking_oil everyone -2",
        ] {
            run(&mut console, &mut session, line);
            assert_eq!(last_kind(&console), LineKind::Error, "`{line}`");
        }
        assert!(session.state.trends.is_empty());
    }

    #[test]
    fn tastes_lists_the_amish_taboo() {
        let mut console = Console::default();
        let mut session = shipped_session();
        run(&mut console, &mut session, "tastes");
        let listed = last_line(&console);
        assert!(
            listed.contains("religion:old_order_amish will never consume electricity"),
            "{listed}"
        );
    }

    #[test]
    fn trade_orders_go_in_and_out_through_the_console() {
        let mut console = Console::default();
        let mut session = shipped_session();
        run(&mut console, &mut session, "trade list");
        assert!(
            last_line(&console).contains("Take a country first"),
            "{}",
            last_line(&console)
        );
        let tag = moc_core::CountryTag::new("USA").unwrap();
        session
            .state
            .countries
            .entry(tag)
            .or_insert_with(|| moc_core::Country::new(tag, "United States".to_owned()));
        session
            .state
            .countries
            .entry(moc_core::CountryTag::new("CAN").unwrap())
            .or_insert_with(|| {
                moc_core::Country::new(
                    moc_core::CountryTag::new("CAN").unwrap(),
                    "Canada".to_owned(),
                )
            });
        session.state.player = Some(tag);
        run(&mut console, &mut session, "trade list");
        assert!(
            last_line(&console).contains("no trades"),
            "{}",
            last_line(&console)
        );
        run(&mut console, &mut session, "trade import wheat 20");
        assert!(
            last_line(&console).contains("is in"),
            "{}",
            last_line(&console)
        );
        run(&mut console, &mut session, "trade export wheat 5 world");
        assert!(
            last_line(&console).contains("is in"),
            "{}",
            last_line(&console)
        );
        run(&mut console, &mut session, "trade list");
        let listed = last_line(&console);
        assert!(
            listed.contains("Import") || console_has(&console, "Import"),
            "{listed}"
        );
        run(&mut console, &mut session, "trade set 1 40");
        assert!(
            last_line(&console).contains("40"),
            "{}",
            last_line(&console)
        );
        run(&mut console, &mut session, "trade cancel 1");
        assert!(
            last_line(&console).contains("cancelled"),
            "{}",
            last_line(&console)
        );
        assert_eq!(session.state.trades.of(tag).count(), 1);
        run(&mut console, &mut session, "trade export wheat 5 USA");
        assert!(session.state.trades.of(tag).count() == 1);
        run(&mut console, &mut session, "trade import notagood 5");
        assert!(
            last_line(&console).contains("not a good"),
            "{}",
            last_line(&console)
        );
    }

    fn console_has(console: &Console, needle: &str) -> bool {
        console.log.iter().any(|line| line.text.contains(needle))
    }
    #[test]
    fn transit_talks_go_through_the_console() {
        let mut console = Console::default();
        let mut session = shipped_session();
        let (swiss, italy) = (
            moc_core::CountryTag::new("CHE").unwrap(),
            moc_core::CountryTag::new("ITA").unwrap(),
        );
        for tag in [swiss, italy] {
            session
                .state
                .countries
                .entry(tag)
                .or_insert_with(|| moc_core::Country::new(tag, tag.to_string()));
        }
        run(&mut console, &mut session, "diplomacy list");
        assert!(
            last_line(&console).contains("Take a country first"),
            "{}",
            last_line(&console)
        );
        session.state.player = Some(swiss);
        run(&mut console, &mut session, "diplomacy request ita 20 500");
        assert!(
            last_line(&console).contains("is with ITA"),
            "{}",
            last_line(&console)
        );
        run(&mut console, &mut session, "diplomacy list");
        assert!(
            last_line(&console).contains("waiting for their answer"),
            "{}",
            last_line(&console)
        );
        // It is Italy's turn, not ours.
        run(&mut console, &mut session, "diplomacy accept 1");
        assert!(
            last_kind(&console) == LineKind::Error,
            "{}",
            last_line(&console)
        );
        // Italy counters; now it is ours.
        session
            .state
            .answer_transit(
                1,
                italy,
                moc_core::TransitReply::Counter {
                    share: 0.1,
                    payment: 900,
                    restricted: false,
                },
            )
            .unwrap();
        assert_eq!(session.offers_waiting(), 1);
        run(&mut console, &mut session, "diplomacy list");
        assert!(
            last_line(&console).contains("waiting for YOUR answer"),
            "{}",
            last_line(&console)
        );
        run(&mut console, &mut session, "diplomacy counter 1 15 700");
        assert!(
            last_line(&console).contains("with them"),
            "{}",
            last_line(&console)
        );
        assert_eq!(session.offers_waiting(), 0);
        session
            .state
            .answer_transit(1, italy, moc_core::TransitReply::Accept)
            .unwrap();
        run(&mut console, &mut session, "diplomacy list");
        assert!(
            last_line(&console).contains("in force"),
            "{}",
            last_line(&console)
        );
        run(&mut console, &mut session, "diplomacy end 1");
        assert!(
            last_line(&console).contains("ended"),
            "{}",
            last_line(&console)
        );
        run(&mut console, &mut session, "diplomacy notices");
        assert!(!last_line(&console).is_empty());
    }

    #[test]
    fn embargoes_opinions_and_releases_go_through_the_console() {
        let mut console = Console::default();
        let mut session = shipped_session();
        let (swiss, italy) = (
            moc_core::CountryTag::new("CHE").unwrap(),
            moc_core::CountryTag::new("ITA").unwrap(),
        );
        for tag in [swiss, italy] {
            session
                .state
                .countries
                .entry(tag)
                .or_insert_with(|| moc_core::Country::new(tag, tag.to_string()));
        }
        session.state.player = Some(swiss);
        session.state.countries.get_mut(&swiss).unwrap().treasury = moc_core::Money(1_000_000);
        run(&mut console, &mut session, "diplomacy opinion ita");
        assert!(
            last_line(&console).contains("thinks of you"),
            "{}",
            last_line(&console)
        );
        run(&mut console, &mut session, "diplomacy worsen ita");
        assert!(
            last_kind(&console) != LineKind::Error,
            "{}",
            last_line(&console)
        );
        run(&mut console, &mut session, "diplomacy stop ita");
        run(&mut console, &mut session, "diplomacy embargo ita sideways");
        assert!(last_kind(&console) == LineKind::Error);
        run(&mut console, &mut session, "diplomacy embargo ita both");
        assert!(session.state.diplomacy.blocked(swiss, italy));
        assert!(session.state.diplomacy.blocked(italy, swiss));
        // Our own embargo: we can just let it go.
        run(&mut console, &mut session, "diplomacy lift ita");
        assert!(!session.state.diplomacy.blocked(swiss, italy));
        // Theirs: lifting ours does not lift theirs; we negotiate.
        session
            .state
            .impose_embargo(italy, swiss, true, true)
            .unwrap();
        run(&mut console, &mut session, "diplomacy lift ita");
        assert!(
            last_kind(&console) == LineKind::Error,
            "{}",
            last_line(&console)
        );
        run(&mut console, &mut session, "diplomacy release ita 5000 730");
        assert!(
            last_kind(&console) != LineKind::Error,
            "{}",
            last_line(&console)
        );
        session
            .state
            .answer_release(1, italy, moc_core::ReleaseReply::Accept)
            .unwrap();
        assert!(!session.state.diplomacy.blocked(italy, swiss));
        assert!(
            session
                .state
                .impose_embargo(swiss, italy, true, false)
                .is_err()
        );
    }
    #[test]
    fn tariffs_go_through_the_console() {
        let mut console = Console::default();
        let mut session = shipped_session();
        let (swiss, italy) = (
            moc_core::CountryTag::new("CHE").unwrap(),
            moc_core::CountryTag::new("ITA").unwrap(),
        );
        for tag in [swiss, italy] {
            session
                .state
                .countries
                .entry(tag)
                .or_insert_with(|| moc_core::Country::new(tag, tag.to_string()));
        }
        session.state.player = Some(swiss);
        run(&mut console, &mut session, "trade tariffs");
        assert!(
            last_line(&console).contains("no tariffs"),
            "{}",
            last_line(&console)
        );
        run(&mut console, &mut session, "trade tariff wheat all 25");
        assert!(
            last_kind(&console) != LineKind::Error,
            "{}",
            last_line(&console)
        );
        run(&mut console, &mut session, "trade tariff all ita 10%");
        assert!(
            last_kind(&console) != LineKind::Error,
            "{}",
            last_line(&console)
        );
        run(&mut console, &mut session, "trade tariffs");
        assert!(
            last_line(&console).contains("25%"),
            "{}",
            last_line(&console)
        );
        assert!(
            last_line(&console).contains("from ITA"),
            "{}",
            last_line(&console)
        );
        // It falls on Italy, which sees it.
        run(&mut console, &mut session, "trade tariffs ita");
        assert!(
            last_line(&console).contains("CHE charges 10%"),
            "{}",
            last_line(&console)
        );
        run(&mut console, &mut session, "trade tariff steel all 400");
        assert!(
            last_kind(&console) == LineKind::Error,
            "{}",
            last_line(&console)
        );
        run(&mut console, &mut session, "trade tariff nonsense all 10");
        assert!(last_kind(&console) == LineKind::Error);
        run(&mut console, &mut session, "trade untariff 1");
        assert!(
            last_kind(&console) != LineKind::Error,
            "{}",
            last_line(&console)
        );
        assert_eq!(session.state.tariffs.of(swiss).count(), 1);
    }
}
