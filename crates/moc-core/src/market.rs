//! One market per country, resolved once a week.
//!
//! Everything a country's buildings make goes into that country's market, and
//! everything its buildings and its people want comes out of it. Nothing is
//! stockpiled: a week's production meets a week's demand, and what does not
//! balance shows up as a price rather than as a warehouse.
//!
//! # The pulse
//!
//! The whole system is one function, [`Market::resolve`], run every seventh
//! day. In order:
//!
//! 1. **Decide what runs**, at *last* week's prices. A building covers its
//!    input bill and its upkeep or it does not run at all.
//! 2. **Sum supply and demand.** Running buildings add their outputs to supply
//!    and their inputs to demand; the population adds its needs to demand.
//! 3. **Move prices** toward whatever would have balanced the week.
//!
//! Using last week's prices in step 1 is what stops the whole thing chasing its
//! own tail. Profitability depends on prices, prices depend on what ran, and
//! what ran depends on profitability — so the loop has to be cut somewhere, and
//! cutting it at "the prices everyone could actually see on Monday" is both
//! stable and the honest answer. It also means a shortage takes a week to be
//! felt, which is right for a world of carts and ledgers.
//!
//! # Why weekly
//!
//! A day is too fine to be worth simulating and too expensive to run over two
//! hundred countries for a century. A week is coarse enough to be cheap and
//! fine enough that a player watching a price move sees it move. Prices are
//! also eased toward their target rather than snapped to it, so what the player
//! sees between pulses is a line rather than a staircase.
//!
//! # Nothing is worth anything until it is traded
//!
//! There is no price list in this game. A good is worth **zero** until some
//! market either produces it or wants it, and after that it is worth whatever
//! scarcity says: demand against supply, and nothing else. A hundred olives in
//! a country that has no use for them are nearly free; the same hundred where
//! people live on them are dear. Neither figure is written down anywhere.
//!
//! The one asserted number is [`EQUILIBRIUM_PRICE`], what a unit is worth when
//! exactly as much was wanted as was made. It is a unit of account rather than
//! a claim about any good — a building-week of work, priced at ten — so at
//! equal scarcity a week of silkworms and a week of wheat come out the same,
//! which is the honest consequence of both having cost one building one week.
//! Silk gets dear anyway, because almost nowhere can raise silkworms and
//! everywhere can grow wheat.
//!
//! This is what makes the input/output question answer itself. A press turns
//! five olives into one oil; whether that is worth doing is not a fact about
//! olives, it is a fact about the country the press stands in, and it changes
//! from week to week. Nobody has to check that oil is priced above olives,
//! because nobody sets either price — an unprofitable press simply stops, and
//! in stopping it stops bidding for olives, which lets them come back down.
//!
//! It also removes a whole class of content bug. Olive oil once shipped priced
//! below the olives it takes to press, which made the building unbuildable in
//! every campaign ever played. A market finds that out in a week.
//!
//! # Prices are measured, money is counted
//!
//! [`crate::money::Money`] is a whole number of GSC, because a treasury is
//! counted. A *price* is not: a unit of wheat is worth about two GSC and a unit
//! of potatoes about one, and rounding those to integers would throw away the
//! entire signal the market runs on. So prices are `f32` here, and only totals
//! — what a country actually pays — become Money.

use serde::{Deserialize, Serialize};

use crate::economy::{Building, Catalogue, GoodId};

/// Days between pulses.
pub const PULSE_DAYS: u64 = 7;

/// What a unit is worth when exactly as much is wanted as was made.
///
/// The one number in the whole market that is asserted rather than discovered,
/// and it is a unit of account rather than a claim about any particular good: a
/// building-week of work, priced at ten. Everything else is measured against it
/// by scarcity, so at equal scarcity a week of silkworms and a week of wheat
/// come out at the same price — which is the honest consequence of both having
/// cost one building a week.
///
/// Silk gets dear anyway, because almost nowhere can raise silkworms and
/// everywhere can grow wheat. That is the model working rather than a number
/// somebody typed.
pub const EQUILIBRIUM_PRICE: f32 = 10.0;

/// How far scarcity may push a price, as a multiple of equilibrium.
///
/// A good nobody wants is nearly free and a good nobody supplies is dear, but
/// neither runs away: an unbounded ratio divides by zero the first time a
/// harvest fails. A hundredfold spread between the cheapest and dearest thing
/// in the world is wide enough for anything this game needs to say.
pub const MAX_SCARCITY: f32 = 10.0;
pub const MIN_SCARCITY: f32 = 0.1;

