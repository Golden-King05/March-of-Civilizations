//! Building things takes labour, and labour does not travel.
//!
//! Every other good in the game goes into a national market: a wheat field in
//! Kansas feeds Ohio because both are American. Construction labour does not.
//! It pools **per holding** — one country's share of one state — because
//! bricklayers and carts and scaffolding are where they are, and a works yard
//! in Indiana builds nothing in Ohio.
//!
//! Buildings themselves stand in a particular province, not in a holding: a
//! site remembers which province it is for, and the finished building goes up
//! there. Only the *labour* behind it is pooled wider, across every province
//! the holding has, which is why a Public Works anywhere in a state speeds up
//! building everywhere in it.
//!
//! # Where the first one comes from
//!
//! Labour comes from Public Works, and a Public Works is a building, and
//! buildings need labour. That is a deadlock, and the capital is the answer to
//! it: **a capital counts as one Public Works that nobody built.** It does not
//! appear in any list, it cannot be demolished, and it is the entire reason a
//! country can put up its first anything. It gives enough to run one modest
//! site at a time — enough to raise a real Public Works and start compounding.
//!
//! # Why five at once is slower than one after another
//!
//! A holding's labour is a *rate*, and the queue divides it. Five sites share
//! what one would have had to itself, so each crawls at a fifth of the pace and
//! the five together finish in about the time the five would have taken in
//! sequence — but nothing is finished until near the end, and five half-built
//! sheds are worth nothing at all.
//!
//! That is the whole decision the system exists to pose. Build one thing and
//! have it next month, or start five and have nothing for five months and then
//! everything at once. Neither is wrong, and a player who wants both should
//! build more Public Works, which is exactly the compounding the design asks
//! for.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::company::CompanyId;
use crate::economy::{Building, GoodId};
use crate::industry::{Holding, IndustryLedger};

/// Labour a single Public Works produces each week.
///
/// The unit is arbitrary and only its ratio to [`Building`] costs matters: at
/// ten a week, a hundred-GSC field takes ten weeks on the labour of one works,
/// or one week on the labour of ten.
pub const LABOUR_PER_WORKS: f32 = 10.0;

/// What a capital contributes, having never been built.
///
/// Deliberately less than a real Public Works. A capital should be able to
/// raise the first works and a field or two, and should feel like a bottleneck
/// worth escaping rather than a free industry.
pub const CAPITAL_LABOUR: f32 = 6.0;

/// What homesteaders manage on a site in a week, where there is no works and no capital to build with.
pub const HOMESTEAD_LABOUR: f32 = 4.0;

/// How many times the price it costs to have homesteaders raise a building.
pub const HOMESTEAD_PRICE: i64 = 3;

/// How many homesteaders a state needs before they can be hired to build.
pub const HOMESTEAD_BUILDERS: f64 = 50.0;

/// How much work a building costs, per GSC of its price.
///
/// Tying the two together means a cheap thing is quick and an oil derrick is a
/// project, without a second column to keep in step with the first.
pub const WORK_PER_GSC: f32 = 1.0;

/// The share of every state's construction labour that companies may use until a government says otherwise.
pub const COMPANY_SHARE: f32 = 0.5;

/// How much construction labour companies may use: a share of what there is, or so much a week.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum Allotment {
    Share(f32),
    Amount(f32),
}

/// What a government leaves to its companies: for the whole country, and for any state it says otherwise for.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Allocation {
    /// An amount here is for the whole country, shared among the states by what each can build with.
    pub national: Allotment,
    /// The states with a setting of their own, which the national one gives way to.
    #[serde(default)]
    pub states: BTreeMap<u16, Allotment>,
}

impl Default for Allocation {
    fn default() -> Self {
        Allocation {
            national: Allotment::Share(COMPANY_SHARE),
            states: BTreeMap::new(),
        }
    }
}

impl Allocation {
    /// The most of a state's `labour` that companies may use, in a country with `national` labour in all.
    pub fn most(&self, state: u16, labour: f32, national: f32) -> f32 {
        let most = match (self.states.get(&state), self.national) {
            (Some(&Allotment::Share(share)), _) | (None, Allotment::Share(share)) => labour * share,
            (Some(&Allotment::Amount(amount)), _) => amount,
            (None, Allotment::Amount(amount)) => amount * labour / national.max(labour).max(1.0),
        };
        most.clamp(0.0, labour.max(0.0))
    }
}

