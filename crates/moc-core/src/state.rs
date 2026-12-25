//! The complete simulation state — everything a save file must preserve.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::clock::{Clock, Speed};
use crate::country::{Country, CountryTag};
use crate::date::Date;
use crate::scenario::ScenarioId;
use crate::tech::{Research, StartingLevels, TechTree};

/// Upper bound on days simulated in a single frame, so a stall cannot turn
/// into a burst of ticks that stalls the game further.
const MAX_DAYS_PER_FRAME: u32 = 32;

/// Which day of the week each step of its reckoning is taken on, as what is left of `days_elapsed` over seven. The
/// markets settle on day zero; the count they are settled on is taken on the days before, and what follows from
/// them happens on the days after.
const BUILDING_DAY: u64 = 4;
const COUNTING_DAY: u64 = 5;
const SHIPPING_DAY: u64 = 6;
const MARKET_DAY: u64 = 0;
const FOLLOWING_DAY: u64 = 1;
const HOME_MOVES_DAY: u64 = 2;
const ABROAD_MOVES_DAY: u64 = 3;

/// What a province gave up when a sub-province was split off it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Split {
    /// People who went to the new province.
    pub people: u32,
    /// Buildings that went with them.
    pub buildings: u32,
}

/// What a week's reckoning has in hand between one of its days and the next.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
struct Reckoning {
    /// The count the coming markets will be settled on.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    counted: Option<Box<Counted>>,
    /// The births, deaths and moves since the markets last settled: there from then until they are written down.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    people: Option<crate::demography::Week>,
}

impl Reckoning {
    fn is_idle(&self) -> bool {
        self.counted.is_none() && self.people.is_none()
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Counted {
    populations: BTreeMap<CountryTag, crate::market::Population>,
    operations: Vec<(CountryTag, Vec<crate::market::Operation>)>,
    /// The vehicles the freight depots bought.
    vehicles: BTreeMap<CountryTag, BTreeMap<crate::economy::GoodId, f32>>,
    /// The middle income of the whole world.
    world_median: Option<f32>,
    /// Whether the earnings and the shipping have been worked out over it.
    shipped: bool,
}

/// The authoritative game state.
///
/// Countries live in a [`BTreeMap`] rather than a `HashMap` because iteration
/// order feeds the simulation: with a hash map, two runs of the same save could
/// process countries in different orders and diverge. Ordered iteration keeps
/// ticks deterministic, which is what makes saves reproducible and will make
/// multiplayer desync debuggable later.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GameState {
    pub scenario: ScenarioId,
    pub date: Date,
    pub clock: Clock,
    /// The country the player controls. `None` is an observer game.
    pub player: Option<CountryTag>,
    /// Set at the new game screen. `false` — the default, and what every
    /// existing save has — means the scenario's own end date applies as
    /// normal; `true` means the campaign runs indefinitely.
    #[serde(default)]
    pub end_date_disabled: bool,
    /// Set at the new game screen. `true` — the default, and what every
    /// existing save has — means Somaliland, Kosovo and Palestine start as
    /// their own countries; `false` folds each into the country that claims
    /// it (Somalia, Serbia and Israel respectively) instead.
    ///
    /// This only decides how the map is seeded, so it lives here rather than
    /// only in the map loader: a save must remember which way its own
    /// campaign started, independent of whatever the new game screen is set
    /// to when the save is later loaded.
    #[serde(default = "default_disputed_countries_enabled")]
    pub disputed_countries_enabled: bool,
    /// Whether peoples and faiths have tastes in this game. On unless the game was set up without them.
    #[serde(default = "default_on")]
    pub tastes_enabled: bool,
    /// Whether the countries of this game tax wages and profit. On unless the game was set up without.
    #[serde(default = "default_on")]
    pub taxes_enabled: bool,
    /// Whether this game has expanded goods: what a good is made from is a good of its own (beef and pork
    /// rather than meat). Off, the default, is good types. It decides which catalogue the game is played
    /// with, so a save must remember it.
    #[serde(default)]
    pub expanded_goods: bool,
    /// Whether the countries nobody plays run their own economies. On unless the game was set up without.
    #[serde(default = "default_on")]
    pub ai_enabled: bool,
    /// The standing orders to bring goods in and send them out, and the price of the world market they settle at.
    #[serde(default)]
    pub trades: crate::trade::TradeLedger,
    #[serde(default)]
    pub world_market: crate::trade::WorldMarket,
    /// What each country charges on what comes in.
    #[serde(default)]
    pub tariffs: crate::tariff::TariffBook,
    /// The buildings each government pays toward the output of.
    #[serde(default)]
    pub subsidies: crate::subsidy::SubsidyBook,
    /// Whose goods went into whose market in the week just settled.
    #[serde(default)]
    pub pair_flows: Vec<crate::trade::PairFlow>,
    /// What each canal's owner charges to pass it (`docs/shipping.md`).
    #[serde(default)]
    pub canal_tolls: crate::shipping::TollBook,
    /// The canals whose price for everybody follows the cost of sailing: each asks the share of a voyage it did at
    /// this campaign's start, until its holder sets a price.
    #[serde(default)]
    pub canal_history: Vec<crate::shipping::HistoricToll>,
    /// Last week's cargoes that a canal would shorten the way of, for its owner to set rates by.
    #[serde(default)]
    pub canal_passages: Vec<crate::shipping::Passage>,
    /// The canals countries have dug for themselves, or are digging (`docs/canals.md`).
    #[serde(default)]
    pub dug_canals: Vec<crate::dug::DugCanal>,
    /// A dug canal opened since the sea was last given its names.
    #[serde(skip)]
    pub canals_changed: bool,
    /// Who held each canal when last week's trade was settled.
    #[serde(skip)]
    pub canal_holders: Vec<Option<CountryTag>>,
    /// The measured ways over the sea. `None` in a world without them: every voyage is then alike.
    #[serde(skip)]
    pub sea: Option<std::sync::Arc<crate::shipping::SeaRoutes>>,
    /// The agreements between countries, and the offers on the table.
    #[serde(default)]
    pub diplomacy: crate::diplomacy::Diplomacy,
    /// What each country with separated lands needs carried between them, and how much of it gets carried, as
    /// last worked out. Worked out afresh each week, so it is not saved.
    #[serde(skip)]
    pub lands: BTreeMap<CountryTag, Vec<crate::lands::LandReport>>,
    /// The provinces made of several islands, by province. The map's, so not saved: it is put back when a game is
    /// loaded.
    #[serde(skip)]
    pub islands: BTreeMap<u32, crate::lands::Archipelago>,
    /// What each country's provinces of several islands need carried within themselves, as last worked out.
    #[serde(skip)]
    pub archipelagos: BTreeMap<CountryTag, Vec<crate::lands::IslandReport>>,
    pub countries: BTreeMap<CountryTag, Country>,
    /// Every country's extraction buildings.
    ///
    /// `#[serde(default)]` so that saves written before the economy existed
    /// load with an empty ledger rather than refusing to open.
    #[serde(default)]
    pub industry: crate::industry::IndustryLedger,
    /// The companies, and which buildings are whose (`docs/companies.md`).
    #[serde(default)]
    pub companies: crate::company::CompanyBook,
    /// The week's reckoning, part way through: what one day of it has handed on to the next.
    #[serde(default, skip_serializing_if = "Reckoning::is_idle")]
    reckoning: Reckoning,
    /// Days simulated since the scenario start. Redundant with `date`, but
    /// stored so the save browser can show play length without doing calendar
    /// arithmetic against a scenario table that may have shifted.
    pub days_elapsed: u64,
    /// Provinces the player has renamed, keyed by province index.
    ///
    /// Renaming is a campaign-level act, not an edit to the map: the artwork
    /// and its definition files are untouched, and a different campaign on the
    /// same map sees the original names. Keeping the overrides here rather than
    /// in the view layer is what makes them survive a save.
    ///
    /// Keyed by a raw index rather than a province type because this crate
    /// deliberately knows nothing about the map layer; the index is an opaque
    /// handle it stores and hands back.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub province_names: BTreeMap<u32, String>,
    /// Which country holds each province, indexed by province.
    ///
    /// This is the one record of who owns what, and it lives in the game: a new
    /// campaign is seeded from the map's borders once, when it starts, and from
    /// then on this table is the truth and the map is not consulted again. An
    /// annex, a conquest or a treaty is just a change to it. There is no layer
    /// over the map, no sparse override and no redirect for a country that has
    /// been eliminated: its provinces are simply held by someone else.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub province_owners: Vec<Option<CountryTag>>,
    /// The provinces that substations have joined together: pairs of neighbouring
    /// provinces, smaller index first. Together they make the power grids, since
    /// electricity can only cross a border that has a link on it, and then only as
    /// far as the substations at both ends can carry it.
    ///
    /// Only links between provinces of the same country do anything. Keeping the
    /// rest costs nothing and means a conquered province comes with its wires.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub power_links: BTreeSet<(u32, u32)>,
    /// The pipelines laid, in the order they were laid (`crate::pipeline`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pipelines: Vec<crate::pipeline::Pipeline>,
    /// Population of every province, indexed by province.
    ///
    /// A dense vector rather than a map because every province has a figure and
    /// every figure will change once population is simulated — this is the
    /// array the demographic tick will walk each month.
    ///
    /// It lives in the state rather than beside the map because it is the one
    /// thing here that a campaign changes: the map's `population.csv` says what
    /// the world looked like on the scenario's opening day, and from the first
    /// tick onwards this is the truth. Every total above a province — state,
    /// region, continent, country — is summed from it rather than stored, so
    /// none of them can drift out of agreement with it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub province_population: Vec<u32>,
    /// What has been happening to each province's people, in people a year, by province index: births,
    /// deaths, emigration and moves between provinces. See [`crate::demography`]. Empty until the
    /// first week has run, and in saves from before it was kept.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub population_flow: Vec<crate::demography::Flow>,
    /// How many weeks of births, deaths and moves have been folded into `population_flow`.
    #[serde(default)]
    pub flow_weeks: u32,
    /// How many of a province's people belong to an uncontacted culture, for the
    /// provinces that have any.
    ///
    /// Seeded from the culture placement when a campaign starts. These people are
    /// permanently self-sufficient and outside the economy: they hold no jobs,
    /// buy and sell nothing, do not move and are not schooled. They are counted
    /// in the province's population but the economy never sees them, and their
    /// number does not change: an isolated people sits at what its land supports.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub province_uncontacted: BTreeMap<u32, u32>,
    /// How many of a province's people belong to a semi-contacted culture, for the
    /// provinces that have any.
    ///
    /// Seeded alongside the uncontacted. These people are permanently
    /// self-sufficient too, but they trade: the economy sees them as homesteaders,
    /// who sell what they grow and buy a little back. They hold no job and do not
    /// move, and their number does not change.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub province_semicontacted: BTreeMap<u32, u32>,
    /// The goods a homestead can sell in each province, because they grow or live
    /// there: what its farming, herds, game and water allow, out of the short list a
    /// homestead may sell at all.
    ///
    /// Worked out from the map, which does not change, so it is not saved: a game
    /// that is loaded works it out again from the map, as a new one does. Empty
    /// until it has been, and while it is empty a homestead may sell any good it is
    /// allowed to sell anywhere.
    #[serde(skip)]
    pub province_local_goods: BTreeMap<u32, Vec<crate::economy::GoodId>>,
    /// Which peoples and languages live where, and which provinces touch: what migration between
    /// countries goes by. Read from the map, so not saved; a loaded game builds it again. While it is
    /// absent nobody moves between countries, and the jobless leave at a flat rate instead.
    #[serde(skip)]
    pub migration_map: Option<crate::immigration::MigrationMap>,
    /// Which provinces touch and how far apart they are, which delivery charges are measured on. Read from the map,
    /// so not saved. While it is absent nothing costs more for being far from where it is made.
    #[serde(skip)]
    pub freight_map: Option<std::sync::Arc<crate::delivery::FreightMap>>,
    /// The countries whose first fleet of freight depots has arrived.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub freight_fleets: BTreeSet<CountryTag>,
    /// Who lives in the provinces whose peoples have changed since the map was drawn, by culture key and
    /// share of the province's people: where migrants have settled. A province not listed is as the map
    /// has it.
    #[serde(default)]
    pub province_peoples: BTreeMap<u32, Vec<(String, f32)>>,
    /// Counts the times `province_peoples` has changed, so that what is drawn from it knows to redraw.
    /// Not saved.
    #[serde(skip)]
    pub peoples_revision: u32,
    /// What peoples and faiths will not buy and cannot get enough of: the taboos and fixations that are
    /// theirs for good (see [`crate::taste`]). Read from the culture files, so not saved; a loaded game
    /// reads them again.
    #[serde(skip)]
    pub tastes: crate::taste::Tastes,
    /// The fads and disfavours under way or still to come: what is in fashion and what is out of it.
    /// Those the files schedule are put here when a campaign begins; any that comes and goes is dropped.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub trends: Vec<crate::taste::Trend>,
    /// How much is left of every forest and herd that has been used, province by
    /// province. See [`crate::stock`].
    #[serde(default)]
    pub stocks: crate::stock::StockLedger,
    /// Everything under construction, keyed on the holding paying for it.
    #[serde(default)]
    pub construction: crate::construction::ConstructionLedger,
    /// Where each holding is run from, for the holdings whose capital the
    /// player has moved. Anything absent uses the map's own default.
    #[serde(default, with = "crate::serde_pairs")]
    pub state_capitals: std::collections::BTreeMap<crate::industry::Holding, u32>,
    /// Which holdings have a capital at all, seeded when the world loads.
    ///
    /// Held as a set rather than recomputed because whether a holding has a
    /// seat of government decides whether it can build anything, and the answer
    /// must not depend on the map being present.
    #[serde(default)]
    pub capital_holdings: std::collections::BTreeSet<crate::industry::Holding>,
}

impl GameState {
    /// Creates a state at a scenario's opening day, with no countries yet.
    ///
    /// Countries are populated separately from the map data, which keeps this
    /// crate free of any dependency on geometry or file formats.
    pub fn new(scenario: ScenarioId) -> Self {
        Self {
            scenario,
            date: scenario.start_date(),
            clock: Clock::new(),
            player: None,
            end_date_disabled: false,
            disputed_countries_enabled: true,
            tastes_enabled: true,
            taxes_enabled: true,
            expanded_goods: false,
            ai_enabled: true,
            trades: crate::trade::TradeLedger::default(),
            world_market: crate::trade::WorldMarket::default(),
            tariffs: crate::tariff::TariffBook::default(),
            subsidies: crate::subsidy::SubsidyBook::default(),
            pair_flows: Vec::new(),
            dug_canals: Vec::new(),
            reckoning: Reckoning::default(),
            canals_changed: false,
            diplomacy: crate::diplomacy::Diplomacy::default(),
            lands: BTreeMap::new(),
            islands: BTreeMap::new(),
            archipelagos: BTreeMap::new(),
            countries: BTreeMap::new(),
            industry: crate::industry::IndustryLedger::default(),
            companies: Default::default(),
            days_elapsed: 0,
            province_names: BTreeMap::new(),
            province_owners: Vec::new(),
            power_links: BTreeSet::new(),
            pipelines: Vec::new(),
            province_uncontacted: BTreeMap::new(),
            province_semicontacted: BTreeMap::new(),
            province_local_goods: BTreeMap::new(),
            migration_map: None,
            canal_tolls: Default::default(),
            canal_history: Vec::new(),
            canal_passages: Vec::new(),
            canal_holders: Vec::new(),
            sea: None,
            freight_map: None,
            freight_fleets: BTreeSet::new(),
            tastes: crate::taste::Tastes::default(),
            trends: Vec::new(),
            province_peoples: BTreeMap::new(),
            peoples_revision: 0,
            province_population: Vec::new(),
            population_flow: Vec::new(),
            flow_weeks: 0,
            stocks: crate::stock::StockLedger::default(),
            construction: crate::construction::ConstructionLedger::default(),
            state_capitals: std::collections::BTreeMap::new(),
            capital_holdings: std::collections::BTreeSet::new(),
        }
    }

    pub fn insert_country(&mut self, country: Country) {
        self.countries.insert(country.tag, country);
    }

    pub fn country(&self, tag: CountryTag) -> Option<&Country> {
        self.countries.get(&tag)
    }

    /// The player's country, if a playable one is set.
    pub fn player_country(&self) -> Option<&Country> {
        self.player.and_then(|tag| self.countries.get(&tag))
    }