/// How much of the way to the target a price moves in one week.
///
/// Not all of it, deliberately. Snapping to the balance point makes every price
/// a square wave and every marginal building flicker on and off week by week.
/// A quarter of the gap is roughly a month to settle, which reads as a trend.
const ADJUSTMENT: f32 = 0.25;

/// What one week did to one good.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct Quote {
    /// Units produced last week.
    pub supply: f32,
    /// Units wanted last week, by buildings and people together.
    pub demand: f32,
    /// GSC per unit, now. **Zero means never traded**, not free: a good that
    /// nobody has yet made or wanted has no price, because a price is something
    /// a market does rather than something a good has.
    pub price: f32,
}

impl Quote {
    /// Whether this good has a price at all.
    ///
    /// False until the first week in which somebody either made it or wanted
    /// it. Until then it is not cheap — it is simply outside the economy.
    pub fn traded(&self) -> bool {
        self.price > 0.0
    }

    /// How far short the week fell, as a fraction of what was wanted.
    ///
    /// Zero when everything asked for was there. This is the number a player
    /// actually wants to see: "we are eighteen percent short of food" says
    /// something that two raw tonnages do not.
    pub fn shortfall(&self) -> f32 {
        if self.demand <= 0.0 {
            return 0.0;
        }
        ((self.demand - self.supply) / self.demand).clamp(0.0, 1.0)
    }
}

/// A building that could not pay for its inputs, and so did not run.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Idled {
    pub building: Building,
    /// What it was set to produce.
    pub product: GoodId,
    pub count: u32,
}

/// One country's market.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Market {
    /// Indexed by [`GoodId`]. Grown to fit the catalogue on first use, so a
    /// save made before a good was added still loads.
    quotes: Vec<Quote>,
    /// What stood idle last week for want of affordable inputs. Kept so the
    /// player can be told *why* nothing came out, which is the difference
    /// between a market screen and a spreadsheet.
    idle: Vec<Idled>,
    /// Weeks resolved. Zero means the market has never run and every figure in
    /// it is a starting price rather than an observation.
    pulses: u64,
}

/// What one specialised group of buildings would do in a week.
///
/// Assembled by the caller, which is the only part of the game that knows who
/// owns what. Keeping it out of [`Market`] means the market can be tested
/// against a handful of hand-written lines rather than against a world map.
#[derive(Debug, Clone, PartialEq)]
pub struct Operation {
    pub building: Building,
    /// The good the building is specialised to.
    pub product: GoodId,
    pub count: u32,
    /// Everything it makes in a week, already multiplied out.
    pub outputs: Vec<(GoodId, f32)>,
    /// Everything it consumes in a week, already multiplied out. Empty for
    /// anything that takes its material out of the ground.
    pub inputs: Vec<(GoodId, f32)>,
    /// What running it costs in GSC per week, whatever the goods cost.
    pub overhead: f32,
}

impl Market {
    pub fn pulses(&self) -> u64 {
        self.pulses
    }

    pub fn has_run(&self) -> bool {
        self.pulses > 0
    }

    /// What a good is worth here, and how the week went for it.
    ///
    /// All zeroes for anything this market has never touched, which is an
    /// honest answer rather than a missing one: the good exists, and here it is
    /// worth nothing to anybody.
    pub fn quote(&self, good: GoodId) -> Quote {
        self.quotes.get(good.index()).copied().unwrap_or_default()
    }

    /// What stood idle last week, and why there is nothing to show for it.
    pub fn idle(&self) -> &[Idled] {
        &self.idle
    }