/// One building under construction.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Site {
    pub building: Building,
    /// The province it is being built in, matching the map's `ProvinceId`.
    pub province: u32,
    /// Work still owed before it stands.
    pub remaining: f32,
    /// What it cost in total, for reporting progress as a fraction.
    pub total: f32,
    /// The building subtype it stands as once finished (what it makes), or none for a building with no subtypes.
    #[serde(default)]
    pub good: Option<GoodId>,
    /// The production methods it is worked with once finished, as mode keys, comma separated (empty is the plain
    /// way). None joins however the others of its subtype here are worked.
    #[serde(default)]
    pub modes: Option<String>,
    /// What it was, for a building being turned into something else; it makes nothing while it is.
    #[serde(default)]
    pub from: Option<Origin>,
    /// Set where this is no new building but a production method being put into a standing one, which goes
    /// on working meanwhile. `modes` are the ways being put in.
    #[serde(default)]
    pub install: Option<Install>,
    /// The materials the whole job takes, drawn a little at a time as the work goes on.
    #[serde(default)]
    pub materials: Vec<(GoodId, f32)>,
    /// The material it was short of last week, if it was.
    #[serde(default)]
    pub waiting: Option<GoodId>,
    /// Raised by homesteaders where nobody else can build: they work at their own slow pace.
    #[serde(default)]
    pub homestead: bool,
    /// The company putting it up and paying for it; none for the state's own.
    #[serde(default)]
    pub company: Option<CompanyId>,
}

/// A method being put into a standing building set to `good`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Install {
    /// How the building it was ordered for was worked then.
    pub from: String,
    /// Ways it gives up for the new ones: the others of the same choices.
    pub replaces: String,
}

/// What a building being switched to another subtype was before.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Origin {
    pub building: Building,
    /// What it made; none if it was standing idle.
    pub good: Option<GoodId>,
    pub modes: String,
}

impl Site {
    /// A site taking `work` labour, to stand as a `building` of subtype `good`.
    pub fn new(province: u32, building: Building, work: f32, good: Option<GoodId>) -> Self {
        let work = work.max(1.0);
        Site {
            building,
            province,
            remaining: work,
            total: work,
            good,
            modes: None,
            from: None,
            install: None,
            materials: Vec::new(),
            waiting: None,
            homestead: false,
            company: None,
        }
    }

    /// The materials a week's `work` on this site uses up.
    fn materials_for(&self, work: f32) -> impl Iterator<Item = (GoodId, f32)> + '_ {
        let part = work.min(self.remaining).max(0.0) / self.total.max(1.0);
        self.materials
            .iter()
            .map(move |&(good, amount)| (good, amount * part))
    }

    /// Whether a building stands at the end of this that does not stand now.
    pub fn adds_a_building(&self) -> bool {
        self.install.is_none()
    }

    /// How far along, from zero to one.
    pub fn progress(&self) -> f32 {
        if self.total <= 0.0 {
            return 1.0;
        }
        (1.0 - self.remaining / self.total).clamp(0.0, 1.0)
    }
}

/// Everything under construction, everywhere.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ConstructionLedger {
    #[serde(with = "crate::serde_pairs")]
    sites: BTreeMap<Holding, Vec<Site>>,
    /// The holdings with work laid out on them since it was last checked against their buildings.
    #[serde(skip)]
    touched: crate::touched::Touched<Holding>,
}

/// What one holding finished this week.
#[derive(Debug, Clone, PartialEq)]
pub struct Completed {
    pub holding: Holding,
    pub province: u32,
    pub building: Building,
    pub good: Option<GoodId>,
    pub modes: Option<String>,
    pub install: Option<Install>,
    /// Whose it is, if a company built it.
    pub company: Option<CompanyId>,
}

impl ConstructionLedger {
    pub fn is_empty(&self) -> bool {
        self.sites.values().all(Vec::is_empty)
    }

    /// What is under way in one holding.
    pub fn sites(&self, holding: Holding) -> &[Site] {
        self.sites.get(&holding).map_or(&[], Vec::as_slice)
    }

    /// Puts a building on the books. It stands when the work is done.
    pub fn begin(&mut self, holding: Holding, province: u32, building: Building, cost: f32) {
        self.lay(
            holding,
            Site::new(province, building, cost * WORK_PER_GSC, None),
        );
    }

    /// Lays out a site with the building subtype it will stand as, or a switch of subtype.
    pub fn lay(&mut self, holding: Holding, site: Site) {
        self.touched.add(holding);
        self.sites.entry(holding).or_default().push(site);
    }