    /// The last day this scenario runs to.
    ///
    /// Returned regardless of [`GameState::end_date_disabled`] — it is still
    /// the scenario's own definition of where the story ends, and the save
    /// browser and campaign summary want that even for a campaign playing past
    /// it. [`GameState::is_finished`] is what actually enforces it.
    pub fn end_date(&self) -> Date {
        self.scenario.definition().end_date()
    }

    /// Whether the campaign has run past its end date.
    ///
    /// Always `false` when [`GameState::end_date_disabled`] is set, which is
    /// the entire effect of that flag: nothing else in this file treats the
    /// end date as special, so leaving it unenforced here is enough to let a
    /// campaign run forever.
    pub fn is_finished(&self) -> bool {
        !self.end_date_disabled && self.date >= self.end_date()
    }

    /// The player's name for a province, if they have renamed it.
    pub fn province_name(&self, province: u32) -> Option<&str> {
        self.province_names.get(&province).map(String::as_str)
    }

    /// Renames a province for this campaign.
    ///
    /// An empty or whitespace-only name clears the override, restoring the
    /// map's own name rather than leaving the province nameless.
    pub fn rename_province(&mut self, province: u32, name: &str) {
        let trimmed = name.trim();
        if trimmed.is_empty() {
            self.province_names.remove(&province);
        } else {
            self.province_names.insert(province, trimmed.to_owned());
        }
    }

    /// The country that holds a province, or `None` for one nobody holds (the
    /// sea, an uninhabited rock) and before a game has been seeded.
    pub fn province_owner(&self, province: u32) -> Option<CountryTag> {
        self.province_owners
            .get(province as usize)
            .copied()
            .flatten()
    }

    /// Hands a province to a country.
    pub fn set_province_owner(&mut self, province: u32, tag: CountryTag) {
        let index = province as usize;
        if index >= self.province_owners.len() {
            self.province_owners.resize(index + 1, None);
        }
        self.province_owners[index] = Some(tag);
    }

    /// Joins two provinces in a power grid. Returns whether the link is new.
    pub fn link_power(&mut self, a: u32, b: u32) -> bool {
        a != b && self.power_links.insert((a.min(b), a.max(b)))
    }

    /// Takes a link out. Returns whether there was one.
    pub fn unlink_power(&mut self, a: u32, b: u32) -> bool {
        self.power_links.remove(&(a.min(b), a.max(b)))
    }

    /// The provinces linked to this one.
    pub fn power_neighbours(&self, province: u32) -> Vec<u32> {
        self.power_links
            .iter()
            .filter_map(|&(a, b)| match province {
                p if p == a => Some(b),
                p if p == b => Some(a),
                _ => None,
            })
            .collect()
    }

    /// Fills the jobs on the canals a campaign opens with: they have been worked for years.
    pub fn open_canals(&mut self, catalogue: &crate::economy::Catalogue, tech: &TechTree) {
        let canals: Vec<_> = self
            .industry
            .specialised()
            .filter(|(_, building, ..)| *building == crate::economy::Building::Canal)
            .collect();
        for (plot, building, subtype, count) in canals {
            let Some(country) = self.countries.get_mut(&plot.owner) else {
                continue;
            };
            let researched = &country.technologies;
            let knows = |key: &str| tech.by_key(key).is_some_and(|id| researched.contains(id));
            country
                .market
                .staff_fully(plot.province, building, subtype, count, catalogue, &knows);
        }
    }

    /// Which of the pipelines carry, in the order of `pipelines`.
    pub fn working_pipelines(&self) -> Vec<bool> {
        crate::pipeline::working(&self.pipelines, &self.industry, |province| {
            self.province_owner(province)
        })
    }

    /// What goes down the pipelines of one country, of those `working` marks as carrying: the good and the two
    /// provinces it goes between.
    fn pipes_of(
        &self,
        owner: CountryTag,
        working: &[bool],
        catalogue: &crate::economy::Catalogue,
    ) -> Vec<(crate::economy::GoodId, u32, u32)> {
        self.pipelines
            .iter()
            .zip(working)
            .filter(|(line, works)| **works && self.province_owner(line.from()) == Some(owner))
            .flat_map(|(line, _)| {
                catalogue
                    .pipeline_carries(line.kind)
                    .iter()
                    .map(move |&good| (good, line.from(), line.to()))
            })
            .collect()
    }

    /// The links that lie wholly inside one country's borders.
    fn power_links_of(&self, owner: CountryTag) -> Vec<(u32, u32)> {
        self.power_links
            .iter()
            .copied()
            .filter(|&(a, b)| {
                self.province_owner(a) == Some(owner) && self.province_owner(b) == Some(owner)
            })
            .collect()
    }

    /// How many of a province's people are uncontacted.
    pub fn uncontacted_in(&self, province: u32) -> u32 {
        self.province_uncontacted
            .get(&province)
            .copied()
            .unwrap_or(0)
    }

    /// How many of a province's people are semi-contacted.
    pub fn semicontacted_in(&self, province: u32) -> u32 {
        self.province_semicontacted
            .get(&province)
            .copied()
            .unwrap_or(0)
    }

    /// The people of a province who are in neither tribal group, and so are the
    /// ones who hold jobs, go to school, move and have the reliant and
    /// self-sufficient among them.
    pub fn contacted_in(&self, province: u32) -> u32 {
        self.province_population(province)
            .saturating_sub(self.uncontacted_in(province))
            .saturating_sub(self.semicontacted_in(province))
    }

    /// Sets how many of a province's people are semi-contacted. Zero removes the
    /// entry. Together with the uncontacted they cannot be more than the province
    /// holds.
    pub fn set_semicontacted(&mut self, province: u32, people: u32) {
        let room = self
            .province_population(province)
            .saturating_sub(self.uncontacted_in(province));
        let people = people.min(room);
        if people == 0 {
            self.province_semicontacted.remove(&province);
        } else {
            self.province_semicontacted.insert(province, people);
        }
    }

    /// Sets how many of a province's people are uncontacted. Zero removes the
    /// entry. Together with the semi-contacted they cannot be more than the
    /// province holds.
    pub fn set_uncontacted(&mut self, province: u32, people: u32) {
        let people = people.min(
            self.province_population(province)
                .saturating_sub(self.semicontacted_in(province)),
        );
        if people == 0 {
            self.province_uncontacted.remove(&province);
        } else {
            self.province_uncontacted.insert(province, people);
        }
    }

    /// Splits a sub-province off a province into a province of its own, giving it its part of everything the
    /// province has: its people, its schooling and ages, its buildings, what has been used of its forests
    /// and game, and its peoples. One sub-province of `subs` takes a `subs`th of it (see
    /// [`crate::subdivision`]).
    ///
    /// `child` names the new province and the state and country it belongs to. The new province is the
    /// country's from the start: handing it to a country of its own is a matter of the owner given here.
    /// Land and deposits are not the state's but the map's: `pools` is what the map says the old province
    /// had, shared between them (see [`crate::subdivision::split_pools`]) and recorded for the stocks. Returns
    /// what moved.
    pub fn split_province(
        &mut self,
        parent: u32,
        child: crate::industry::Plot,
        subs: usize,
        pools: Option<(crate::industry::Pools, crate::industry::Pools)>,
    ) -> Split {
        let fraction = crate::subdivision::fraction(subs);
        let (taken, _) = crate::subdivision::take(self.province_population(parent), subs);
        let (unc, _) = crate::subdivision::take(self.uncontacted_in(parent), subs);
        let (semi, _) = crate::subdivision::take(self.semicontacted_in(parent), subs);
        let after = self.province_population(parent) - taken;
        self.set_province_population(child.province, taken);
        self.set_province_population(parent, after);
        // Each tribal people is shared by the same rule, and never more than the province holds.
        let (unc_left, semi_left) = (
            self.uncontacted_in(parent).saturating_sub(unc),
            self.semicontacted_in(parent).saturating_sub(semi),
        );
        self.set_uncontacted(child.province, unc);
        self.set_semicontacted(child.province, semi);
        self.set_uncontacted(parent, unc_left);
        self.set_semicontacted(parent, semi_left);
        // The schooling and ages of the people go to the new province, in the market of whoever holds
        // the old one and, if the new province is another country's, on to that country's.
        let old = self.province_owner(parent);
        if let Some(country) = old.and_then(|old| self.countries.get_mut(&old)) {
            country
                .market
                .split_province(parent, child.province, fraction);
        }
        if old.is_some_and(|old| old != child.owner)
            && let Some(cohort) = old
                .and_then(|old| self.countries.get_mut(&old))
                .and_then(|country| country.market.take_cohort(child.province))
            && let Some(country) = self.countries.get_mut(&child.owner)
        {
            country.market.accept_cohort(cohort);
        }
        let buildings = self.industry.split_off(parent, child, subs);
        self.companies.split_off(parent, child, &self.industry);
        self.stocks.copy_levels(parent, child.province);
        if let Some((taken, left)) = pools {
            self.stocks
                .set_room(child.province, taken.forest, taken.wilderness);
            self.stocks.set_room(parent, left.forest, left.wilderness);
        }
        if let Some(goods) = self.province_local_goods.get(&parent).cloned() {
            self.province_local_goods.insert(child.province, goods);
        }
        if let Some(peoples) = self.province_peoples.get(&parent).cloned() {
            self.province_peoples.insert(child.province, peoples);
        }
        // It starts as the country's: moving it to another is `set_province_owner`'s.
        self.set_province_owner(child.province, child.owner);
        Split {
            people: taken,
            buildings,
        }
    }

    /// Replaces the whole table, for seeding a new game from the map.
    pub fn set_province_owners(&mut self, owners: Vec<Option<CountryTag>>) {
        self.province_owners = owners;
    }

    /// The provinces a country holds.
    pub fn provinces_of(&self, tag: CountryTag) -> impl Iterator<Item = u32> + '_ {
        self.province_owners
            .iter()
            .enumerate()
            .filter(move |(_, owner)| **owner == Some(tag))
            .map(|(province, _)| province as u32)
    }

    /// Every country's people, province by province.
    ///
    /// Before any province has an owner (a unit test, a game that has not been
    /// seeded) a country's people are one undivided head-count.
    pub(crate) fn country_populations(&self) -> BTreeMap<CountryTag, crate::market::Population> {
        if self.province_owners.is_empty() {
            return self
                .countries
                .iter()
                .map(|(tag, country)| {
                    (
                        *tag,
                        crate::market::Population::national(country.population),
                    )
                })
                .collect();
        }
        let mut by_country: BTreeMap<CountryTag, Vec<(u32, u64)>> = BTreeMap::new();
        let mut semi_by_country: BTreeMap<CountryTag, Vec<(u32, u64)>> = BTreeMap::new();
        let mut local_by_country: BTreeMap<
            CountryTag,
            Vec<(u32, Option<Vec<crate::economy::GoodId>>)>,
        > = BTreeMap::new();
        let known = !self.province_local_goods.is_empty();
        for (province, owner) in self.province_owners.iter().enumerate() {
            if let Some(owner) = owner {
                // The economy sees the contacted, who hold jobs; and the
                // semi-contacted, who work homesteads and sell what they grow. An
                // uncontacted people takes no part: it makes nothing, holds no job
                // and buys nothing.
                let province = province as u32;
                by_country
                    .entry(*owner)
                    .or_default()
                    .push((province, u64::from(self.contacted_in(province))));
                local_by_country
                    .entry(*owner)
                    .or_default()
                    .push((province, self.province_local_goods.get(&province).cloned()));
                let semi = self.semicontacted_in(province);
                if semi > 0 {
                    semi_by_country
                        .entry(*owner)
                        .or_default()
                        .push((province, u64::from(semi)));
                }
            }
        }
        by_country
            .into_iter()
            .map(|(tag, provinces)| {
                let mut population = crate::market::Population::new(provinces);
                for (province, people) in semi_by_country.remove(&tag).unwrap_or_default() {
                    population = population.with_semicontacted(province, people);
                }
                // Once the land is known, a province whose land allows nothing
                // sells nothing.
                if known {
                    for (province, goods) in local_by_country.remove(&tag).unwrap_or_default() {
                        population =
                            population.with_local_goods(province, goods.unwrap_or_default());
                    }
                }
                (tag, population)
            })
            .collect()
    }

    /// Seeds every province's population at the start of a campaign.
    pub fn set_province_populations(&mut self, populations: Vec<u32>) {
        self.province_population = populations;
    }

    /// A province's population, or zero for one the map has no figure for.
    pub fn province_population(&self, province: u32) -> u32 {
        self.province_population
            .get(province as usize)
            .copied()
            .unwrap_or(0)
    }

    /// Sets a province's population, growing the table if it has to.
    pub fn set_province_population(&mut self, province: u32, people: u32) {
        let index = province as usize;
        if index >= self.province_population.len() {
            self.province_population.resize(index + 1, 0);
        }
        self.province_population[index] = people;
    }

    /// Everyone alive in the world.
    ///
    /// Summed rather than tracked, for the same reason a state's population is:
    /// a running total maintained alongside the provinces is a total that can
    /// come to disagree with them.
    pub fn world_population(&self) -> u64 {
        self.province_population
            .iter()
            .map(|&count| u64::from(count))
            .sum()
    }

    /// Advances real time and runs one simulation tick per elapsed day.
    ///
    /// Returns the number of days simulated. The clock is paused automatically
    /// when the campaign reaches its end date so it cannot run past it.
    pub fn update(
        &mut self,
        delta_seconds: f64,
        tech: &TechTree,
        catalogue: &crate::economy::Catalogue,
    ) -> u32 {
        if self.is_finished() {
            self.clock.set_speed(Speed::Paused);
            return 0;
        }

        let days = self.clock.advance(delta_seconds, MAX_DAYS_PER_FRAME);
        for _ in 0..days {
            self.tick_day(tech, catalogue);
            if self.is_finished() {
                self.clock.set_speed(Speed::Paused);
                break;
            }
        }
        days
    }

    /// Advances exactly one day. This is the seam every future simulation
    /// system hangs off — economy, population, diplomacy, war.
    ///
    /// The technology tree is passed in rather than stored because it is
    /// rules, not state: it is identical for every campaign, it is loaded from
    /// the assets directory, and putting it in the save would mean a save could
    /// disagree with the game it is loaded into.
    fn tick_day(&mut self, tech: &TechTree, catalogue: &crate::economy::Catalogue) {
        self.date = self.date.add_days(1);
        self.days_elapsed += 1;
        self.tick_research(tech);
        // The economy runs on a slower clock than everything else. A day is too
        // fine to be worth simulating and far too expensive to run over two
        // hundred countries for a century; a week is cheap and still fast
        // enough that a player watching a price sees it move. The week's work
        // is shared out over its days, so that none of them takes much longer
        // than the rest; each step still happens once a week, in this order.
        match self.days_elapsed % crate::market::PULSE_DAYS {
            // Construction first: a building that finishes this week should
            // be counted for this week's market rather than waiting for the next.
            BUILDING_DAY => {
                self.tick_construction();
                self.tick_canals(catalogue);
                if self.canals_changed {
                    self.refresh_sea(crate::dug::DugCanal::key);
                }
            }
            COUNTING_DAY if !catalogue.is_empty() => {
                let counted = self.count_the_week(catalogue, tech);
                self.reckoning.counted = Some(Box::new(counted));
            }
            SHIPPING_DAY if !catalogue.is_empty() => {
                if let Some(mut counted) = self.reckoning.counted.take() {
                    self.ship_the_count(catalogue, &mut counted);
                    self.reckoning.counted = Some(counted);
                }
            }
            MARKET_DAY => self.settle_markets(catalogue, tech),
            FOLLOWING_DAY => self.follow_the_markets(catalogue, tech),
            HOME_MOVES_DAY => self.move_at_home(catalogue),
            ABROAD_MOVES_DAY => self.move_abroad(catalogue),
            _ => {}
        }
    }