    /// Runs one week.
    ///
    /// `population` is the country's people, who want things whether or not
    /// anybody is producing them.
    pub fn resolve(&mut self, operations: &[Operation], population: u64, catalogue: &Catalogue) {
        self.fit(catalogue);
        self.idle.clear();

        // --- 1. What can afford to run, at the prices everyone could see ----
        let price = |good: GoodId| -> f32 {
            self.quotes
                .get(good.index())
                .map(|quote| quote.price)
                .unwrap_or(1.0)
        };
        let mut running: Vec<&Operation> = Vec::with_capacity(operations.len());
        for operation in operations {
            if operation.count == 0 {
                continue;
            }
            let revenue: f32 = operation
                .outputs
                .iter()
                .map(|(good, amount)| amount * price(*good))
                .sum();
            let bill: f32 = operation
                .inputs
                .iter()
                .map(|(good, amount)| amount * price(*good))
                .sum::<f32>()
                + operation.overhead;
            // A building whose product has never been sold anywhere runs on
            // spec. Nothing has a price until it is traded, so demanding a
            // profit before the first week would deadlock the whole economy —
            // no price, so no profit, so nothing runs, so no price. Somebody
            // has to take the first olives to market and find out.
            let untried = operation
                .outputs
                .iter()
                .any(|(good, _)| price(*good) <= 0.0);
            // Strictly greater otherwise: a building that exactly breaks even
            // is not worth the trouble, and this keeps a zero-output operation
            // out.
            if untried || revenue > bill {
                running.push(operation);
            } else {
                self.idle.push(Idled {
                    building: operation.building,
                    product: operation.product,
                    count: operation.count,
                });
            }
        }

        // --- 2. Supply and demand -------------------------------------------
        for quote in &mut self.quotes {
            quote.supply = 0.0;
            quote.demand = 0.0;
        }
        for operation in &running {
            for (good, amount) in &operation.outputs {
                if let Some(quote) = self.quotes.get_mut(good.index()) {
                    quote.supply += amount;
                }
            }
            for (good, amount) in &operation.inputs {
                if let Some(quote) = self.quotes.get_mut(good.index()) {
                    quote.demand += amount;
                }
            }
        }
        self.add_population_demand(population, catalogue);

        // --- 3. Prices --------------------------------------------------------
        // Scarcity, and nothing else. What a good is worth is how much of it
        // was wanted against how much of it there was — so a hundred olives
        // nobody wants are nearly free, and the same hundred in a country that
        // lives on them are dear. Neither figure is written down anywhere.
        for quote in self.quotes.iter_mut() {
            let (supply, demand) = (quote.supply, quote.demand);
            if supply <= 0.0 && demand <= 0.0 {
                // No trade at all. A good nobody has ever touched keeps its
                // zero, and one that has merely gone quiet keeps its last known
                // price: an idle week is not evidence about value.
                continue;
            }
            let scarcity = if supply <= 0.0 {
                // Wanted, and unavailable at any quantity. The ceiling does the
                // work that a division by zero cannot.
                MAX_SCARCITY
            } else {
                (demand / supply).clamp(MIN_SCARCITY, MAX_SCARCITY)
            };
            let target = EQUILIBRIUM_PRICE * scarcity;
            quote.price = if quote.price <= 0.0 {
                // The first market for a good sets its price outright. Easing
                // up from nothing would spend a year pretending a scarce thing
                // was cheap.
                target
            } else {
                quote.price + (target - quote.price) * ADJUSTMENT
            };
        }
        self.pulses += 1;
    }

    /// Adds what the population wants, spread across each need by price.
    ///
    /// The substitution rule, and the only place it lives: within one need,
    /// demand splits in inverse proportion to price, so the cheapest acceptable
    /// good takes the largest share. When one good's price runs away the demand
    /// moves off it rather than following it up, which is what a household
    /// actually does — and a need with only one good in it has nowhere to go,
    /// which is what a monoculture actually suffers.
    fn add_population_demand(&mut self, population: u64, catalogue: &Catalogue) {
        if population == 0 {
            return;
        }
        for need in catalogue.needs() {
            let wanted = need.per_capita * population as f32;
            if wanted <= 0.0 {
                continue;
            }
            // Weight each good by the reciprocal of its price. Cheap things are
            // bought in quantity; dear things are bought when there is nothing
            // else. The floor keeps a near-zero price from taking the whole
            // need and dividing by almost nothing.
            let weights: Vec<f32> = need
                .goods
                .iter()
                .map(|good| {
                    let price = self
                        .quotes
                        .get(good.index())
                        .map(|quote| quote.price)
                        .unwrap_or(0.0);
                    // A good with no price yet is not free, it is unknown, and
                    // weighting it as free would pile the entire need onto
                    // whatever nobody has traded — every good at once, in the
                    // first week of every campaign. An unknown thing is assumed
                    // to cost about what things cost.
                    let price = if price > 0.0 {
                        price
                    } else {
                        EQUILIBRIUM_PRICE
                    };
                    1.0 / price
                })
                .collect();
            let total: f32 = weights.iter().sum();
            if total <= 0.0 {
                continue;
            }
            for (good, weight) in need.goods.iter().zip(&weights) {
                if let Some(quote) = self.quotes.get_mut(good.index()) {
                    quote.demand += wanted * (weight / total);
                }
            }
        }
    }