    /// The holdings with work laid out since this was last asked, or `None` if any may have.
    pub(crate) fn take_touched(&mut self) -> Option<std::collections::BTreeSet<Holding>> {
        self.touched.take()
    }

    /// Every holding with anything under way.
    pub fn holdings(&self) -> Vec<Holding> {
        self.sites
            .iter()
            .filter(|(_, sites)| !sites.is_empty())
            .map(|(holding, _)| *holding)
            .collect()
    }

    /// Takes off the books every site of a holding that `drop` picks, and hands them back.
    pub fn take_where(
        &mut self,
        holding: Holding,
        mut drop: impl FnMut(&Site) -> bool,
    ) -> Vec<Site> {
        let Some(sites) = self.sites.get_mut(&holding) else {
            return Vec::new();
        };
        let mut taken = Vec::new();
        sites.retain(|site| {
            let gone = drop(site);
            if gone {
                taken.push(site.clone());
            }
            !gone
        });
        taken
    }

    /// Abandons the state's most recently started site of a kind in a province, if
    /// there is one. A company's own works are not the state's to call off.
    ///
    /// Work already done is lost, which is the honest outcome: a half-dug
    /// foundation is not worth anything to anybody.
    pub fn cancel(&mut self, holding: Holding, province: u32, building: Building) -> bool {
        let Some(sites) = self.sites.get_mut(&holding) else {
            return false;
        };
        match sites.iter().rposition(|site| {
            site.building == building && site.province == province && site.company.is_none()
        }) {
            Some(index) => {
                sites.remove(index);
                true
            }
            None => false,
        }
    }

    /// The materials the sites would use this week at full supply, by holding. This is what construction asks
    /// the market for. `labour` and `companies` are as in [`ConstructionLedger::tick_week`].
    pub fn demand(
        &self,
        mut labour: impl FnMut(Holding) -> f32,
        mut companies: impl FnMut(Holding, f32) -> f32,
    ) -> Vec<(Holding, GoodId, f32)> {
        let mut wanted = Vec::new();
        for (holding, sites) in &self.sites {
            let available = labour(*holding);
            let shares = Shares::of(sites, available, companies(*holding, available));
            for site in sites {
                wanted.extend(
                    site.materials_for(shares.work(site))
                        .filter(|(_, amount)| *amount > 0.0)
                        .map(|(good, amount)| (*holding, good, amount)),
                );
            }
        }
        wanted
    }

    /// Advances every site by one week and reports what finished.
    ///
    /// `labour` answers how much a holding has to spend, and `companies` how much of that the companies' sites may
    /// take between them. The state's sites share what theirs leave. Within each, a site gets the labour divided by
    /// the number of sites, which is the whole of the compounding rule: one site gets everything, five get a fifth
    /// each.
    ///
    /// `supplied` answers how much of what a holding's market wanted of a good it got, from none to all of it. A
    /// site that takes materials goes no faster than the scarcest of them arrives.
    pub fn tick_week(
        &mut self,
        mut labour: impl FnMut(Holding) -> f32,
        mut companies: impl FnMut(Holding, f32) -> f32,
        mut supplied: impl FnMut(Holding, GoodId) -> f32,
    ) -> Vec<Completed> {
        let mut finished = Vec::new();
        for (holding, sites) in &mut self.sites {
            if sites.is_empty() {
                continue;
            }
            let available = labour(*holding);
            // With nothing to build with, a holding whose capital was taken and whose works were levelled stops
            // dead, which is right: only homesteaders' sites go on.
            let shares = Shares::of(sites, available, companies(*holding, available));
            for site in sites.iter_mut() {
                let work = shares.work(site);
                let mut fill = 1.0_f32;
                site.waiting = None;
                for &(good, _) in &site.materials {
                    let got = supplied(*holding, good).clamp(0.0, 1.0);
                    if got < fill {
                        fill = got;
                        site.waiting = Some(good);
                    }
                }
                site.remaining -= work * fill;
            }
            sites.retain(|site| {
                if site.remaining <= 0.0 {
                    finished.push(Completed {
                        holding: *holding,
                        province: site.province,
                        building: site.building,
                        good: site.good,
                        modes: site.modes.clone(),
                        install: site.install.clone(),
                        company: site.company,
                    });
                    false
                } else {
                    true
                }
            });
        }
        self.sites.retain(|_, sites| !sites.is_empty());
        finished
    }