    /// Advances every building site by one week.
    ///
    /// The labour a holding has to spend comes from its Public Works and from
    /// its capital, and the queue divides it: one site gets all of it and five
    /// get a fifth each, which is the whole of the compounding rule.
    /// Drops installations that no longer have a building to go into (it was switched, let go or pulled down
    /// meanwhile) and pays back the part of them not yet built.
    ///
    /// Only holdings whose buildings or building work have changed since the last call are looked at: nowhere
    /// else can an installation have lost its building, and the countries the game plays call this thousands of
    /// times a week.
    pub fn prune_installs(&mut self) {
        let built = self.industry.take_touched();
        let laid = self.construction.take_touched();
        let holdings: Vec<_> = match (built, laid) {
            (Some(mut built), Some(laid)) => {
                built.extend(laid);
                built.into_iter().collect()
            }
            _ => self.construction.holdings(),
        };
        for holding in holdings {
            // How many of each installation the standing buildings can still take.
            let mut left: std::collections::BTreeMap<
                (
                    u32,
                    crate::economy::Building,
                    crate::economy::GoodId,
                    String,
                ),
                u32,
            > = Default::default();
            let industry = &self.industry;
            let dropped = self.construction.take_where(holding, |site| {
                let (Some(_), Some(good), Some(add)) = (&site.install, site.good, &site.modes)
                else {
                    return false;
                };
                let plot = crate::industry::Plot {
                    state: holding.state,
                    province: site.province,
                    owner: holding.owner,
                };
                let room = left
                    .entry((site.province, site.building, good, add.clone()))
                    .or_insert_with(|| industry.lacking(plot, site.building, good, add));
                if *room == 0 {
                    true
                } else {
                    *room -= 1;
                    false
                }
            });
            let unbuilt: f32 = dropped.iter().map(|site| site.remaining.max(0.0)).sum();
            if unbuilt > 0.0
                && let Some(country) = self.countries.get_mut(&holding.owner)
            {
                country.treasury += crate::money::Money(
                    (unbuilt / crate::construction::WORK_PER_GSC).round() as i64,
                );
            }
        }
    }

    pub fn tick_construction(&mut self) {
        self.prune_installs();
        let national = self.labour_by_country();
        let industry = &self.industry;
        let capitals = &self.capital_holdings;
        let countries = &self.countries;
        let finished = self.construction.tick_week(
            |holding| crate::construction::labour(industry, holding, capitals.contains(&holding)),
            |holding, labour| companies_may_use(countries, &national, holding, labour),
            // What the country's market had of it last week.
            |holding, good| {
                countries
                    .get(&holding.owner)
                    .map_or(0.0, |country| country.market.supplied(good))
            },
        );
        for done in finished {
            // A finished building stands as the subtype it was laid out to be; one with
            // no subtype (public works, a substation) is simply put up. It stands in the
            // province the site was laid out in, not merely somewhere in the holding
            // that paid for it.
            let plot = crate::industry::Plot {
                state: done.holding.state,
                province: done.province,
                owner: done.holding.owner,
            };
            if let Some(install) = &done.install {
                if let (Some(good), Some(add)) = (done.good, &done.modes) {
                    self.industry.install(
                        plot,
                        done.building,
                        good,
                        &install.from,
                        add,
                        &install.replaces,
                    );
                }
                continue;
            }
            self.industry.place(plot, done.building, 1);
            // A company's own is its own when it stands.
            if let Some(company) = done.company {
                self.companies
                    .give((plot, done.building, done.good), company, 1);
            }
            if let Some(good) = done.good {
                match &done.modes {
                    // It is worked as the others of its subtype here are.
                    None => {
                        self.industry.assign(plot, done.building, good, 1);
                    }
                    Some(modes) => {
                        self.industry.move_between(
                            plot,
                            done.building,
                            &crate::industry::Slot::idle(),
                            &crate::industry::Slot::new(good, modes),
                            1,
                        );
                    }
                }
            }
        }
    }

    /// Starts a fad or a disfavour today: `kind` must be one that comes and goes. It builds for
    /// `rise_weeks`, holds for `hold_weeks` and fades over `fall_weeks`.
    pub fn start_trend(
        &mut self,
        kind: crate::taste::Kind,
        group: crate::taste::Group,
        good: &str,
        strength: f32,
        weeks: (u32, u32, u32),
    ) -> Result<(), String> {
        if kind.is_permanent() {
            return Err(format!("a {} does not come and go", kind.key()));
        }
        if strength <= 0.0 || !strength.is_finite() {
            return Err("a strength is above zero".to_owned());
        }
        self.trends.push(crate::taste::Trend {
            kind,
            group,
            good: good.to_owned(),
            strength,
            start: self.date,
            rise_weeks: weeks.0.max(1),
            hold_weeks: weeks.1,
            fall_weeks: weeks.2.max(1),
        });
        Ok(())
    }

    /// What a country's households ask for today, as its peoples and faiths bend it. Empty when no
    /// taste applies, or the map does not know who lives where.
    pub fn appetites(
        &self,
        tag: CountryTag,
        catalogue: &crate::economy::Catalogue,
    ) -> crate::taste::Appetites {
        if !self.tastes_enabled {
            return crate::taste::Appetites::default();
        }
        let populations = self.country_populations();
        match (populations.get(&tag), self.migration_map.as_ref()) {
            (Some(population), Some(map)) => appetites_of(
                &self.tastes,
                &self.trends,
                self.date,
                population,
                Some(map),
                catalogue,
            ),
            _ => crate::taste::Appetites::default(),
        }
    }

    /// Sets up the companies of every country that does not have its own yet (see [`crate::company`]): at the
    /// start of a campaign, and in a saved one from before there were companies.
    pub fn seed_companies(&mut self, catalogue: &crate::economy::Catalogue) {
        let tags: Vec<CountryTag> = self.countries.keys().copied().collect();
        let year = self.date.year();
        for tag in tags {
            self.companies.seed(tag, &self.industry, catalogue, year);
        }
    }

    /// Resolves one week of production and prices, for every country, all at once: the count, the markets and all
    /// that follows from them. A campaign's clock takes the same steps on separate days (see [`Self::tick_day`]).
    ///
    /// Each country's market is its own: what its buildings make goes in, what
    /// its buildings and its people want comes out, and the price is whatever
    /// settles the difference. Nothing crosses a border yet, so a country that
    /// grows no food starves next to one throwing grain away — which is wrong,
    /// and is what trade is for.
    pub(crate) fn tick_market(&mut self, catalogue: &crate::economy::Catalogue, tech: &TechTree) {
        self.settle_markets(catalogue, tech);
        self.follow_the_markets(catalogue, tech);
        self.move_at_home(catalogue);
        self.move_abroad(catalogue);
    }

    /// The count the week's markets are settled on: who lives where, and what every building will make and use.
    fn count_the_week(
        &mut self,
        catalogue: &crate::economy::Catalogue,
        tech: &TechTree,
    ) -> Counted {
        let tags: Vec<CountryTag> = self.countries.keys().copied().collect();
        let populations = self.country_populations();
        // Freight depots open, close and change over for the hauling there was last week, before anyone is counted as
        // working.
        let wanted = self.freight_wanted(catalogue);
        let vehicles_bought = self.run_freight_depots(catalogue, tech, &populations, &wanted);
        let countries_differ =
            self.scenario.start_date().year() >= crate::economy::PRODUCTIVITY_FROM;
        let mut operations_of = crate::market::operations_by_owner(
            &self.industry,
            None,
            catalogue,
            &self.stocks,
            countries_differ,
        );
        let all_operations: Vec<_> = tags
            .into_iter()
            .map(|tag| (tag, operations_of.remove(&tag).unwrap_or_default()))
            .collect();
        Counted {
            populations,
            operations: all_operations,
            vehicles: vehicles_bought,
            world_median: None,
            shipped: false,
        }
    }

    /// What everyone earns by the count, and what has to be shipped between a country's lands to carry it out.
    fn ship_the_count(&mut self, catalogue: &crate::economy::Catalogue, counted: &mut Counted) {
        // Everyone's earnings first, at the prices they already had, so that each country can be placed against
        // the middle income of the whole world. That middle is a fact about all of them at once, so it cannot be
        // found one country at a time.
        let jobs = counted
            .operations
            .iter()
            .filter_map(|(tag, operations)| {
                Some((*tag, (operations, counted.populations.get(tag)?)))
            })
            .collect();
        let earnings: Vec<_> = each_country(
            &mut self.countries,
            jobs,
            |country, (operations, population)| {
                let own = country.market.earnings(operations, population, catalogue);
                country.market.record_income(&own);
                own
            },
        )
        .into_values()
        .flatten()
        .collect();
        let world = crate::market::median(&earnings);
        let world = (world > 0.0).then_some(world);
        counted.world_median = world;
        self.apply_transit_agreements();
        self.ship_between_lands(&mut counted.operations, &counted.populations, catalogue);
        counted.shipped = true;
    }

    /// Settles the week's markets and the trade between them, and shares out what was made. The count is taken and
    /// shipped here if that has not been done already.
    fn settle_markets(&mut self, catalogue: &crate::economy::Catalogue, tech: &TechTree) {
        if catalogue.is_empty() {
            return;
        }
        let mut counted = match self.reckoning.counted.take() {
            Some(counted) => *counted,
            None => self.count_the_week(catalogue, tech),
        };
        if !counted.shipped {
            self.ship_the_count(catalogue, &mut counted);
        }
        let Counted {
            populations,
            operations: all_operations,
            vehicles: vehicles_bought,
            world_median: world,
            ..
        } = counted;
        // A fashion that has come and gone is forgotten.
        let today = self.date;
        self.trends.retain(|trend| !trend.is_over(today));
        let taxes_enabled = self.taxes_enabled;
        let (tastes, trends, date) = if self.tastes_enabled {
            (self.tastes.clone(), self.trends.clone(), self.date)
        } else {
            (crate::taste::Tastes::default(), Vec::new(), self.date)
        };
        let mut building = self.building_demand();
        for (tag, materials) in self.canal_demand(catalogue) {
            let wanted = building.entry(tag).or_default();
            for (good, amount) in materials {
                *wanted.entry(good).or_default() += amount;
            }
        }
        for (tag, vehicles) in vehicles_bought {
            let wanted = building.entry(tag).or_default();
            for (good, amount) in vehicles {
                *wanted.entry(good).or_default() += amount;
            }
        }
        // And what the standing buildings want for repairs.
        for (tag, operations) in &all_operations {
            let wanted = building.entry(*tag).or_default();
            for (good, amount) in crate::construction::upkeep_demand(operations, catalogue) {
                *wanted.entry(good).or_default() += amount;
            }
        }
        let map = self.migration_map.take();
        let mut moved = self.settle_trade(catalogue, map.as_ref());
        self.sour_on_competition(catalogue);
        let mut supports = self.supports_this_week(catalogue);
        let working_pipelines = self.working_pipelines();
        // Whose the buildings are, for sharing out what they make.
        self.companies.reconcile(&self.industry);
        let owners = self.companies.profit_index(&self.industry);
        // Each country's week is set out in turn, the markets are then worked all at once, and what the companies
        // and the treasury take out of them is settled in turn again.
        let mut ready = BTreeMap::new();
        for (tag, operations) in all_operations {
            let links = self.power_links_of(tag);
            let pipes = self.pipes_of(tag, &working_pipelines, catalogue);
            let Some(country) = self.countries.get_mut(&tag) else {
                continue;
            };
            country.market.set_power_links(links);
            country.market.set_pipes(pipes);
            country.market.set_freight(self.freight_map.clone());
            let population = populations.get(&tag).cloned().unwrap_or_default();
            let appetites =
                appetites_of(&tastes, &trends, date, &population, map.as_ref(), catalogue);
            // A game set up without taxes takes none.
            let policy = if taxes_enabled {
                country.tax_policy
            } else {
                crate::tax::Policy {
                    state_profit: 0.0,
                    company: 0.0,
                    share_trade: 0.0,
                }
            };
            country.market.taxes = if taxes_enabled {
                crate::tax::Taxes {
                    wage: crate::tax::STANDARD_RATE,
                    profit: policy.state_profit,
                }
            } else {
                crate::tax::Taxes::NONE
            };
            country.market.set_appetites(appetites);
            // What trade brought in and took out this week, and the money for it.
            let flows = moved.remove(&tag).unwrap_or_default();
            country.treasury += crate::money::Money(flows.net().round() as i64);
            country
                .market
                .set_supports(supports.remove(&tag).unwrap_or_default());
            country.market.set_duties(flows.duties);
            country
                .market
                .set_tolls(flows.tolls_earned, flows.tolls_paid);
            country.market.set_trade(flows.imports, flows.exports);
            country
                .market
                .set_building_demand(building.remove(&tag).unwrap_or_default());
            country
                .market
                .set_dividends(self.companies.take_household_dividends(tag));
            ready.insert(tag, (operations, population, policy.company));
        }
        let settling = each_country(
            &mut self.countries,
            ready,
            |country, (operations, population, company_tax)| {
                // What a country has learned decides which goods still answer a need.
                let researched = &country.technologies;
                let has = |key: &str| tech.by_key(key).is_some_and(|id| researched.contains(id));
                country
                    .market
                    .resolve(&operations, population, catalogue, &has, world);
                company_tax
            },
        );
        for (tag, company_tax) in settling {
            let Some(country) = self.countries.get_mut(&tag) else {
                continue;
            };
            self.companies
                .settle(tag, &owners, country.market.raised_mut(), company_tax);
            // Whatever the week's taxes raised is the country's to spend.
            country.treasury += country.market.raised().money();
        }
        self.migration_map = map;
        self.reckoning.people = Some(crate::demography::Week::new());
    }

    /// What follows the markets: companies deal with each other and on the exchanges, the land that was worked is
    /// the less for it, and people are born and die. Like the two after it, it does nothing until the markets have
    /// settled.
    fn follow_the_markets(&mut self, catalogue: &crate::economy::Catalogue, tech: &TechTree) {
        let Some(mut week) = self.reckoning.people.take() else {
            return;
        };
        self.run_company_market(catalogue);
        self.run_exchanges(catalogue);
        // The forests and herds that were worked this week are the less for it, and
        // the ones that were not have grown a little.
        let workers: BTreeMap<(u32, crate::economy::Building, crate::economy::GoodId), f64> = self
            .countries
            .values()
            .flat_map(|country| country.market.staffing().iter())
            .map(|staff| {
                (
                    (staff.province, staff.building, staff.product),
                    staff.workers,
                )
            })
            .collect();
        self.stocks.tick(
            &self.industry,
            catalogue,
            (!workers.is_empty()).then_some(&workers),
        );
        self.grow(catalogue, tech, &mut week);
        self.reckoning.people = Some(week);
    }

    /// People move within their countries, to where there is work and schooling.
    fn move_at_home(&mut self, catalogue: &crate::economy::Catalogue) {
        let Some(mut week) = self.reckoning.people.take() else {
            return;
        };
        self.migrate(catalogue, &mut week);
        self.reckoning.people = Some(week);
    }

    /// People move between countries, and the week's comings and goings are written down.
    fn move_abroad(&mut self, catalogue: &crate::economy::Catalogue) {
        let Some(mut week) = self.reckoning.people.take() else {
            return;
        };
        self.migrate_abroad(catalogue, &mut week);
        self.record_week(&week);
        self.refresh_country_populations();
    }

    /// All the construction labour each country has in a week.
    pub fn labour_by_country(&self) -> BTreeMap<CountryTag, f32> {
        let mut labour: BTreeMap<CountryTag, f32> = BTreeMap::new();
        for (holding, works) in self.industry.works_by_holding() {
            *labour.entry(holding.owner).or_default() +=
                works as f32 * crate::construction::LABOUR_PER_WORKS;
        }
        for holding in &self.capital_holdings {
            *labour.entry(holding.owner).or_default() += crate::construction::CAPITAL_LABOUR;
        }
        labour
    }

    /// The materials each country's building sites want this week.
    fn building_demand(&self) -> BTreeMap<CountryTag, BTreeMap<crate::economy::GoodId, f32>> {
        let mut wanted: BTreeMap<CountryTag, BTreeMap<crate::economy::GoodId, f32>> =
            BTreeMap::new();
        let national = self.labour_by_country();
        for (holding, good, amount) in self.construction.demand(
            |holding| {
                crate::construction::labour(
                    &self.industry,
                    holding,
                    self.capital_holdings.contains(&holding),
                )
            },
            |holding, labour| companies_may_use(&self.countries, &national, holding, labour),
        ) {
            *wanted
                .entry(holding.owner)
                .or_default()
                .entry(good)
                .or_default() += amount;
        }
        wanted
    }