    /// Grows the table to the catalogue.
    ///
    /// A good added since the save was written starts at zero like everything
    /// else, which is exactly right: nobody has traded it here either.
    fn fit(&mut self, catalogue: &Catalogue) {
        if self.quotes.len() < catalogue.len() {
            self.quotes.resize(catalogue.len(), Quote::default());
        }
    }
}

/// Builds the week's work for one country from what it has standing.
///
/// This is the join between the ledger, which knows what is built and what it
/// is set to, and the catalogue, which knows what that means. Buildings of the
/// same kind and specialisation are summed across the whole country, because
/// the market is national: a wheat field in Kansas and one in Ohio are the same
/// line on the same ledger.
pub fn operations(
    industry: &crate::industry::IndustryLedger,
    owner: crate::country::CountryTag,
    catalogue: &Catalogue,
) -> Vec<Operation> {
    /// A week's output from one building, before yields and outputs are
    /// applied. One unit a week keeps the arithmetic legible; everything else
    /// in the economy is a multiple of it.
    const PER_BUILDING: f32 = 1.0;
    /// Upkeep is quoted per year, and a week is a fifty-second of one.
    const WEEKS_PER_YEAR: f32 = 52.0;

    let mut operations = Vec::new();
    for (holding, building, product, count) in industry.specialised() {
        if holding.owner != owner || count == 0 {
            continue;
        }
        let Some(good) = catalogue.get(product) else {
            continue;
        };
        let Some(yield_fraction) = good.yield_from(building) else {
            continue;
        };
        let scale = PER_BUILDING * yield_fraction * count as f32;

        let outputs = catalogue
            .outputs_of(product, building)
            .into_iter()
            .map(|output| (output.good, output.amount * scale))
            .collect();
        let inputs = match catalogue.recipe_for(building, product) {
            // A recipe says how much output comes off a unit of input, so the
            // input needed for this much output is the other way up.
            Some(recipe) => vec![(recipe.input, scale / recipe.per_unit.max(0.001))],
            None => Vec::new(),
        };
        let overhead = catalogue.upkeep(building).0 as f32 * count as f32 / WEEKS_PER_YEAR;

        operations.push(Operation {
            building,
            product,
            count,
            outputs,
            inputs,
            overhead,
        });
    }
    operations
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::economy::GoodId;

    /// A two-good catalogue: olives, and the oil pressed from them.
    fn catalogue() -> Catalogue {
        let directory = std::env::temp_dir().join(format!(
            "moc-market-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        let economy = directory.join(crate::economy::ECONOMY_DIRECTORY);
        let _ = std::fs::remove_dir_all(&directory);
        std::fs::create_dir_all(&economy).unwrap();
        std::fs::write(
            economy.join(crate::economy::GOODS_FILE),
            "key,name,category,description,from_year,until_year\n\
             olives,Olives,oil_crop,Fruit\n\
             olive_oil,Olive Oil,oil,Pressed\n\
             meat,Meat,product,Food\n\
             cattle,Cattle,livestock,Herd\n",
        )
        .unwrap();
        std::fs::write(
            economy.join(crate::economy::EXTRACTION_FILE),
            "good,building,yield,requires\nolives,field,1.0,\ncattle,pasture,1.0,\n",
        )
        .unwrap();
        let mut prices = String::from("building,cost,upkeep,requires\n");
        for building in Building::ALL {
            prices.push_str(&format!("{},100,52,\n", building.key()));
        }
        std::fs::write(economy.join(crate::economy::BUILDINGS_FILE), prices).unwrap();
        std::fs::write(
            economy.join(crate::economy::RECIPES_FILE),
            "building,output,input,per_unit,requires\noil_press,olive_oil,olives,0.2,\n",
        )
        .unwrap();
        std::fs::write(
            economy.join(crate::economy::OUTPUTS_FILE),
            "source,building,good,amount\ncattle,,meat,1.0\n",
        )
        .unwrap();
        std::fs::write(
            economy.join(crate::economy::NEEDS_FILE),
            "need,per_capita,goods\nfood,0.001,meat olives\n",
        )
        .unwrap();
        let catalogue = Catalogue::load(&directory).unwrap();
        let _ = std::fs::remove_dir_all(&directory);
        catalogue
    }

    fn good(catalogue: &Catalogue, key: &str) -> GoodId {
        catalogue.id_of(key).unwrap()
    }

    /// A field of olives, produced directly with no inputs.
    fn grove(catalogue: &Catalogue, count: u32) -> Operation {
        Operation {
            building: Building::Field,
            product: good(catalogue, "olives"),
            count,
            outputs: vec![(good(catalogue, "olives"), count as f32)],
            inputs: Vec::new(),
            overhead: 0.0,
        }
    }

    /// A press turning five olives into one oil.
    fn press(catalogue: &Catalogue, count: u32) -> Operation {
        Operation {
            building: Building::OilPress,
            product: good(catalogue, "olive_oil"),
            count,
            outputs: vec![(good(catalogue, "olive_oil"), count as f32)],
            inputs: vec![(good(catalogue, "olives"), count as f32 * 5.0)],
            overhead: 0.0,
        }
    }

    #[test]
    fn what_is_produced_shows_up_as_supply() {
        let catalogue = catalogue();
        let mut market = Market::default();
        market.resolve(&[grove(&catalogue, 3)], 0, &catalogue);
        assert_eq!(market.quote(good(&catalogue, "olives")).supply, 3.0);
    }

    #[test]
    fn more_buildings_produce_more() {
        // The user's own example, in the simplest terms: two hunting posts put
        // in a certain amount and three put in more.
        let catalogue = catalogue();
        let mut two = Market::default();
        two.resolve(&[grove(&catalogue, 2)], 0, &catalogue);
        let mut three = Market::default();
        three.resolve(&[grove(&catalogue, 3)], 0, &catalogue);
        assert!(
            three.quote(good(&catalogue, "olives")).supply
                > two.quote(good(&catalogue, "olives")).supply
        );
    }

    #[test]
    fn a_press_consumes_its_input_and_makes_its_output() {
        let catalogue = catalogue();
        let mut market = Market::default();
        market.resolve(
            &[grove(&catalogue, 20), press(&catalogue, 1)],
            0,
            &catalogue,
        );
        let olives = market.quote(good(&catalogue, "olives"));
        let oil = market.quote(good(&catalogue, "olive_oil"));
        assert_eq!(olives.supply, 20.0);
        assert_eq!(olives.demand, 5.0, "the press eats five to make one");
        assert_eq!(oil.supply, 1.0);
    }

    #[test]
    fn a_good_nobody_has_touched_is_worth_nothing() {
        // The design's own starting point: a price is something a market does,
        // not something a good has.
        let catalogue = catalogue();
        let market = Market::default();
        let quote = market.quote(good(&catalogue, "olive_oil"));
        assert_eq!(quote.price, 0.0);
        assert!(!quote.traded());
    }

    #[test]
    fn a_hundred_olives_nobody_wants_are_nearly_free() {
        // And the same hundred in a country that lives on them are dear. The
        // two halves of the user's example, and nothing anywhere says what an
        // olive is worth.
        let catalogue = catalogue();
        let olives = good(&catalogue, "olives");

        let mut unwanted = Market::default();
        for _ in 0..12 {
            unwanted.resolve(&[grove(&catalogue, 100)], 0, &catalogue);
        }

        let mut wanted = Market::default();
        for _ in 0..12 {
            // A hundred olives against a population that eats a great many.
            wanted.resolve(&[grove(&catalogue, 100)], 4_000_000, &catalogue);
        }

        let cheap = unwanted.quote(olives).price;
        let dear = wanted.quote(olives).price;
        assert!(cheap > 0.0, "they were traded, so they have a price");
        assert!(
            dear > cheap * 5.0,
            "the same harvest should be worth far more where it is wanted: \
             {cheap} against {dear}"
        );
    }

    #[test]
    fn scarcity_is_the_whole_of_the_price() {
        let catalogue = catalogue();
        let olives = good(&catalogue, "olives");

        // Wanted and unsupplied: the ceiling.
        let mut short = Market::default();
        for _ in 0..20 {
            short.resolve(&[press(&catalogue, 1)], 0, &catalogue);
        }
        // Supplied and unwanted: the floor.
        let mut glut = Market::default();
        for _ in 0..20 {
            glut.resolve(&[grove(&catalogue, 500)], 0, &catalogue);
        }
        assert!(short.quote(olives).price > glut.quote(olives).price * 10.0);
        assert!(glut.quote(olives).price >= EQUILIBRIUM_PRICE * MIN_SCARCITY - 0.001);
        assert!(short.quote(olives).price <= EQUILIBRIUM_PRICE * MAX_SCARCITY + 0.001);
    }

    #[test]
    fn a_price_never_leaves_its_bounds() {
        let catalogue = catalogue();
        let olives = good(&catalogue, "olives");
        let mut market = Market::default();
        for _ in 0..200 {
            market.resolve(&[press(&catalogue, 40)], 0, &catalogue);
        }
        let price = market.quote(olives).price;
        assert!(
            price <= EQUILIBRIUM_PRICE * MAX_SCARCITY + 0.001,
            "a shortage must not run away: {price}"
        );
        assert!(price >= EQUILIBRIUM_PRICE * MIN_SCARCITY - 0.001);
    }

    #[test]
    fn a_press_stops_when_its_input_costs_more_than_its_output() {
        // The design's own case. A press that cannot buy olives is not a press
        // running at a loss; it is a press standing still.
        let catalogue = catalogue();
        let mut market = Market::default();
        // Nothing grows olives, so their price climbs week on week until the
        // five it takes to make one oil are worth more than the oil.
        let mut stopped = false;
        for _ in 0..40 {
            market.resolve(&[press(&catalogue, 1)], 0, &catalogue);
            if !market.idle().is_empty() {
                stopped = true;
                break;
            }
        }
        assert!(stopped, "the press should have given up");
        let idled = market.idle()[0];
        assert_eq!(idled.building, Building::OilPress);
        assert_eq!(idled.product, good(&catalogue, "olive_oil"));
        // And having stopped, it stops asking for olives too.
        assert_eq!(market.quote(good(&catalogue, "olives")).demand, 0.0);
    }

    #[test]
    fn people_want_things_whether_or_not_anyone_makes_them() {
        let catalogue = catalogue();
        let mut market = Market::default();
        market.resolve(&[], 1_000_000, &catalogue);
        let food = market.quote(good(&catalogue, "meat"));
        assert!(food.demand > 0.0, "a million people have to eat");
        assert_eq!(food.supply, 0.0);
        assert!(food.shortfall() > 0.9, "and nothing is feeding them");
    }

    #[test]
    fn demand_moves_off_a_good_whose_price_runs_away() {
        // The substitution the design asks for: when venison gets dear, people
        // do not pay double for venison, they eat something else.
        let catalogue = catalogue();
        let meat = good(&catalogue, "meat");
        let olives = good(&catalogue, "olives");

        let mut market = Market::default();
        // One week with both at base, to see the even split.
        market.resolve(&[], 1_000_000, &catalogue);
        let even = market.quote(meat).demand;

        // Now flood the market with olives so they get cheap, and starve it of
        // meat so meat gets dear.
        for _ in 0..12 {
            market.resolve(&[grove(&catalogue, 4_000)], 1_000_000, &catalogue);
        }
        let after = market.quote(meat).demand;
        assert!(
            after < even,
            "demand for the dear good should fall: {even} then {after}"
        );
        assert!(
            market.quote(olives).demand > market.quote(meat).demand,
            "and move to the cheap one"
        );
    }

    #[test]
    fn a_market_that_has_never_run_has_no_prices_at_all() {
        let catalogue = catalogue();
        let market = Market::default();
        assert!(!market.has_run());
        for key in ["olives", "olive_oil", "meat"] {
            assert_eq!(market.quote(good(&catalogue, key)).price, 0.0);
        }
    }

    #[test]
    fn an_untried_industry_runs_once_to_find_out() {
        // The bootstrap. Nothing has a price until it is traded, so a press
        // that demanded a profit before its first week would never have one:
        // no price, no profit, nothing runs, no price. Somebody takes the first
        // olives to market.
        let catalogue = catalogue();
        let mut market = Market::default();
        market.resolve(&[press(&catalogue, 1)], 0, &catalogue);
        assert!(market.idle().is_empty(), "it should have tried");
        assert!(market.quote(good(&catalogue, "olive_oil")).supply > 0.0);
    }
}