    /// Hands every site in one holding to a new owner.
    ///
    /// Used when territory changes hands: a half-built dock does not vanish
    /// because the flag over it changed, though whoever inherits it may find
    /// they have no labour to finish it with.
    pub fn transfer(&mut self, from: Holding, to: Holding) {
        let Some(moving) = self.sites.remove(&from) else {
            return;
        };
        self.touched.add(to);
        self.sites.entry(to).or_default().extend(moving);
    }
}

/// What each site of one holding gets in a week.
struct Shares {
    available: f32,
    state: f32,
    company: f32,
}

impl Shares {
    /// The companies' sites take at most `most` of the `available` labour between them, and nothing is set aside
    /// for them when they have none; the state's sites share the rest.
    fn of(sites: &[Site], available: f32, most: f32) -> Shares {
        let companies = sites.iter().filter(|site| site.company.is_some()).count();
        let states = sites.len() - companies;
        let theirs = if companies > 0 {
            most.clamp(0.0, available.max(0.0))
        } else {
            0.0
        };
        Shares {
            available,
            state: (available - theirs).max(0.0) / states.max(1) as f32,
            company: theirs / companies.max(1) as f32,
        }
    }

    /// Where there is no labour at all, only homesteaders' sites move, at [`HOMESTEAD_LABOUR`].
    fn work(&self, site: &Site) -> f32 {
        if site.company.is_some() {
            self.company
        } else if self.available <= 0.0 && site.homestead {
            HOMESTEAD_LABOUR
        } else {
            self.state
        }
    }
}

/// The share of its bill of materials a standing building uses up in a week on repairs: a unit of steel about once a
/// year for a skyscraper, a plank now and then for a house.
pub const UPKEEP_SHARE: f32 = 0.001;

/// The materials a country's standing buildings want for repairs in a week. A repair that goes short does a building
/// no harm yet; what it does is keep the makers of materials in business when nothing new is going up.
pub fn upkeep_demand(
    operations: &[crate::market::Operation],
    catalogue: &crate::economy::Catalogue,
) -> BTreeMap<GoodId, f32> {
    let mut wanted = BTreeMap::new();
    for operation in operations {
        for &(good, amount) in catalogue.materials(operation.building, Some(operation.product)) {
            *wanted.entry(good).or_default() += amount * operation.count as f32 * UPKEEP_SHARE;
        }
    }
    wanted
}