    /// Carries out the week's transit agreements: the payment from each requester to its grantor, and the share of the
    /// grantor's trade capacity that is the requester's to use. One that cannot be paid for lapses.
    fn apply_transit_agreements(&mut self) {
        let today = self.days_elapsed;
        let countries = &self.countries;
        self.diplomacy
            .retain_countries(|tag| countries.contains_key(&tag));
        self.diplomacy.tick_week(today);
        // A tariff aimed at one country rankles it, a little, every week.
        let aimed: Vec<(CountryTag, CountryTag, f32)> = self
            .tariffs
            .all()
            .iter()
            .filter_map(|tariff| Some((tariff.on?, tariff.by, tariff.rate)))
            .collect();
        for (target, by, rate) in aimed {
            self.diplomacy
                .shift_opinion(target, by, -crate::tariff::OPINION_DRAG * rate.min(1.0));
        }
        // A ban aimed at one country rankles it as a tariff as high as the price does.
        let barred: Vec<(CountryTag, CountryTag)> = self
            .tariffs
            .bans
            .all()
            .iter()
            .filter_map(|ban| Some((ban.partner?, ban.by)))
            .collect();
        for (target, by) in barred {
            self.diplomacy
                .shift_opinion(target, by, -crate::tariff::OPINION_DRAG);
        }
        let active: Vec<crate::diplomacy::Transit> = self
            .diplomacy
            .transits()
            .iter()
            .filter(|transit| transit.is_active())
            .cloned()
            .collect();
        let mut lent_out: BTreeMap<CountryTag, f32> = BTreeMap::new();
        let mut borrowed: BTreeMap<CountryTag, f32> = BTreeMap::new();
        for transit in active {
            let paying = self
                .countries
                .get(&transit.requester)
                .is_some_and(|country| country.treasury.0 >= transit.payment);
            if !paying {
                self.diplomacy
                    .lapse(transit.id, "the money to pay for it ran out", today);
                continue;
            }
            let Some(total) = self
                .countries
                .get(&transit.grantor)
                .map(|country| country.market.trade_capacity_total())
            else {
                continue;
            };
            if let Some(requester) = self.countries.get_mut(&transit.requester) {
                requester.treasury -= crate::money::Money(transit.payment);
            }
            if let Some(grantor) = self.countries.get_mut(&transit.grantor) {
                grantor.treasury += crate::money::Money(transit.payment);
            }
            *lent_out.entry(transit.grantor).or_default() += transit.share * total;
            *borrowed.entry(transit.requester).or_default() += transit.share * total;
        }
        for (tag, country) in self.countries.iter_mut() {
            country.market.set_leased(
                lent_out.get(tag).copied().unwrap_or(0.0),
                borrowed.get(tag).copied().unwrap_or(0.0),
            );
        }
    }

    /// A country asks another for transit access (`docs/trade-and-ports.md`).
    pub fn request_transit(
        &mut self,
        requester: CountryTag,
        grantor: CountryTag,
        share: f32,
        payment: i64,
        restricted: bool,
    ) -> Result<u32, String> {
        for tag in [requester, grantor] {
            if !self.countries.contains_key(&tag) {
                return Err(format!("there is no country {tag}"));
            }
        }
        let day = self.days_elapsed;
        self.diplomacy
            .request(requester, grantor, share, payment, restricted, day)
    }

    /// A country embargoes another (`docs/trade-and-ports.md`): it sells nothing to it, buys nothing from it, or both.
    pub fn impose_embargo(
        &mut self,
        by: CountryTag,
        against: CountryTag,
        to_them: bool,
        from_them: bool,
    ) -> Result<(), String> {
        for tag in [by, against] {
            if !self.countries.contains_key(&tag) {
                return Err(format!("there is no country {tag}"));
            }
        }
        let day = self.days_elapsed;
        self.diplomacy
            .impose_embargo(by, against, to_them, from_them, day)
    }

    /// A country nobody plays embargoes another for a reason it states (`note` is in words, for the notice).
    pub fn impose_embargo_because(
        &mut self,
        by: CountryTag,
        against: CountryTag,
        to_them: bool,
        from_them: bool,
        reason: crate::diplomacy::Reason,
        note: &str,
    ) -> Result<(), String> {
        for tag in [by, against] {
            if !self.countries.contains_key(&tag) {
                return Err(format!("there is no country {tag}"));
            }
        }
        let day = self.days_elapsed;
        self.diplomacy
            .impose_embargo_because(by, against, to_them, from_them, day, reason, note)
    }

    /// A country charges a tariff on what comes in (`docs/trade-and-ports.md`): `good` or every good, from `on` or from
    /// everywhere, `rate` of the price on top. One aimed at a country costs that country's opinion of it. Returns the
    /// tariff's id.
    pub fn set_tariff(
        &mut self,
        by: CountryTag,
        good: Option<crate::economy::GoodId>,
        on: Option<CountryTag>,
        rate: f32,
    ) -> Result<u32, String> {
        for tag in [Some(by), on].into_iter().flatten() {
            if !self.countries.contains_key(&tag) {
                return Err(format!("there is no country {tag}"));
            }
        }
        let day = self.days_elapsed;
        let (id, was) = self.tariffs.set(by, good, on, rate, day)?;
        if let Some(target) = on
            && rate > was
        {
            // What the one it falls on thinks of it: the more it is raised, the more it stings.
            let hit = (rate.min(1.0) - was.min(1.0)) * crate::tariff::OPINION_HIT;
            self.diplomacy.shift_opinion(target, by, -hit);
            self.diplomacy.tell(
                target,
                day,
                format!(
                    "{by} puts a tariff of {:.0}% on {} from you.",
                    rate * 100.0,
                    if good.is_some() {
                        "goods"
                    } else {
                        "everything"
                    }
                ),
            );
        }
        Ok(id)
    }

    /// A country takes a tariff of its own off.
    pub fn lift_tariff(&mut self, by: CountryTag, id: u32) -> Result<(), String> {
        self.tariffs.remove(id, by).map(|_| ())
    }

    /// A country lifts its own embargo.
    pub fn lift_embargo(&mut self, by: CountryTag, against: CountryTag) -> Result<(), String> {
        let day = self.days_elapsed;
        self.diplomacy.lift_embargo(by, against, day)
    }

    /// A country starts, changes or stops working on what another thinks of it.
    pub fn set_campaign(
        &mut self,
        actor: CountryTag,
        target: CountryTag,
        kind: Option<crate::diplomacy::Campaign>,
    ) -> Result<(), String> {
        if actor == target {
            return Err("a country does not work on its own opinion of itself".to_owned());
        }
        if !self.countries.contains_key(&target) {
            return Err(format!("there is no country {target}"));
        }
        self.diplomacy.campaign(actor, target, kind);
        Ok(())
    }

    /// The embargoed country offers money and a promise to have an embargo lifted.
    pub fn propose_release(
        &mut self,
        payer: CountryTag,
        holder: CountryTag,
        payment: i64,
        guarantee_days: u32,
    ) -> Result<u32, String> {
        let day = self.days_elapsed;
        self.diplomacy
            .propose_release(payer, holder, payment, guarantee_days, day)
    }

    /// A country answers an offer to have an embargo lifted. Accepting needs the payer to be able to pay, and moves
    /// the money.
    pub fn answer_release(
        &mut self,
        id: u32,
        by: CountryTag,
        reply: crate::diplomacy::ReleaseReply,
    ) -> Result<(), String> {
        if reply == crate::diplomacy::ReleaseReply::Accept
            && let Some(release) = self.diplomacy.release(id)
            && self
                .countries
                .get(&release.payer)
                .is_none_or(|country| country.treasury.0 < release.payment)
        {
            return Err("the country that would pay cannot afford it".to_owned());
        }
        let day = self.days_elapsed;
        if let Some(paid) = self.diplomacy.answer_release(id, by, reply, day)? {
            if let Some(payer) = self.countries.get_mut(&paid.payer) {
                payer.treasury -= crate::money::Money(paid.payment);
            }
            if let Some(holder) = self.countries.get_mut(&paid.holder) {
                holder.treasury += crate::money::Money(paid.payment);
            }
        }
        Ok(())
    }

    /// A country takes back an offer to have an embargo lifted.
    pub fn end_release(&mut self, id: u32, by: CountryTag) -> Result<(), String> {
        let day = self.days_elapsed;
        self.diplomacy.end_release(id, by, day)
    }

    /// A country answers the terms in front of it: accept, reject, or offer others.
    pub fn answer_transit(
        &mut self,
        id: u32,
        by: CountryTag,
        reply: crate::diplomacy::Reply,
    ) -> Result<(), String> {
        let day = self.days_elapsed;
        self.diplomacy.answer(id, by, reply, day)
    }

    /// A country ends an agreement or takes back its offer.
    pub fn end_transit(&mut self, id: u32, by: CountryTag) -> Result<(), String> {
        let day = self.days_elapsed;
        self.diplomacy.end(id, by, day)
    }

    /// Works out what the separated parts of each country need carried between them, and what a province of several
    /// islands needs carried between its own, how much of it their ports can carry (`docs/trade-and-ports.md`), and
    /// takes what could not be carried out of the week's supply and demand.
    fn ship_between_lands(
        &mut self,
        all_operations: &mut [(CountryTag, Vec<crate::market::Operation>)],
        populations: &BTreeMap<CountryTag, crate::market::Population>,
        catalogue: &crate::economy::Catalogue,
    ) {
        self.lands.clear();
        self.archipelagos.clear();
        let Some(map) = self.migration_map.as_ref() else {
            for country in self.countries.values_mut() {
                country.market.set_shipping(0.0, BTreeMap::new());
            }
            return;
        };
        let pieces = crate::lands::lands_of(&self.province_owners, |province| {
            map.neighbours_of(province)
        });
        let mut isles_of: BTreeMap<CountryTag, Vec<u32>> = BTreeMap::new();
        for province in self.islands.keys() {
            if let Some(Some(owner)) = self.province_owners.get(*province as usize) {
                isles_of.entry(*owner).or_default().push(*province);
            }
        }
        let trade_good = catalogue.trade_capacity();
        for (tag, operations) in all_operations.iter_mut() {
            let Some(country) = self.countries.get_mut(tag) else {
                continue;
            };
            let parts = pieces.get(tag).filter(|parts| parts.len() > 1);
            let isles = isles_of.get(tag);
            if parts.is_none() && isles.is_none() {
                country.market.set_shipping(0.0, BTreeMap::new());
                continue;
            }
            let people = populations.get(tag);
            let total_people = people.map_or(0.0, |people| people.total() as f64);

            // What the households of the whole country want: what the market wanted of a good last week, less what
            // buildings use and what trade sent out.
            let mut used_everywhere: BTreeMap<crate::economy::GoodId, f32> = BTreeMap::new();
            for operation in operations.iter() {
                for (good, amount) in &operation.inputs {
                    if !catalogue.is_local(*good) {
                        *used_everywhere.entry(*good).or_default() += amount;
                    }
                }
            }
            let mut household: BTreeMap<crate::economy::GoodId, f32> = BTreeMap::new();
            for good in catalogue.goods() {
                if !good.is_traded() || catalogue.is_local(good.id) {
                    continue;
                }
                let wanted = country.market.quote(good.id).demand
                    - country.market.exported(good.id)
                    - used_everywhere.get(&good.id).copied().unwrap_or(0.0);
                if wanted > 0.0 {
                    household.insert(good.id, wanted);
                }
            }
            let household_total: f32 = household.values().sum();
            let mut unreached: BTreeMap<crate::economy::GoodId, f32> = BTreeMap::new();
            let mut shipping = 0.0f32;

            // A province of several islands first: its own ports carry what crosses between its islands.
            let mut spent_at: BTreeMap<u32, f32> = BTreeMap::new();
            let mut loss_at: BTreeMap<u32, f32> = BTreeMap::new();
            let mut island_reports = Vec::new();
            for province in isles.into_iter().flatten() {
                let Some(archipelago) = self.islands.get(province).copied() else {
                    continue;
                };
                let here = people.map_or(0.0, |people| people.in_province(*province) as f64);
                let share = if total_people > 0.0 {
                    (here / total_people) as f32
                } else {
                    0.0
                };
                let turnover: f32 = operations
                    .iter()
                    .filter(|operation| operation.province == *province)
                    .map(|operation| {
                        operation
                            .outputs
                            .iter()
                            .map(|(_, amount)| amount)
                            .sum::<f32>()
                            + operation
                                .inputs
                                .iter()
                                .map(|(_, amount)| amount)
                                .sum::<f32>()
                    })
                    .sum();
                let report = crate::lands::ship_island(
                    *province,
                    archipelago,
                    turnover,
                    household_total * share,
                    country.market.trade_capacity_in(*province),
                );
                if report.need <= 0.0 {
                    continue;
                }
                let spent = report.carried() * 2.0;
                shipping += spent;
                spent_at.insert(*province, spent);
                let lost = report.lost();
                loss_at.insert(*province, lost);
                for (good, wanted) in &household {
                    *unreached.entry(*good).or_default() += wanted * share * lost;
                }
                island_reports.push(report);
            }
            if !loss_at.is_empty() {
                for operation in operations.iter_mut() {
                    if let Some(lost) = loss_at.get(&operation.province) {
                        for (_, amount) in operation.outputs.iter_mut() {
                            *amount *= 1.0 - lost;
                        }
                    }
                }
            }
            if !island_reports.is_empty() {
                self.archipelagos.insert(*tag, island_reports);
            }

            // Then the parts of the country the sea divides.
            let Some(parts) = parts else {
                country.market.set_shipping(shipping, unreached);
                continue;
            };
            let land_of: BTreeMap<u32, usize> = parts
                .iter()
                .enumerate()
                .flat_map(|(index, provinces)| {
                    provinces.iter().map(move |province| (*province, index))
                })
                .collect();
            let mut books: Vec<crate::lands::LandBooks> = parts
                .iter()
                .map(|provinces| crate::lands::LandBooks {
                    provinces: provinces.clone(),
                    people: people.map_or(0.0, |people| {
                        provinces
                            .iter()
                            .map(|province| people.in_province(*province) as f64)
                            .sum()
                    }),
                    ..crate::lands::LandBooks::default()
                })
                .collect();
            for (province, capacity) in country.market.trade_capacity() {
                if let Some(index) = land_of.get(&province) {
                    // What a province's ships are already doing between its own islands is not there to carry more.
                    let left =
                        (capacity - spent_at.get(&province).copied().unwrap_or(0.0)).max(0.0);
                    books[*index].port += left;
                }
            }
            for operation in operations.iter() {
                let Some(index) = land_of.get(&operation.province) else {
                    continue;
                };
                for (good, amount) in &operation.outputs {
                    if !catalogue.is_local(*good) && Some(*good) != trade_good {
                        *books[*index].made.entry(*good).or_default() += amount;
                    }
                }
                for (good, amount) in &operation.inputs {
                    if !catalogue.is_local(*good) {
                        *books[*index].used.entry(*good).or_default() += amount;
                    }
                }
            }
            let reports = crate::lands::ship(books, &household);
            // What a land could not send is lost: its buildings' output of the good is less by that much.
            let mut lost_share: BTreeMap<(usize, crate::economy::GoodId), f32> = BTreeMap::new();
            let order: Vec<usize> = reports
                .iter()
                .map(|report| {
                    report
                        .provinces
                        .first()
                        .and_then(|province| land_of.get(province))
                        .copied()
                        .unwrap_or(0)
                })
                .collect();
            let mut made_in: BTreeMap<(usize, crate::economy::GoodId), f32> = BTreeMap::new();
            for operation in operations.iter() {
                if let Some(index) = land_of.get(&operation.province) {
                    for (good, amount) in &operation.outputs {
                        *made_in.entry((*index, *good)).or_default() += amount;
                    }
                }
            }
            let mut carried = 0.0f32;
            for (report, index) in reports.iter().zip(&order) {
                if report.home {
                    continue;
                }
                carried += report.carried();
                for (good, lost) in &report.lost {
                    let made = made_in.get(&(*index, *good)).copied().unwrap_or(0.0);
                    if made > 0.0 {
                        lost_share.insert((*index, *good), (1.0 - lost / made).clamp(0.0, 1.0));
                    }
                }
                for (good, wanted) in &report.unmet {
                    *unreached.entry(*good).or_default() += wanted;
                }
            }
            for operation in operations.iter_mut() {
                let Some(index) = land_of.get(&operation.province) else {
                    continue;
                };
                for (good, amount) in operation.outputs.iter_mut() {
                    if let Some(share) = lost_share.get(&(*index, *good)) {
                        *amount *= share;
                    }
                }
            }
            // The capacity of the ports at both ends is spent on what is carried.
            country
                .market
                .set_shipping(shipping + carried * 2.0, unreached);
            self.lands.insert(*tag, reports);
        }
    }

    /// Settles this week's trades against what every market saw last week, and says what each country's market and
    /// treasury have to take in.
    /// Who holds each canal, as of last week's trade: cheap enough for a screen to ask every frame. Before any trade
    /// has been settled it is worked out on the spot.
    pub fn canal_holders(&self) -> std::borrow::Cow<'_, [Option<CountryTag>]> {
        let canals = self.sea.as_ref().map_or(0, |sea| sea.canals().len());
        if canals > 0 && self.canal_holders.len() == canals {
            std::borrow::Cow::Borrowed(&self.canal_holders)
        } else {
            std::borrow::Cow::Owned(self.canal_owners())
        }
    }

    /// The holder of a canal sets (or, with no toll, takes away) a toll. Taking away the toll for everybody makes
    /// the canal free.
    pub fn set_canal_toll(
        &mut self,
        by: CountryTag,
        canal: &str,
        country: Option<CountryTag>,
        good: Option<crate::economy::GoodId>,
        toll: Option<crate::shipping::Toll>,
    ) -> Result<(), String> {
        let held = self
            .sea
            .as_ref()
            .and_then(|sea| sea.canal(canal))
            .and_then(|(index, _)| self.canal_owners().get(index).copied().flatten());
        match held {
            None => return Err(format!("There is no canal '{canal}' open.")),
            Some(holder) if holder != by => {
                return Err(format!("{canal} is held by {holder}, not {by}."));
            }
            Some(_) => {}
        }
        if country.is_some_and(|country| !self.countries.contains_key(&country)) {
            return Err("No such country.".to_owned());
        }
        let toll = match toll {
            Some(toll) => toll,
            None if country.is_none() && good.is_none() => crate::shipping::Toll::Flat(0.0),
            None => {
                return if self.canal_tolls.clear(canal, country, good) {
                    Ok(())
                } else {
                    Err("There is no such toll to take away.".to_owned())
                };
            }
        };
        let shuts_out = country.filter(|&named| {
            named != by
                && toll == crate::shipping::Toll::Barred
                && !self
                    .canal_tolls
                    .of(canal)
                    .any(|rule| rule.country == country && rule.good == good && rule.toll == toll)
        });
        self.canal_tolls.set(crate::shipping::TollRule {
            canal: canal.to_owned(),
            country,
            good,
            toll,
        })?;
        // A price of the holder's own for everybody no longer follows the cost of sailing.
        if country.is_none() && good.is_none() {
            self.canal_history
                .retain(|historic| historic.canal != canal);
        }
        if let Some(target) = shuts_out {
            self.rankle(target, by);
        }
        Ok(())
    }

    /// A country bans a good coming in or going out, with everybody or with one country. One aimed at a country
    /// costs that country's opinion of it. Returns the ban's id.
    pub fn set_ban(
        &mut self,
        by: CountryTag,
        direction: crate::trade::Direction,
        good: crate::economy::GoodId,
        partner: Option<CountryTag>,
    ) -> Result<u32, String> {
        for tag in [Some(by), partner].into_iter().flatten() {
            if !self.countries.contains_key(&tag) {
                return Err(format!("there is no country {tag}"));
            }
        }
        let day = self.days_elapsed;
        let id = self.tariffs.bans.set(by, direction, good, partner, day)?;
        if let Some(target) = partner {
            self.rankle(target, by);
        }
        Ok(id)
    }

    /// A country takes a ban of its own off.
    pub fn lift_ban(&mut self, by: CountryTag, id: u32) -> Result<(), String> {
        self.tariffs.bans.lift(id, by).map(|_| ())
    }

    /// What being shut out costs `by` in `target`'s opinion, at once, and the word of it.
    fn rankle(&mut self, target: CountryTag, by: CountryTag) {
        let day = self.days_elapsed;
        self.diplomacy
            .shift_opinion(target, by, -crate::tariff::OPINION_HIT);
        self.diplomacy.tell(
            target,
            day,
            crate::tr!("diplomacy.news.shut_out", country = by.to_string()),
        );
    }

    /// Who holds each canal: the owner of most of the canal buildings along it, or nobody where none stand.
    pub fn canal_owners(&self) -> Vec<Option<CountryTag>> {
        let Some(sea) = self.sea.as_ref() else {
            return Vec::new();
        };
        let mut standing: BTreeMap<u32, u32> = BTreeMap::new();
        for (plot, building, _, count) in self.industry.specialised() {
            if building == crate::Building::Canal {
                *standing.entry(plot.province).or_default() += count;
            }
        }
        sea.canals()
            .iter()
            .map(|canal| {
                let mut held: BTreeMap<CountryTag, u32> = BTreeMap::new();
                for (province, _) in &canal.stretches {
                    let count = standing.get(province).copied().unwrap_or(0);
                    if let Some(Some(owner)) = self.province_owners.get(*province as usize)
                        && count > 0
                    {
                        *held.entry(*owner).or_default() += count;
                    }
                }
                held.into_iter()
                    .max_by_key(|&(_, count)| count)
                    .map(|(owner, _)| owner)
            })
            .collect()
    }

    /// What a unit of trade capacity costs to run for a week the world over: what every port spent on ships, fuel and
    /// crews last week over what they could carry. `None` until ships have sailed.
    pub fn freight_rate(&self) -> Option<f64> {
        let (mut spent, mut carried) = (0.0, 0.0);
        for country in self.countries.values() {
            if let Some(running) = country.market.running_cost() {
                let capacity = f64::from(country.market.trade_capacity_total());
                spent += running * capacity;
                carried += capacity;
            }
        }
        (carried > 0.0).then(|| spent / carried)
    }

    /// Sets the price of each canal that follows the cost of sailing: the same share of a voyage as it asked at the
    /// campaign's start, at what a voyage costs now.
    pub fn index_canal_tolls(&mut self, rate: f64) {
        // A voyage that takes one unit of capacity takes it of the seller and of the buyer.
        let voyage = 2.0 * rate.max(crate::shipping::LEAST_RUNNING_COST);
        for historic in &self.canal_history {
            let _ = self.canal_tolls.set(crate::shipping::TollRule {
                canal: historic.canal.clone(),
                country: None,
                good: None,
                toll: crate::shipping::Toll::Flat(historic.share_of_voyage * voyage as f32),
            });
        }
    }

    /// The sea as it stands: every country's harbours and running costs, the land borders and the canals.
    pub(crate) fn sailing<'a>(
        &self,
        routes: &'a crate::shipping::SeaRoutes,
        tolls: &'a crate::shipping::TollBook,
        map: Option<&crate::immigration::MigrationMap>,
    ) -> crate::shipping::Sailing<'a> {
        let mut sailing = crate::shipping::Sailing::new(routes, tolls);
        sailing.owners = self.canal_owners();
        for (tag, country) in &self.countries {
            let ports = country
                .market
                .trade_capacity()
                .filter(|&(_, capacity)| capacity > 0.0)
                .map(|(province, _)| province);
            let harbours = routes.harbours(ports);
            if !harbours.is_empty() {
                sailing.harbours.insert(*tag, harbours);
            }
        }
        if let Some(rate) = self.freight_rate() {
            sailing.rate = rate;
        }
        // A country that trades through another's ports sails from them.
        for transit in self.diplomacy.transits().iter().filter(|t| t.is_active()) {
            if !sailing.harbours.contains_key(&transit.requester)
                && let Some(lent) = sailing.harbours.get(&transit.grantor).cloned()
            {
                sailing.harbours.insert(transit.requester, lent);
            }
        }
        if let Some(map) = map {
            for (province, owner) in self.province_owners.iter().enumerate() {
                let Some(owner) = owner else { continue };
                for next in map.neighbours_of(province as u32) {
                    if let Some(Some(other)) = self.province_owners.get(*next as usize)
                        && other > owner
                    {
                        sailing.borders.insert((*owner, *other));
                    }
                }
            }
        }
        sailing
    }

    fn settle_trade(
        &mut self,
        catalogue: &crate::economy::Catalogue,
        map: Option<&crate::immigration::MigrationMap>,
    ) -> BTreeMap<CountryTag, crate::trade::Flows> {
        let countries = &self.countries;
        self.trades
            .retain_countries(|tag| countries.contains_key(&tag));
        self.tariffs
            .retain_countries(|tag| countries.contains_key(&tag));
        if self.trades.all().is_empty() {
            self.pair_flows.clear();
            self.canal_passages.clear();
            return BTreeMap::new();
        }
        if let Some(rate) = self.freight_rate() {
            self.index_canal_tolls(rate);
        }
        let sea = self.sea.clone();
        let tolls = self.canal_tolls.clone();
        let sailing = sea
            .as_deref()
            .map(|routes| self.sailing(routes, &tolls, map));
        let countries = &self.countries;
        let capacity = |tag: CountryTag| {
            countries
                .get(&tag)
                .map_or(0.0, |country| country.market.trade_capacity_free())
        };
        let seen = |tag: CountryTag, good: crate::economy::GoodId| {
            countries
                .get(&tag)
                .map_or(crate::trade::Seen::default(), |country| {
                    let quote = country.market.quote(good);
                    crate::trade::Seen {
                        supply: quote.available(),
                        price: quote.price,
                    }
                })
        };
        // What a good is worth around the world before the world market has priced it: the mean of what it
        // fetches in the countries that have a price for it, or its value where none has.
        let reference = |good: crate::economy::GoodId| {
            let (sum, count) = countries
                .values()
                .map(|country| country.market.quote(good).price)
                .filter(|price| *price > 0.0)
                .fold((0.0f32, 0u32), |(sum, count), price| {
                    (sum + price, count + 1)
                });
            if count == 0 {
                catalogue.base_value(good)
            } else {
                sum / count as f32
            }
        };
        // What an embargo keeps out of whose hands. Goods go through ports: a country that trades through another's
        // (a transit agreement under its trade restrictions) is bound by that country's embargoes in proportion to how
        // much of what it can trade goes that way.
        let diplomacy = &self.diplomacy;
        let mut routes: BTreeMap<CountryTag, Vec<(CountryTag, f32)>> = BTreeMap::new();
        for transit in diplomacy
            .transits()
            .iter()
            .filter(|transit| transit.is_active() && transit.restricted)
        {
            let (Some(requester), Some(grantor)) = (
                countries.get(&transit.requester),
                countries.get(&transit.grantor),
            ) else {
                continue;
            };
            let borrowed = requester.market.leased().1;
            let all = requester.market.trade_capacity_total() + borrowed;
            if all > 0.0 {
                let lent = transit.share * grantor.market.trade_capacity_total();
                routes
                    .entry(transit.requester)
                    .or_default()
                    .push((transit.grantor, (lent / all).clamp(0.0, 1.0)));
            }
        }
        let access = |exporter: CountryTag, importer: CountryTag| -> f32 {
            if diplomacy.blocked(exporter, importer) {
                return 0.0;
            }
            // Short of an embargo, a country gives the goods it makes to those it likes first and buys by preference
            // from those it likes: dislike on either side is a share of the trade that does not happen.
            let liking = crate::diplomacy::dealings(diplomacy.opinion(exporter, importer))
                * crate::diplomacy::dealings(diplomacy.opinion(importer, exporter));
            let mut stopped = 0.0f32;
            for (host, share) in routes.get(&exporter).into_iter().flatten() {
                if diplomacy.blocked(*host, importer) {
                    stopped += share;
                }
            }
            for (host, share) in routes.get(&importer).into_iter().flatten() {
                if diplomacy.blocked(exporter, *host) {
                    stopped += share;
                }
            }
            (1.0 - stopped).clamp(0.0, 1.0) * liking
        };
        let tariffs = &self.tariffs;
        let tariff = |importer: CountryTag, exporter: CountryTag, good: crate::economy::GoodId| {
            tariffs.rate(importer, exporter, good)
        };
        // What each side makes a unit at this price, for a toll that takes a share of it.
        let margins =
            |seller: CountryTag, buyer: CountryTag, good: crate::economy::GoodId, price: f32| {
                crate::shipping::Margins {
                    seller: f64::from(price - seen(seller, good).price).max(0.0),
                    buyer: f64::from(seen(buyer, good).price - price).max(0.0),
                }
            };
        let voyage =
            |seller: CountryTag, buyer: CountryTag, good: crate::economy::GoodId, price: f32| {
                sailing.as_ref().map_or_else(Default::default, |sailing| {
                    let margins = margins(seller, buyer, good, price);
                    sailing
                        .way(
                            seller,
                            buyer,
                            good,
                            margins,
                            None,
                            crate::shipping::Free::None,
                        )
                        .voyage
                })
            };
        let flows = crate::trade::settle(
            &mut self.trades,
            &mut self.world_market,
            &capacity,
            &seen,
            &reference,
            &access,
            &tariff,
            &voyage,
            &self.tariffs.bans,
        );
        // What the canals were worth to what was carried, for their owners.
        let mut passages = Vec::new();
        if let Some(sailing) = sailing.as_ref() {
            for (importer, flow) in &flows {
                for (&(exporter, good), &units) in &flow.imports_from {
                    let price = self
                        .world_market
                        .price(good)
                        .unwrap_or_else(|| seen(exporter, good).price);
                    let margins = margins(exporter, *importer, good, price);
                    for (canal, worth, paid, used) in
                        sailing.worth(exporter, *importer, good, margins)
                    {
                        passages.push(crate::shipping::Passage {
                            canal: sailing.routes.canals()[canal].key.clone(),
                            exporter,
                            importer: *importer,
                            good,
                            units,
                            worth: worth as f32,
                            paid: paid as f32,
                            used,
                        });
                    }
                }
            }
        }
        // A canal with no rate of its own, from history or its owner, is given the one that would have brought the
        // most: its owner is not asked to give it away until they look.
        if let Some(sailing) = sailing.as_ref() {
            for (canal, owner) in sailing.routes.canals().iter().zip(&sailing.owners) {
                if owner.is_none()
                    || self.canal_tolls.standard(&canal.key).is_some()
                    || self.canal_history.iter().any(|h| h.canal == canal.key)
                {
                    continue;
                }
                let through = passages.iter().filter(|passage| passage.canal == canal.key);
                if let Some(rate) = crate::shipping::best_flat_rate(through) {
                    let _ = self.canal_tolls.set(crate::shipping::TollRule {
                        canal: canal.key.clone(),
                        country: None,
                        good: None,
                        toll: crate::shipping::Toll::Flat(rate),
                    });
                }
            }
        }
        if let Some(sailing) = sailing {
            self.canal_holders = sailing.owners;
        }
        self.canal_passages = passages;
        // Who sent what to whom, and what it does to what each thinks of the other.
        self.pair_flows.clear();
        for (importer, flow) in &flows {
            for ((exporter, good), units) in &flow.imports_from {
                self.pair_flows.push(crate::trade::PairFlow {
                    exporter: *exporter,
                    importer: *importer,
                    good: *good,
                    units: *units,
                });
            }
        }
        let mut between: BTreeMap<(CountryTag, CountryTag), f32> = BTreeMap::new();
        for pair in &self.pair_flows {
            let key = if pair.exporter < pair.importer {
                (pair.exporter, pair.importer)
            } else {
                (pair.importer, pair.exporter)
            };
            *between.entry(key).or_default() += pair.units;
        }
        for ((a, b), units) in between {
            self.diplomacy.trade_tie(a, b, units);
        }
        flows
    }

    /// What each government pays toward its buildings' output this week, from the subsidies it has set: the ones that
    /// still have buildings to cover, and only where the treasury has something to pay with.
    fn supports_this_week(
        &mut self,
        catalogue: &crate::economy::Catalogue,
    ) -> BTreeMap<CountryTag, Vec<crate::market::Support>> {
        if self.subsidies.all().is_empty() {
            return BTreeMap::new();
        }
        let countries = &self.countries;
        self.subsidies
            .retain_countries(|tag| countries.contains_key(&tag));
        let industry = &self.industry;
        self.subsidies.trim(|entry| {
            industry
                .groups(entry.plot, entry.building, entry.good)
                .iter()
                .find(|(modes, _)| *modes == entry.modes)
                .map_or(0, |(_, count)| *count)
        });
        let mut by_owner: BTreeMap<CountryTag, Vec<crate::market::Support>> = BTreeMap::new();
        for entry in self.subsidies.all() {
            let owner = entry.plot.owner;
            if self
                .countries
                .get(&owner)
                .is_none_or(|country| country.treasury.0 <= 0)
            {
                continue;
            }
            let Some(unit) =
                crate::market::unit_operation(catalogue, entry.building, entry.good, &entry.modes)
            else {
                continue;
            };
            let outputs: Vec<(crate::economy::GoodId, f32)> = unit
                .outputs
                .iter()
                .map(|(good, amount)| (*good, amount * entry.count as f32 * entry.rate))
                .collect();
            by_owner
                .entry(owner)
                .or_default()
                .push(crate::market::Support {
                    province: entry.plot.province,
                    building: entry.building,
                    product: entry.good,
                    outputs,
                });
        }
        by_owner
    }

    /// A government pays toward `count` of a group of its buildings' output, at `rate` of its value (`docs/trade-and-ports.md`).
    /// Zero buildings takes the subsidy off.
    pub fn set_subsidy(
        &mut self,
        by: CountryTag,
        plot: crate::industry::Plot,
        building: crate::economy::Building,
        good: crate::economy::GoodId,
        modes: &str,
        count: u32,
        rate: f32,
    ) -> Result<(), String> {
        if plot.owner != by {
            return Err("those buildings are not your country's".to_owned());
        }
        let modes = crate::industry::normalize_modes(modes);
        if count > 0 {
            let have = self
                .industry
                .groups(plot, building, good)
                .iter()
                .find(|(ways, _)| *ways == modes)
                .map_or(0, |(_, have)| *have);
            if have == 0 {
                return Err("there is no such group of buildings there".to_owned());
            }
            if count > have {
                return Err(format!("only {have} of them stand there"));
            }
        }
        self.subsidies
            .set(plot, building, good, &modes, count, rate)
    }

    /// Goods that undercut a country's main industries sour what it thinks of the countries that make them
    /// ([`crate::competition`]). Done once the week's trade is in the books.
    fn sour_on_competition(&mut self, catalogue: &crate::economy::Catalogue) {
        let importers: std::collections::BTreeSet<CountryTag> =
            self.pair_flows.iter().map(|pair| pair.importer).collect();
        let mut sours: Vec<(CountryTag, CountryTag, f32)> = Vec::new();
        for tag in importers {
            let Some(country) = self.countries.get(&tag) else {
                continue;
            };
            for harm in crate::competition::harms(country, catalogue, &self.pair_flows) {
                sours.push((tag, harm.exporter, harm.pain()));
            }
        }
        for (holder, of, pain) in sours {
            self.diplomacy.friction(holder, of, pain);
        }
    }

    /// Puts a standing order in for a country.
    pub fn add_trade(
        &mut self,
        country: CountryTag,
        direction: crate::trade::Direction,
        good: crate::economy::GoodId,
        amount: f32,
        partner: crate::trade::Partner,
        catalogue: &crate::economy::Catalogue,
    ) -> Result<u32, String> {
        if !self.countries.contains_key(&country) {
            return Err(format!("there is no country {country}"));
        }
        if let crate::trade::Partner::Country(other) = partner
            && !self.countries.contains_key(&other)
        {
            return Err(format!("there is no country {other}"));
        }
        match catalogue.get(good) {
            Some(found)
                if found.is_traded() && !catalogue.is_hidden(good) && !catalogue.is_local(good) => {
            }
            Some(found) => {
                return Err(format!(
                    "{} is not a good that is bought and sold",
                    found.name
                ));
            }
            None => return Err("there is no such good".to_owned()),
        }
        self.trades.add(country, direction, good, amount, partner)
    }

    /// Folds a week's births, deaths and moves into the running yearly figures.
    fn record_week(&mut self, week: &crate::demography::Week) {
        if week.is_empty() {
            return;
        }
        self.flow_weeks = self.flow_weeks.saturating_add(1);
        week.fold_into(&mut self.population_flow, self.flow_weeks);
    }

    /// The years of life expectancy a country's medical technologies have added in all.
    fn medicine_years_of(
        country: &Country,
        catalogue: &crate::economy::Catalogue,
        tech: &TechTree,
    ) -> f64 {
        catalogue.vitals().map_or(0.0, |vitals| {
            vitals.medicine_years(
                vitals
                    .medicine()
                    .keys()
                    .filter(|key| {
                        tech.by_key(key.as_str())
                            .is_some_and(|id| country.technologies.contains(id))
                    })
                    .map(String::as_str),
            )
        })
    }

    /// How one province's people stand: children a woman has, how long a newborn lives, the median age.
    pub fn province_vital_signs(
        &self,
        province: u32,
        catalogue: &crate::economy::Catalogue,
        tech: &TechTree,
    ) -> Option<crate::demography::VitalSigns> {
        let tag = self
            .province_owners
            .get(province as usize)
            .copied()
            .flatten()?;
        let country = self.countries.get(&tag)?;
        let medicine = Self::medicine_years_of(country, catalogue, tech);
        country
            .market
            .vital_signs_in(province, catalogue, tag.as_str(), medicine)
    }

    /// How a country's people stand, the provinces it holds averaged by their people.
    pub fn country_vital_signs(
        &self,
        tag: CountryTag,
        catalogue: &crate::economy::Catalogue,
        tech: &TechTree,
    ) -> Option<crate::demography::VitalSigns> {
        let country = self.countries.get(&tag)?;
        let medicine = Self::medicine_years_of(country, catalogue, tech);
        let mut total = crate::demography::VitalSigns::default();
        let mut ages = [0.0; crate::vitals::BANDS];
        let mut people = 0.0;
        for (province, owner) in self.province_owners.iter().enumerate() {
            if *owner != Some(tag) {
                continue;
            }
            let here = f64::from(self.province_population(province as u32));
            if here <= 0.0 {
                continue;
            }
            let signs = country.market.vital_signs_in(
                province as u32,
                catalogue,
                tag.as_str(),
                medicine,
            )?;
            total.children_per_woman += signs.children_per_woman * here;
            total.life_expectancy += signs.life_expectancy * here;
            let own = country
                .market
                .ages_in(province as u32, catalogue, tag.as_str());
            for (sum, share) in ages.iter_mut().zip(own) {
                *sum += share * here;
            }
            people += here;
        }
        if people <= 0.0 {
            return None;
        }
        total.children_per_woman /= people;
        total.life_expectancy /= people;
        total.median_age = crate::vitals::median_age(&ages);
        Some(total)
    }

    /// How one province's people are changing, per year, as measured over the last year or so.
    pub fn province_change(&self, province: u32) -> crate::demography::PopulationChange {
        crate::demography::PopulationChange {
            people: u64::from(self.province_population(province)),
            flow: self
                .population_flow
                .get(province as usize)
                .copied()
                .unwrap_or_default(),
            measured: self.flow_weeks > 0,
        }
    }

    /// How a country's people are changing, per year: the provinces it holds, summed.
    pub fn country_change(&self, tag: CountryTag) -> crate::demography::PopulationChange {
        let mut total = crate::demography::PopulationChange {
            measured: self.flow_weeks > 0,
            ..Default::default()
        };
        for (province, owner) in self.province_owners.iter().enumerate() {
            if *owner == Some(tag) {
                total.add(&self.province_change(province as u32));
            }
        }
        total
    }

    /// Runs a week of births and deaths in every province of every country, and
    /// changes the province populations by what came of it.
    fn grow(
        &mut self,
        catalogue: &crate::economy::Catalogue,
        tech: &TechTree,
        week: &mut crate::demography::Week,
    ) {
        if catalogue.homestead().is_none() || self.province_owners.is_empty() {
            return;
        }
        // The jobless leave at a flat rate only where nothing else moves people between countries.
        let flat_exits = self.migration_map.is_none() || catalogue.immigration().is_none();
        let tags: Vec<CountryTag> = self.countries.keys().copied().collect();
        for tag in tags {
            let changes = match self.countries.get_mut(&tag) {
                Some(country) => {
                    // What the country's medicine has added to how long its people live.
                    //
                    // STAND-IN(mortality-drivers): medical technology is the only thing that changes how
                    // long people live. Income, food, clean water as it is actually supplied, war and
                    // pollution do not yet.
                    let medicine = Self::medicine_years_of(country, catalogue, tech);
                    country
                        .market
                        .grow_detailed(catalogue, tag.as_str(), medicine, flat_exits)
                }
                None => continue,
            };
            for step in &changes {
                week.grew(step.province, step.births, step.deaths, step.exits);
            }
            for step in changes.iter().filter(|step| step.net != 0) {
                let (province, net) = (step.province, step.net);
                let now = i64::from(self.province_population(province));
                // Births and deaths among the contacted cannot take a province below
                // its uncontacted people, who are not part of them.
                let floor = i64::from(self.uncontacted_in(province))
                    + i64::from(self.semicontacted_in(province));
                let after = (now + net).clamp(floor, i64::from(u32::MAX));
                self.set_province_population(province, after as u32);
            }
        }
    }

    /// Sets each country's head-count to the sum of its provinces', now that
    /// provinces gain and lose people of their own accord.
    fn refresh_country_populations(&mut self) {
        if self.province_owners.is_empty() || self.province_population.is_empty() {
            return;
        }
        let mut totals: BTreeMap<CountryTag, u64> = BTreeMap::new();
        for (province, owner) in self.province_owners.iter().enumerate() {
            if let Some(owner) = owner {
                *totals.entry(*owner).or_insert(0) +=
                    u64::from(self.province_population(province as u32));
            }
        }
        for (tag, country) in self.countries.iter_mut() {
            country.population = totals.get(tag).copied().unwrap_or(0);
        }
    }

    /// Moves people between the provinces of each country, by what each country's
    /// market found this week: who is without work, where there are jobs, where
    /// there is room in a school.
    ///
    /// The province populations are the truth, so the move is made to them; each
    /// province's schooling goes with its people. Moves are of whole people, so a
    /// trickle too small to be one person is not made. Nobody leaves a province
    /// empty.
    fn migrate(
        &mut self,
        catalogue: &crate::economy::Catalogue,
        week: &mut crate::demography::Week,
    ) {
        let Some(rates) = catalogue.migration().copied() else {
            return;
        };
        // Without province owners there are no provinces to move between.
        if self.province_owners.is_empty() {
            return;
        }
        // People only move within a country, so each country's moves are worked at once with the others', and
        // what became of its provinces is written back in turn.
        struct Moved {
            people: BTreeMap<u32, u32>,
            moves: Vec<(u32, u32, u32)>,
            peoples: Option<crate::immigration::Settled>,
        }
        let populations = &self.province_population;
        let uncontacted = &self.province_uncontacted;
        let semicontacted = &self.province_semicontacted;
        let map = self.migration_map.as_ref();
        let leave_factor = catalogue
            .homestead()
            .map_or(1.0, |homestead| f64::from(homestead.leave_factor));
        let jobs = self.countries.keys().map(|&tag| (tag, ())).collect();
        let done = each_country(&mut self.countries, jobs, |country, ()| {
            let moves = crate::migration::plan(
                country.market.labour(),
                catalogue.education(),
                &rates,
                leave_factor,
            );
            let mut done = Moved {
                people: BTreeMap::new(),
                moves: Vec::new(),
                peoples: None,
            };
            let mut peoples = map.map(|map| map.moves());
            for step in moves {
                let count = step.count.round() as u32;
                let (from, to) = (step.from, step.to);
                let population = |people: &BTreeMap<u32, u32>, province: u32| {
                    people
                        .get(&province)
                        .copied()
                        .unwrap_or_else(|| populations.get(province as usize).copied().unwrap_or(0))
                };
                // The shares a market keeps are of the contacted: the tribal peoples
                // take no part.
                let contacted = |people: u32, province: u32| {
                    people
                        .saturating_sub(uncontacted.get(&province).copied().unwrap_or(0))
                        .saturating_sub(semicontacted.get(&province).copied().unwrap_or(0))
                };
                let from_people = population(&done.people, from);
                let from_contacted = contacted(from_people, from);
                if count == 0 || from_contacted <= count {
                    continue;
                }
                let to_people = population(&done.people, to);
                let to_contacted = contacted(to_people, to);
                // Self-sufficient people stay so wherever they go.
                let moved_self = f64::from(count) * step.self_sufficient;
                let leaving_share = country.market.self_sufficient_in(from, catalogue);
                let arriving_share = country.market.self_sufficient_in(to, catalogue);
                // The people who go take their schooling with them.
                let level = step.level.index();
                let mut leaving = country
                    .market
                    .education_in(from, catalogue)
                    .map(|share| share * f64::from(from_contacted));
                leaving[level] = (leaving[level] - f64::from(count)).max(0.0);
                let remaining = f64::from(from_contacted - count);
                country.market.set_education(
                    from,
                    leaving.map(|heads| heads / remaining),
                    catalogue,
                );
                let mut arriving = country
                    .market
                    .education_in(to, catalogue)
                    .map(|share| share * f64::from(to_contacted));
                arriving[level] += f64::from(count);
                let total = f64::from(to_contacted + count);
                country
                    .market
                    .set_education(to, arriving.map(|heads| heads / total), catalogue);
                country.market.set_self_sufficient(
                    from,
                    (leaving_share * f64::from(from_contacted) - moved_self) / remaining,
                    catalogue,
                );
                country.market.set_self_sufficient(
                    to,
                    (arriving_share * f64::from(to_contacted) + moved_self) / total,
                    catalogue,
                );
                done.people.insert(from, from_people - count);
                done.people.insert(to, to_people + count);
                done.moves.push((from, to, count));
                // The people who move take their peoples with them.
                if let Some(peoples) = peoples.as_mut() {
                    peoples.send(from, f64::from(count), to, f64::from(to_people));
                }
            }
            done.peoples = peoples.map(crate::immigration::Moves::into_settled);
            done
        });
        for moved in done.into_values() {
            for (province, people) in moved.people {
                self.set_province_population(province, people);
            }
            for (from, to, count) in moved.moves {
                week.moved(from, to, count);
            }
            if let (Some(map), Some(peoples)) = (self.migration_map.as_mut(), moved.peoples) {
                map.apply(peoples);
            }
        }
        if let Some(mut map) = self.migration_map.take() {
            self.keep_peoples(&mut map);
            self.migration_map = Some(map);
        }
    }

    /// Moves people between countries, by the plan of who leaves where and who they go to (see
    /// [`crate::immigration`]).
    ///
    /// Each country that loses people takes them from its provinces, the jobless first and hardly ever
    /// anyone who has work, and only ever from those with no homestead, never the last one in a province.
    /// What is taken is divided among the countries they go to, and each share among that country's
    /// provinces by how much each draws them. The people who go keep their ages, their schooling and
    /// their peoples and languages, and arrive as people with no homestead, like the rest of the reliant:
    /// a province that takes them in is the more of their people for it.
    fn migrate_abroad(
        &mut self,
        catalogue: &crate::economy::Catalogue,
        week: &mut crate::demography::Week,
    ) {
        use crate::immigration::{Country, allocate, plan, whole};
        use crate::market::Emigrants;
        use crate::vitals::{Ages, BANDS};

        let Some(settings) = catalogue.immigration().copied() else {
            return;
        };
        let Some(mut map) = self.migration_map.take() else {
            return;
        };
        if map.is_empty() || self.province_owners.is_empty() {
            self.migration_map = Some(map);
            return;
        }
        let baseline_of = |tag: CountryTag| -> (f64, Ages) {
            catalogue
                .vitals()
                .map_or((0.0, [1.0 / BANDS as f64; BANDS]), |vitals| {
                    let country = vitals.country(tag.as_str());
                    (country.net, country.ages)
                })
        };

        // The provinces each country holds, and how many people there are outside the tribes.
        let mut held: BTreeMap<CountryTag, Vec<u32>> = BTreeMap::new();
        for (province, owner) in self.province_owners.iter().enumerate() {
            if let Some(owner) = owner
                && self.countries.contains_key(owner)
            {
                held.entry(*owner).or_default().push(province as u32);
            }
        }
        let mut countries: Vec<Country> = Vec::new();
        for (tag, provinces) in &held {
            let people: f64 = provinces
                .iter()
                .map(|&province| f64::from(self.contacted_in(province)))
                .sum();
            if people < 1000.0 {
                continue;
            }
            let Some(country) = self.countries.get_mut(tag) else {
                continue;
            };
            countries.push(Country {
                tag: *tag,
                people,
                net: baseline_of(*tag).0,
                jobless: country.market.jobless_ratio(),
                income: country.market.income_ratio(),
            });
        }
        let plan = plan(&settings, &map, &countries);
        let tick = self.flow_weeks;

        // Who leaves each country, and from where.
        struct Party {
            people: Emigrants,
            peoples: BTreeMap<u16, f64>,
        }
        let mut parties: Vec<(usize, Party)> = Vec::new();
        for (from, origin) in countries.iter().enumerate() {
            let wanted = whole(plan.leaving(from) / 52.0, tick, from as u32, u32::MAX);
            if wanted == 0 {
                continue;
            }
            let Some(provinces) = held.get(&origin.tag) else {
                continue;
            };
            let (_, ages_at) = baseline_of(origin.tag);
            let contacted: Vec<u32> = provinces
                .iter()
                .map(|&province| self.contacted_in(province))
                .collect();
            let Some(country) = self.countries.get_mut(&origin.tag) else {
                continue;
            };
            // People who are paid where they are stay: the ones who go are the jobless, a great many
            // more of them than of those with work.
            let labour: BTreeMap<u32, (f64, f64)> = country
                .market
                .labour()
                .iter()
                .map(|entry| {
                    let reliant = entry.people * (1.0 - entry.self_sufficient);
                    let jobless = entry.free.iter().sum::<f64>().min(entry.people)
                        * (1.0 - entry.self_sufficient);
                    (entry.province, (reliant, jobless.min(reliant)))
                })
                .collect();
            let mut weights = Vec::with_capacity(provinces.len());
            let mut caps = Vec::with_capacity(provinces.len());
            for province in provinces {
                let (reliant, jobless) = labour.get(province).copied().unwrap_or((0.0, 0.0));
                let employed = reliant - jobless;
                weights.push(jobless + 0.05 * employed);
                caps.push(
                    (jobless * settings.jobless_leave + employed * settings.employed_leave).floor()
                        as u32,
                );
            }
            let shares = allocate(wanted, &weights, &caps);
            let mut party = Party {
                people: Emigrants::none(),
                peoples: BTreeMap::new(),
            };
            let mut taken: Vec<(u32, u32)> = Vec::new();
            for ((&province, &share), &contacted) in provinces.iter().zip(&shares).zip(&contacted) {
                if share == 0 {
                    continue;
                }
                if let Some(gone) = country.market.release(
                    province,
                    share,
                    contacted,
                    &ages_at,
                    &settings.leaving,
                    catalogue,
                ) {
                    let people = gone.people().round() as u32;
                    party.people.add(&gone);
                    for (culture, heads) in map.take_mix(province, f64::from(people)) {
                        *party.peoples.entry(culture).or_default() += heads;
                    }
                    taken.push((province, people));
                }
            }
            for (province, people) in taken {
                let now = self.province_population(province);
                self.set_province_population(province, now.saturating_sub(people));
                week.grew(province, 0.0, 0.0, f64::from(people));
            }
            if party.people.people() > 0.0 {
                parties.push((from, party));
            }
        }
        // Where they go: first the country, then the province. Each destination is worked out once, from
        // everyone who is coming to it: reading the provinces of the United States for each of two hundred
        // senders would be the slowest thing the week does.
        let mut inbound: BTreeMap<usize, Vec<(usize, u32)>> = BTreeMap::new();
        for (index, (from, party)) in parties.iter().enumerate() {
            let total = party.people.people().round() as u32;
            let flows: Vec<f64> = (0..countries.len())
                .map(|to| plan.flow(*from, to))
                .collect();
            let caps = vec![u32::MAX; flows.len()];
            for (to, &count) in allocate(total, &flows, &caps).iter().enumerate() {
                if count > 0 {
                    inbound.entry(to).or_default().push((index, count));
                }
            }
        }
        for (to, senders) in inbound {
            let destination = countries[to].tag;
            let Some(provinces) = held.get(&destination) else {
                continue;
            };
            // Everyone who is coming, as one group: their ages and schooling, and the peoples among them.
            let mut group = Emigrants::none();
            let mut peoples: BTreeMap<u16, f64> = BTreeMap::new();
            for (index, count) in &senders {
                let party = &parties[*index].1;
                let part = f64::from(*count) / party.people.people().max(1.0);
                group.add(&party.people.part(part));
                for (&id, &heads) in &party.peoples {
                    *peoples.entry(id).or_default() += heads * part;
                }
            }
            let count: u32 = senders.iter().map(|(_, count)| count).sum();
            let heads: Vec<(u16, f64)> = peoples.iter().map(|(&id, &n)| (id, n)).collect();
            let leavers = map.leavers_of(&heads);
            let people: Vec<f64> = provinces
                .iter()
                .map(|&province| f64::from(self.contacted_in(province)))
                .collect();
            let mut weights = map.weights(&settings, leavers.as_ref(), provinces, &people);
            // A week's arrivals go to the provinces that draw them most, not to every province with a share of
            // a person: a few people in each of thousands of districts is thousands of small changes for
            // what is, over a year, the same settling.
            let keep = (count as usize / 10).clamp(32, 400);
            if weights.len() > keep {
                let mut order: Vec<usize> = (0..weights.len()).collect();
                order.sort_by(|a, b| weights[*b].total_cmp(&weights[*a]).then(a.cmp(b)));
                for &at in &order[keep..] {
                    weights[at] = 0.0;
                }
            }
            let caps = vec![u32::MAX; provinces.len()];
            let shares = allocate(count, &weights, &caps);
            let (_, ages_at) = baseline_of(destination);
            for (&province, &share) in provinces.iter().zip(&shares) {
                if share == 0 {
                    continue;
                }
                let contacted = self.contacted_in(province);
                let part = f64::from(share) / f64::from(count);
                if let Some(country) = self.countries.get_mut(&destination) {
                    country.market.admit(
                        province,
                        &group.part(part),
                        contacted,
                        &ages_at,
                        catalogue,
                    );
                }
                let now = self.province_population(province);
                // A people of a few hundredths of a person has not settled: only those who have come count.
                let settled: Vec<(u16, f64)> = heads
                    .iter()
                    .map(|&(id, n)| (id, n * part))
                    .filter(|&(_, n)| n >= 0.05)
                    .collect();
                map.add_people(province, f64::from(now), &settled);
                self.set_province_population(province, now.saturating_add(share));
                week.arrived(province, share);
            }
        }
        self.keep_peoples(&mut map);
        self.migration_map = Some(map);
    }

    /// Takes the peoples of the provinces that migration has changed into the state, which saves them.
    fn keep_peoples(&mut self, map: &mut crate::immigration::MigrationMap) {
        let changed = map.take_changed();
        if changed.is_empty() {
            return;
        }
        for province in changed {
            self.province_peoples
                .insert(province, map.peoples_of(province));
        }
        self.peoples_revision = self.peoples_revision.wrapping_add(1);
    }

    /// Advances every nation's research by one day.
    ///
    /// A nation with nothing selected picks the next thing up the tree, so a
    /// campaign left to run does visibly progress rather than sitting still.
    /// That is a placeholder for research priorities the player and the AI will
    /// set later, and it is deliberately the same deterministic choice for
    /// everyone: two runs of one save must not diverge.
    fn tick_research(&mut self, tech: &TechTree) {
        if tech.is_empty() {
            return;
        }
        for country in self.countries.values_mut() {
            if let Some(research) = &mut country.research {
                research.days_done += 1;
                if research.is_complete() {
                    country.technologies.insert(research.tech);
                    country.research = None;
                }
            }
            if country.research.is_none()
                && let Some(next) = tech.next_for(&country.technologies)
                && let Some(technology) = tech.get(next)
            {
                country.research = Some(Research::new(technology));
            }
        }
    }

    /// Seeds every nation's technology from how far along the tree it starts.
    ///
    /// Called once when a campaign begins. A nation with no entry in the levels
    /// file falls back to that file's default row.
    pub fn seed_technology(&mut self, tech: &TechTree, levels: &StartingLevels) {
        let scenario_year = self.scenario.start_date().year();
        for country in self.countries.values_mut() {
            let frontier = levels.frontier(scenario_year, country.tag.as_str());
            country.technologies = tech.researched_by(frontier);
            country.research = tech
                .next_for(&country.technologies)
                .and_then(|id| tech.get(id))
                .map(Research::new);
        }
    }

    /// Whether a setting of this game is on.
    pub fn setting(&self, setting: crate::settings::Setting) -> bool {
        use crate::settings::Setting;
        match setting {
            Setting::EndDate => !self.end_date_disabled,
            Setting::DisputedCountries => self.disputed_countries_enabled,
            Setting::Tastes => self.tastes_enabled,
            Setting::Taxes => self.taxes_enabled,
            Setting::ExpandedGoods => self.expanded_goods,
            Setting::CountryAi => self.ai_enabled,
        }
    }

    /// Turns a setting of this game on or off. The disputed countries only decide how the map is seeded, so
    /// changing them here changes nothing already built: whoever calls it for a world that has been built
    /// builds it again.
    pub fn set_setting(&mut self, setting: crate::settings::Setting, on: bool) {
        use crate::settings::Setting;
        match setting {
            Setting::EndDate => self.end_date_disabled = !on,
            Setting::DisputedCountries => self.disputed_countries_enabled = on,
            Setting::Tastes => self.tastes_enabled = on,
            Setting::Taxes => self.taxes_enabled = on,
            Setting::ExpandedGoods => self.expanded_goods = on,
            Setting::CountryAi => self.ai_enabled = on,
        }
    }

    /// How many technologies a nation holds.
    pub fn technology_count(&self, tag: CountryTag) -> usize {
        self.country(tag).map_or(0, |c| c.technologies.len())
    }
}