/// How much construction labour one holding commands in a week.
///
/// The capital's contribution is the load-bearing part: without it a country
/// with no Public Works could never build one, because building one needs
/// labour and labour comes from the ones you have.
pub fn labour(industry: &IndustryLedger, holding: Holding, has_capital: bool) -> f32 {
    let built = industry.works(holding) as f32 * LABOUR_PER_WORKS;
    if has_capital {
        built + CAPITAL_LABOUR
    } else {
        built
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::country::CountryTag;

    fn holding(owner: &str) -> Holding {
        Holding {
            state: 7,
            owner: CountryTag::new(owner).unwrap(),
        }
    }

    /// Runs weeks at a fixed labour rate until everything is finished.
    fn weeks_to_finish(ledger: &mut ConstructionLedger, rate: f32, cap: u32) -> u32 {
        for week in 1..=cap {
            ledger.tick_week(|_| rate, |_, _| 0.0, |_, _| 1.0);
            if ledger.is_empty() {
                return week;
            }
        }
        cap + 1
    }

    #[test]
    fn a_site_finishes_once_the_work_is_done() {
        let mut ledger = ConstructionLedger::default();
        let usa = holding("USA");
        ledger.begin(usa, 1, Building::Field, 100.0);
        assert_eq!(ledger.sites(usa).len(), 1);

        // Ten a week against a hundred of work.
        let weeks = weeks_to_finish(&mut ledger, 10.0, 50);
        assert_eq!(weeks, 10);
        assert!(ledger.is_empty());
    }

    #[test]
    fn five_at_once_each_crawl_and_one_alone_flies() {
        // The design's own case, and the whole point of the queue.
        let usa = holding("USA");

        let mut alone = ConstructionLedger::default();
        alone.begin(usa, 1, Building::Field, 100.0);
        let solo = weeks_to_finish(&mut alone, 10.0, 200);

        let mut together = ConstructionLedger::default();
        for _ in 0..5 {
            together.begin(usa, 1, Building::Field, 100.0);
        }
        // Nothing at all is standing while the five share the labour.
        together.tick_week(|_| 10.0, |_, _| 0.0, |_, _| 1.0);
        assert_eq!(together.sites(usa).len(), 5, "none of them finished yet");
        let five = weeks_to_finish(&mut together, 10.0, 200);

        assert!(
            five > solo * 4,
            "one alone took {solo} weeks; five together should take about five \
             times that each, not {five}"
        );
    }

    #[test]
    fn more_public_works_build_faster() {
        // The compounding. Doubling the labour halves the wait.
        let usa = holding("USA");
        let mut slow = ConstructionLedger::default();
        slow.begin(usa, 1, Building::Mineshaft, 750.0);
        let with_one = weeks_to_finish(&mut slow, LABOUR_PER_WORKS, 500);

        let mut fast = ConstructionLedger::default();
        fast.begin(usa, 1, Building::Mineshaft, 750.0);
        let with_four = weeks_to_finish(&mut fast, LABOUR_PER_WORKS * 4.0, 500);

        assert!(
            with_four * 4 <= with_one + 4,
            "four works should be about four times as quick: {with_one} then {with_four}"
        );
    }

    #[test]
    fn a_capital_alone_can_raise_the_first_public_works() {
        // The bootstrap, and the reason capitals exist at all. A country with
        // nothing built has exactly one source of labour, and it has to be
        // enough to escape with.
        let industry = crate::industry::IndustryLedger::default();
        let usa = holding("USA");
        let rate = labour(&industry, usa, true);
        assert!(rate > 0.0, "a capital has to be able to start something");

        let mut ledger = ConstructionLedger::default();
        // Public works cost 300 in the shipped price list; use that shape.
        ledger.begin(usa, 1, Building::PublicWorks, 300.0);
        let weeks = weeks_to_finish(&mut ledger, rate, 300);
        assert!(weeks < 104, "and to finish inside two years, not {weeks}");
    }

    #[test]
    fn a_holding_with_no_capital_and_no_works_builds_nothing() {
        let industry = crate::industry::IndustryLedger::default();
        let usa = holding("USA");
        assert_eq!(labour(&industry, usa, false), 0.0);

        let mut ledger = ConstructionLedger::default();
        ledger.begin(usa, 1, Building::Field, 100.0);
        for _ in 0..50 {
            ledger.tick_week(|_| 0.0, |_, _| 0.0, |_, _| 1.0);
        }
        assert_eq!(
            ledger.sites(usa).len(),
            1,
            "the site should still be sitting there, untouched"
        );
    }

    #[test]
    fn labour_does_not_leave_the_state_it_is_in() {
        // The rule that makes construction different from every other good.
        let mut industry = crate::industry::IndustryLedger::default();
        let usa = CountryTag::new("USA").unwrap();
        let indiana = Holding {
            state: 1,
            owner: usa,
        };
        let ohio = Holding {
            state: 2,
            owner: usa,
        };
        industry.place(
            crate::industry::Plot {
                state: 1,
                province: 10,
                owner: usa,
            },
            Building::PublicWorks,
            3,
        );
        assert_eq!(labour(&industry, indiana, false), 3.0 * LABOUR_PER_WORKS);
        assert_eq!(labour(&industry, ohio, false), 0.0);
    }

    #[test]
    fn works_in_any_province_of_a_holding_add_to_its_labour() {
        // Labour pools by state, not by province: a works in one province of
        // Indiana speeds up building in every other province of Indiana.
        let mut industry = crate::industry::IndustryLedger::default();
        let usa = CountryTag::new("USA").unwrap();
        let indiana = Holding {
            state: 1,
            owner: usa,
        };
        for province in [10, 11] {
            industry.place(
                crate::industry::Plot {
                    state: 1,
                    province,
                    owner: usa,
                },
                Building::PublicWorks,
                1,
            );
        }
        assert_eq!(labour(&industry, indiana, false), 2.0 * LABOUR_PER_WORKS);
    }

    #[test]
    fn a_finished_site_reports_which_province_it_was_for() {
        let mut ledger = ConstructionLedger::default();
        let usa = holding("USA");
        ledger.begin(usa, 42, Building::Field, 10.0);
        let done = ledger.tick_week(|_| 100.0, |_, _| 0.0, |_, _| 1.0);
        assert_eq!(done.len(), 1);
        assert_eq!(done[0].province, 42);
        assert_eq!(done[0].holding, usa);
    }

    #[test]
    fn cancelling_a_site_loses_the_work_and_the_site() {
        let mut ledger = ConstructionLedger::default();
        let usa = holding("USA");
        ledger.begin(usa, 1, Building::Field, 100.0);
        ledger.tick_week(|_| 50.0, |_, _| 0.0, |_, _| 1.0);
        assert!(ledger.sites(usa)[0].progress() > 0.0);
        assert!(ledger.cancel(usa, 1, Building::Field));
        assert!(ledger.is_empty());
        assert!(
            !ledger.cancel(usa, 1, Building::Field),
            "nothing left to cancel"
        );
    }

    #[test]
    fn a_site_goes_no_faster_than_its_scarcest_material_arrives() {
        let usa = holding("USA");
        let mut ledger = ConstructionLedger::default();
        let mut site = Site::new(1, Building::Sawmill, 100.0, None);
        site.materials = vec![(GoodId(1), 4.0), (GoodId(2), 8.0)];
        ledger.lay(usa, site);
        // A tenth of the work a week wants a tenth of the bill.
        let wanted = ledger.demand(|_| 10.0, |_, _| 0.0);
        assert_eq!(wanted.len(), 2);
        assert!((wanted[1].2 - 0.8).abs() < 1e-5, "{wanted:?}");
        // All of one and half of the other: half the pace.
        ledger.tick_week(
            |_| 10.0,
            |_, _| 0.0,
            |_, good| if good == GoodId(2) { 0.5 } else { 1.0 },
        );
        let site = &ledger.sites(usa)[0];
        assert!((site.remaining - 95.0).abs() < 1e-4, "{}", site.remaining);
        assert_eq!(site.waiting, Some(GoodId(2)));
        // None at all: nothing moves.
        ledger.tick_week(|_| 10.0, |_, _| 0.0, |_, _| 0.0);
        assert!((ledger.sites(usa)[0].remaining - 95.0).abs() < 1e-4);
    }

    #[test]
    fn homesteaders_build_slowly_where_nobody_else_can() {
        let usa = holding("USA");
        let mut ledger = ConstructionLedger::default();
        let mut site = Site::new(1, Building::PublicWorks, 40.0, None);
        site.homestead = true;
        ledger.lay(usa, site);
        for _ in 0..9 {
            assert!(ledger.tick_week(|_| 0.0, |_, _| 0.0, |_, _| 1.0).is_empty());
        }
        assert_eq!(ledger.tick_week(|_| 0.0, |_, _| 0.0, |_, _| 1.0).len(), 1);
    }

    #[test]
    fn progress_reads_as_a_fraction() {
        let mut ledger = ConstructionLedger::default();
        let usa = holding("USA");
        ledger.begin(usa, 1, Building::Field, 100.0);
        assert_eq!(ledger.sites(usa)[0].progress(), 0.0);
        ledger.tick_week(|_| 25.0, |_, _| 0.0, |_, _| 1.0);
        assert!((ledger.sites(usa)[0].progress() - 0.25).abs() < 0.01);
    }

    #[test]
    fn companies_build_with_their_allotment_and_the_state_with_the_rest() {
        let mut ledger = ConstructionLedger::default();
        let usa = holding("USA");
        ledger.begin(usa, 1, Building::Field, 100.0);
        let mut theirs = Site::new(1, Building::Field, 100.0, None);
        theirs.company = Some(7);
        ledger.lay(usa, theirs);
        // A quarter of ten labour is the companies'.
        ledger.tick_week(|_| 10.0, |_, _| 2.5, |_, _| 1.0);
        let left: Vec<f32> = ledger
            .sites(usa)
            .iter()
            .map(|site| site.remaining)
            .collect();
        assert_eq!(left, [92.5, 97.5]);
        // With no company at work nothing is kept back from the state.
        ledger.cancel(usa, 1, Building::Field);
        assert_eq!(
            ledger.sites(usa).len(),
            1,
            "a company's site is not the state's to cancel"
        );
        assert_eq!(ledger.sites(usa)[0].company, Some(7));
    }

    #[test]
    fn a_state_with_a_setting_of_its_own_ignores_the_national_one() {
        let mut allocation = Allocation::default();
        assert_eq!(allocation.most(3, 20.0, 100.0), 10.0);
        allocation.national = Allotment::Amount(30.0);
        assert_eq!(
            allocation.most(3, 20.0, 100.0),
            6.0,
            "a fifth of the labour, a fifth of the amount"
        );
        allocation.states.insert(3, Allotment::Share(0.0));
        assert_eq!(allocation.most(3, 20.0, 100.0), 0.0);
        allocation.states.insert(3, Allotment::Amount(500.0));
        assert_eq!(
            allocation.most(3, 20.0, 100.0),
            20.0,
            "no more than there is"
        );
    }
}