/// Serde default for the switches that are on unless a game says otherwise: a save from before the switch
/// had it on.
fn default_on() -> bool {
    true
}

/// Serde default for [`GameState::disputed_countries_enabled`] — `bool`'s own
/// default is `false`, but a save written before this field existed started
/// with disputed countries present, so a missing field must deserialize to
/// `true` rather than silently merging countries that save never had merged.
fn default_disputed_countries_enabled() -> bool {
    true
}

/// Works out what one country's households ask for, given who its people are.
fn appetites_of(
    tastes: &crate::taste::Tastes,
    trends: &[crate::taste::Trend],
    today: Date,
    population: &crate::market::Population,
    map: Option<&crate::immigration::MigrationMap>,
    catalogue: &crate::economy::Catalogue,
) -> crate::taste::Appetites {
    let Some(map) = map else {
        return crate::taste::Appetites::default();
    };
    if (tastes.rules().is_empty() && trends.is_empty()) || population.is_national() {
        return crate::taste::Appetites::default();
    }
    let provinces: Vec<(u32, f64)> = population
        .iter()
        .map(|(province, people)| (province, people as f64))
        .collect();
    tastes.appetites(trends, today, &provinces, map, catalogue)
}

/// How much of a holding's `labour` its country's government leaves to companies.
fn companies_may_use(
    countries: &BTreeMap<CountryTag, Country>,
    national: &BTreeMap<CountryTag, f32>,
    holding: crate::industry::Holding,
    labour: f32,
) -> f32 {
    countries.get(&holding.owner).map_or(0.0, |country| {
        country.company_building.most(
            holding.state,
            labour,
            national.get(&holding.owner).copied().unwrap_or(0.0),
        )
    })
}

/// Does `work` for each country there is a job for, on as many cores as there are, and gives back what each made
/// of it in tag order. `work` has one country and its job to go on, so it comes out the same whichever is done
/// first.
fn each_country<J: Send, R: Send>(
    countries: &mut BTreeMap<CountryTag, Country>,
    mut jobs: BTreeMap<CountryTag, J>,
    work: impl Fn(&mut Country, J) -> R + Sync,
) -> BTreeMap<CountryTag, R> {
    use rayon::prelude::*;
    let paired: Vec<_> = countries
        .iter_mut()
        .filter_map(|(tag, country)| jobs.remove(tag).map(|job| (*tag, country, job)))
        .collect();
    // Countries differ hugely in size, so they are handed out one at a time.
    let done: Vec<_> = paired
        .into_par_iter()
        .with_max_len(1)
        .map(|(tag, country, job)| (tag, work(country, job)))
        .collect();
    done.into_iter().collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::country::Country;
    use crate::economy::Catalogue;

    fn tag(text: &str) -> CountryTag {
        CountryTag::new(text).unwrap()
    }

    #[test]
    fn the_weeks_work_is_shared_over_its_days_and_a_save_keeps_what_is_half_done() {
        let assets = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
        let catalogue = Catalogue::load(&assets).unwrap();
        let tree = TechTree::default();
        let mut state = GameState::new(ScenarioId::ModernDay2016);
        state
            .countries
            .insert(tag("USA"), Country::new(tag("USA"), "USA"));
        state.set_province_owners(vec![Some(tag("USA"))]);
        state.set_province_populations(vec![50_000]);
        let plot = crate::industry::Plot {
            state: 1,
            province: 0,
            owner: tag("USA"),
        };
        let wheat = catalogue.id_of("wheat").unwrap();
        state
            .industry
            .place(plot, crate::economy::Building::Field, 10);
        state
            .industry
            .assign(plot, crate::economy::Building::Field, wheat, 10);
        state.clock.set_speed(Speed::Speed1);
        let ran = |state: &GameState| state.countries[&tag("USA")].market.has_run();

        // Two days before the markets settle the count is taken, and a save made then keeps it.
        assert_eq!(state.update(5.0, &tree, &catalogue), 5);
        assert!(state.reckoning.counted.is_some());
        assert!(!ran(&state));
        let bytes = crate::save::encode("Mid week", &state).unwrap();
        let (_, restored) = crate::save::decode(&bytes, std::path::Path::new("test")).unwrap();
        assert_eq!(restored.reckoning, state.reckoning);

        // The markets settle on the seventh day, and people are born and die on the days after.
        state.update(2.0, &tree, &catalogue);
        assert!(ran(&state));
        assert!(state.reckoning.counted.is_none());
        assert!(state.reckoning.people.is_some());
        let bytes = crate::save::encode("Mid week", &state).unwrap();
        let (_, restored) = crate::save::decode(&bytes, std::path::Path::new("test")).unwrap();
        assert_eq!(restored.reckoning, state.reckoning);

        // By the third day after, nothing is left in hand.
        state.update(3.0, &tree, &catalogue);
        assert!(state.reckoning.is_idle());
    }

    #[test]
    fn new_state_starts_on_the_scenario_date_and_paused() {
        let state = GameState::new(ScenarioId::ModernDay2016);
        assert_eq!(state.date, Date::ymd(2016, 1, 1));
        assert!(state.clock.is_paused());
        assert_eq!(state.days_elapsed, 0);
    }

    #[test]
    fn ticking_advances_the_calendar_by_the_days_elapsed() {
        let mut state = GameState::new(ScenarioId::GrandCampaign1836);
        state.clock.set_speed(Speed::Speed1); // one day per real second
        let days = state.update(5.0, &TechTree::default(), &Catalogue::default());
        assert_eq!(days, 5);
        assert_eq!(state.date, Date::ymd(1836, 1, 6));
        assert_eq!(state.days_elapsed, 5);
    }

    #[test]
    fn simulation_stops_and_pauses_at_the_scenario_end() {
        let mut state = GameState::new(ScenarioId::GrandCampaign1836);
        // Jump to the day before the end so the boundary is reached in one tick.
        state.date = state.end_date().add_days(-1);
        state.clock.set_speed(Speed::Speed5);
        state.update(10.0, &TechTree::default(), &Catalogue::default());
        assert_eq!(state.date, state.end_date());
        assert!(state.is_finished());
        assert!(state.clock.is_paused(), "clock must stop at the end date");

        // A finished campaign must not advance further even if resumed.
        state.clock.set_speed(Speed::Speed5);
        assert_eq!(
            state.update(10.0, &TechTree::default(), &Catalogue::default()),
            0
        );
        assert_eq!(state.date, state.end_date());
    }

    #[test]
    fn disabling_the_end_date_lets_the_campaign_run_past_it() {
        let mut state = GameState::new(ScenarioId::GrandCampaign1836);
        state.end_date_disabled = true;
        state.date = state.end_date().add_days(-1);
        state.clock.set_speed(Speed::Speed5);

        state.update(10.0, &TechTree::default(), &Catalogue::default());
        assert!(
            state.date > state.end_date(),
            "the campaign should have run straight past its end date"
        );
        assert!(!state.is_finished());
        assert!(
            !state.clock.is_paused(),
            "nothing should auto-pause a campaign with no enforced end"
        );

        // And it keeps going indefinitely, not just one tick past the line.
        // Driven a frame at a time because a single `update` call is itself
        // capped at `MAX_DAYS_PER_FRAME`; the point being tested is that
        // nothing about the end date stops repeated frames from accumulating.
        run_days(&mut state, &TechTree::default(), 3000);
        assert!(state.date > state.end_date().add_days(3000));
        assert!(!state.is_finished());
    }

    #[test]
    fn end_date_still_reports_the_scenarios_own_date_when_disabled() {
        // The flag turns off enforcement, not the underlying fact. The save
        // browser and campaign summary still want to know where the story was
        // originally meant to end.
        let mut state = GameState::new(ScenarioId::GrandCampaign1836);
        let original_end = state.end_date();
        state.end_date_disabled = true;
        assert_eq!(state.end_date(), original_end);
    }

    #[test]
    fn the_end_date_toggle_survives_a_save() {
        let mut state = GameState::new(ScenarioId::ModernDay2016);
        state.end_date_disabled = true;
        let bytes = crate::save::encode("No End", &state).unwrap();
        let (_, restored) = crate::save::decode(&bytes, std::path::Path::new("test")).unwrap();
        assert!(restored.end_date_disabled);
    }

    #[test]
    fn saves_written_before_the_toggle_existed_default_to_enforced() {
        let state = GameState::new(ScenarioId::GrandCampaign1836);
        let mut json: serde_json::Value =
            serde_json::from_str(&serde_json::to_string(&state).unwrap()).unwrap();
        json.as_object_mut().unwrap().remove("end_date_disabled");
        let restored: GameState = serde_json::from_value(json).unwrap();
        assert!(
            !restored.end_date_disabled,
            "an old save with no opinion on the toggle must keep the end date enforced"
        );
    }

    #[test]
    fn disputed_countries_are_enabled_by_default() {
        let state = GameState::new(ScenarioId::GrandCampaign1836);
        assert!(state.disputed_countries_enabled);
    }

    #[test]
    fn the_disputed_countries_toggle_survives_a_save() {
        let mut state = GameState::new(ScenarioId::ModernDay2016);
        state.disputed_countries_enabled = false;
        let bytes = crate::save::encode("Merged", &state).unwrap();
        let (_, restored) = crate::save::decode(&bytes, std::path::Path::new("test")).unwrap();
        assert!(!restored.disputed_countries_enabled);
    }

    #[test]
    fn saves_written_before_the_disputed_toggle_existed_default_to_enabled() {
        let state = GameState::new(ScenarioId::GrandCampaign1836);
        let mut json: serde_json::Value =
            serde_json::from_str(&serde_json::to_string(&state).unwrap()).unwrap();
        json.as_object_mut()
            .unwrap()
            .remove("disputed_countries_enabled");
        let restored: GameState = serde_json::from_value(json).unwrap();
        assert!(
            restored.disputed_countries_enabled,
            "an old save with no opinion on the toggle must keep disputed countries as they were"
        );
    }

    #[test]
    fn country_iteration_order_is_deterministic() {
        let mut state = GameState::new(ScenarioId::GrandCampaign1836);
        for name in ["ZAF", "USA", "FRA", "ENG"] {
            state.insert_country(Country::new(tag(name), name));
        }
        let order: Vec<_> = state.countries.keys().map(|t| t.to_string()).collect();
        assert_eq!(order, ["ENG", "FRA", "USA", "ZAF"]);
    }

    #[test]
    fn renaming_a_province_survives_a_save() {
        let mut state = GameState::new(ScenarioId::ModernDay2016);
        state.rename_province(42, "Königsberg");
        assert_eq!(state.province_name(42), Some("Königsberg"));

        let bytes = crate::save::encode("Renamed", &state).unwrap();
        let (_, restored) = crate::save::decode(&bytes, std::path::Path::new("test")).unwrap();
        assert_eq!(restored.province_name(42), Some("Königsberg"));
    }

    #[test]
    fn an_empty_rename_restores_the_map_name() {
        // Clearing the field should give the province its original name back,
        // not leave it blank.
        let mut state = GameState::new(ScenarioId::ModernDay2016);
        state.rename_province(7, "Somewhere");
        state.rename_province(7, "   ");
        assert_eq!(state.province_name(7), None);
        assert!(state.province_names.is_empty());
    }

    #[test]
    fn renames_are_trimmed_and_only_stored_when_set() {
        let mut state = GameState::new(ScenarioId::ModernDay2016);
        assert_eq!(state.province_name(1), None);
        state.rename_province(1, "  Vienna  ");
        assert_eq!(state.province_name(1), Some("Vienna"));
    }

    #[test]
    fn saves_written_before_renames_existed_still_load() {
        // The field is skipped when empty, so an older save has no key for it
        // at all; deserialising must not fail on that.
        let state = GameState::new(ScenarioId::GrandCampaign1836);
        let json = serde_json::to_string(&state).unwrap();
        assert!(
            !json.contains("province_names"),
            "an empty override map should not be written at all"
        );
        let restored: GameState = serde_json::from_str(&json).unwrap();
        assert!(restored.province_names.is_empty());
    }

    #[test]
    fn power_links_join_two_provinces_whichever_way_round_they_are_named() {
        let mut state = GameState::new(ScenarioId::GrandCampaign1836);
        assert!(state.link_power(5, 2));
        // The same link, said the other way, is not a new one.
        assert!(!state.link_power(2, 5));
        assert!(
            !state.link_power(3, 3),
            "a province is not joined to itself"
        );
        assert_eq!(state.power_neighbours(2), vec![5]);
        assert_eq!(state.power_neighbours(5), vec![2]);
        assert!(state.power_neighbours(9).is_empty());
        assert!(state.unlink_power(5, 2));
        assert!(!state.unlink_power(5, 2));
        assert!(state.power_links.is_empty());
    }

    #[test]
    fn only_links_inside_one_country_are_wires() {
        let mut state = GameState::new(ScenarioId::GrandCampaign1836);
        state.set_province_owners(vec![Some(tag("USA")), Some(tag("USA")), Some(tag("FRA"))]);
        state.link_power(0, 1);
        state.link_power(1, 2);
        assert_eq!(state.power_links_of(tag("USA")), vec![(0, 1)]);
        assert!(state.power_links_of(tag("FRA")).is_empty());
        // And a conquest brings the wires with it.
        state.set_province_owner(2, tag("USA"));
        assert_eq!(state.power_links_of(tag("USA")), vec![(0, 1), (1, 2)]);
    }

    #[test]
    fn power_links_survive_a_save_and_an_old_save_has_none() {
        let mut state = GameState::new(ScenarioId::GrandCampaign1836);
        let json = serde_json::to_string(&state).unwrap();
        assert!(!json.contains("power_links"), "an empty set is not written");
        state.link_power(1, 4);
        let json = serde_json::to_string(&state).unwrap();
        let restored: GameState = serde_json::from_str(&json).unwrap();
        assert_eq!(restored.power_links, state.power_links);
        let old: GameState = serde_json::from_str(
            &serde_json::to_string(&GameState::new(ScenarioId::GrandCampaign1836)).unwrap(),
        )
        .unwrap();
        assert!(old.power_links.is_empty());
    }

    #[test]
    fn a_province_nobody_has_been_given_reports_no_owner() {
        let state = GameState::new(ScenarioId::GrandCampaign1836);
        assert_eq!(state.province_owner(7), None);
    }

    #[test]
    fn a_province_reports_the_country_it_was_given_to() {
        let mut state = GameState::new(ScenarioId::GrandCampaign1836);
        state.set_province_owner(7, tag("USA"));
        assert_eq!(state.province_owner(7), Some(tag("USA")));
        // Provinces before it have nobody.
        assert_eq!(state.province_owner(3), None);
    }

    #[test]
    fn changing_hands_replaces_the_owner_and_nothing_else() {
        let mut state = GameState::new(ScenarioId::GrandCampaign1836);
        state.set_province_owners(vec![Some(tag("USA")), Some(tag("USA")), Some(tag("FRA"))]);
        state.set_province_owner(1, tag("FRA"));
        assert_eq!(state.province_owner(0), Some(tag("USA")));
        assert_eq!(state.province_owner(1), Some(tag("FRA")));
        assert_eq!(
            state.provinces_of(tag("FRA")).collect::<Vec<_>>(),
            vec![1, 2]
        );
        assert_eq!(state.provinces_of(tag("USA")).collect::<Vec<_>>(), vec![0]);
    }

    #[test]
    fn province_ownership_survives_a_save() {
        let mut state = GameState::new(ScenarioId::ModernDay2016);
        state.set_province_owners(vec![Some(tag("USA")), None, Some(tag("FRA"))]);
        state.set_province_owner(1, tag("MEX"));

        let bytes = crate::save::encode("Owned", &state).unwrap();
        let (_, restored) = crate::save::decode(&bytes, std::path::Path::new("test")).unwrap();
        assert_eq!(restored.province_owners, state.province_owners);
    }

    #[test]
    fn a_game_with_no_ownership_table_writes_none() {
        let state = GameState::new(ScenarioId::GrandCampaign1836);
        let json = serde_json::to_string(&state).unwrap();
        assert!(!json.contains("province_owners"));
        let restored: GameState = serde_json::from_str(&json).unwrap();
        assert!(restored.province_owners.is_empty());
    }

    #[test]
    fn province_populations_survive_a_save() {
        let mut state = GameState::new(ScenarioId::GrandCampaign1836);
        state.set_province_populations(vec![1200, 0, 43_000]);
        assert_eq!(state.province_population(2), 43_000);
        assert_eq!(state.world_population(), 44_200);

        let bytes = crate::save::encode("Peopled", &state).unwrap();
        let (_, restored) = crate::save::decode(&bytes, std::path::Path::new("test")).unwrap();
        assert_eq!(restored.province_population, state.province_population);
    }

    #[test]
    fn a_province_beyond_the_table_reads_as_zero_and_writes_by_growing() {
        // The table is sized by the map, so a province the map added after a
        // save was written must not panic on read.
        let mut state = GameState::new(ScenarioId::ModernDay2016);
        state.set_province_populations(vec![10, 20]);
        assert_eq!(state.province_population(99), 0);

        state.set_province_population(4, 500);
        assert_eq!(state.province_population(4), 500);
        assert_eq!(state.province_population(3), 0);
        assert_eq!(state.world_population(), 530);
    }

    #[test]
    fn saves_written_before_population_existed_still_load() {
        let state = GameState::new(ScenarioId::GrandCampaign1836);
        let json = serde_json::to_string(&state).unwrap();
        assert!(
            !json.contains("province_population"),
            "an empty population table should not be written at all"
        );
        let restored: GameState = serde_json::from_str(&json).unwrap();
        assert!(restored.province_population.is_empty());
    }

    /// A three-technology tree: one root, then two that need it.
    fn sample_tree() -> TechTree {
        let path = std::env::temp_dir().join(format!(
            "moc-state-tech-{}-{:?}.csv",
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

    /// Runs the clock for a number of days.
    ///
    /// A single `update` is capped at [`MAX_DAYS_PER_FRAME`], so anything
    /// longer has to be driven a frame at a time — which is what the app does
    /// too.
    fn run_days(state: &mut GameState, tree: &TechTree, days: u32) {
        state.clock.set_speed(Speed::Speed1); // one day per second
        let mut remaining = days;
        while remaining > 0 {
            let chunk = remaining.min(MAX_DAYS_PER_FRAME);
            let advanced = state.update(f64::from(chunk), tree, &Catalogue::default());
            assert_eq!(advanced, chunk, "the clock did not advance as asked");
            remaining -= chunk;
        }
    }

    fn sample_levels(rows: &str) -> StartingLevels {
        let path = std::env::temp_dir().join(format!(
            "moc-state-levels-{}-{:?}.csv",
            std::process::id(),
            std::thread::current().id()
        ));
        std::fs::write(&path, rows).unwrap();
        let levels = StartingLevels::read(&path).unwrap();
        std::fs::remove_file(&path).unwrap();
        levels
    }

    #[test]
    fn nations_are_seeded_at_different_points_on_the_same_tree() {
        // The whole point of the levels file: one tree, and nations that are
        // not equally far along it.
        let tree = sample_tree();
        let levels = sample_levels(
            "country,tech_1836\n\
             USA,1836\n\
             SOM,1700\n\
             *,1800\n",
        );

        let mut state = GameState::new(ScenarioId::GrandCampaign1836);
        for name in ["USA", "SOM", "FRA"] {
            state.insert_country(Country::new(tag(name), name));
        }
        state.seed_technology(&tree, &levels);

        // The frontier has everything dated 1836 or earlier.
        assert_eq!(state.technology_count(tag("USA")), 2);
        // Somalia predates the whole tree.
        assert_eq!(state.technology_count(tag("SOM")), 0);
        // France is unlisted and takes the default row.
        assert_eq!(state.technology_count(tag("FRA")), 1);

        let steam = tree.by_key("steam").unwrap();
        assert!(state.country(tag("USA")).unwrap().has(steam));
        assert!(!state.country(tag("SOM")).unwrap().has(steam));
    }

    #[test]
    fn a_seeded_nation_starts_researching_and_finishes_on_schedule() {
        let tree = sample_tree();
        let levels = sample_levels("country,tech_1836\n*,1800\n");

        let mut state = GameState::new(ScenarioId::GrandCampaign1836);
        state.insert_country(Country::new(tag("USA"), "USA"));
        state.seed_technology(&tree, &levels);

        // Holding only the root, the earliest thing above it is next.
        let rail = tree.by_key("rail").unwrap();
        let research = state.country(tag("USA")).unwrap().research.clone().unwrap();
        assert_eq!(research.tech, rail);
        assert_eq!(research.days_required, 180);
        assert_eq!(state.technology_count(tag("USA")), 1);

        // A day short of six months it is still not done.
        run_days(&mut state, &tree, 179);
        assert!(!state.country(tag("USA")).unwrap().has(rail));

        // The next day it completes and the nation moves on to the other branch.
        run_days(&mut state, &tree, 1);
        assert!(state.country(tag("USA")).unwrap().has(rail));
        assert_eq!(state.technology_count(tag("USA")), 2);
        assert_eq!(
            state
                .country(tag("USA"))
                .unwrap()
                .research
                .as_ref()
                .unwrap()
                .tech,
            tree.by_key("rifle").unwrap()
        );
    }

    #[test]
    fn research_stops_when_the_tree_is_exhausted() {
        let tree = sample_tree();
        let levels = sample_levels("country,tech_1836\n*,1900\n");

        let mut state = GameState::new(ScenarioId::GrandCampaign1836);
        state.insert_country(Country::new(tag("USA"), "USA"));
        state.seed_technology(&tree, &levels);

        assert_eq!(state.technology_count(tag("USA")), 3);
        assert!(state.country(tag("USA")).unwrap().research.is_none());

        // Running the clock must not panic or invent anything to research.
        run_days(&mut state, &tree, 400);
        assert_eq!(state.technology_count(tag("USA")), 3);
        assert!(state.country(tag("USA")).unwrap().research.is_none());
    }

    #[test]
    fn ticking_with_an_empty_tree_is_harmless() {
        // The tech files are content and can be missing; a campaign must still
        // run rather than refusing to start or panicking each day.
        let mut state = GameState::new(ScenarioId::ModernDay2016);
        state.insert_country(Country::new(tag("USA"), "USA"));
        run_days(&mut state, &TechTree::default(), 10);
        assert_eq!(state.days_elapsed, 10);
        assert_eq!(state.technology_count(tag("USA")), 0);
    }

    #[test]
    fn technology_survives_a_save() {
        let tree = sample_tree();
        let levels = sample_levels("country,tech_1836\n*,1836\n");

        let mut state = GameState::new(ScenarioId::GrandCampaign1836);
        state.insert_country(Country::new(tag("USA"), "USA"));
        state.seed_technology(&tree, &levels);
        run_days(&mut state, &tree, 30);

        let bytes = crate::save::encode("Researching", &state).unwrap();
        let (_, restored) = crate::save::decode(&bytes, std::path::Path::new("test")).unwrap();
        assert_eq!(restored, state);

        let before = state.country(tag("USA")).unwrap();
        let after = restored.country(tag("USA")).unwrap();
        assert_eq!(after.technologies, before.technologies);
        assert_eq!(after.research, before.research);
        assert_eq!(after.research.as_ref().unwrap().days_done, 30);
    }

    #[test]
    fn saves_written_before_technology_existed_still_load() {
        let mut state = GameState::new(ScenarioId::GrandCampaign1836);
        state.insert_country(Country::new(tag("USA"), "USA"));
        let json = serde_json::to_string(&state).unwrap();
        assert!(
            !json.contains("technologies"),
            "an empty technology set should not be written at all"
        );
        let restored: GameState = serde_json::from_str(&json).unwrap();
        assert!(
            restored
                .country(tag("USA"))
                .unwrap()
                .technologies
                .is_empty()
        );
        assert!(restored.country(tag("USA")).unwrap().research.is_none());
    }

    #[test]
    fn player_country_resolves_through_the_tag() {
        let mut state = GameState::new(ScenarioId::ModernDay2016);
        state.insert_country(Country::new(tag("USA"), "United States of America"));
        state.player = Some(tag("USA"));
        assert_eq!(
            state.player_country().map(|c| c.name.as_str()),
            Some("United States of America")
        );

        // A tag with no matching country is not a panic, just no country.
        state.player = Some(tag("XXX"));
        assert!(state.player_country().is_none());
    }
}
