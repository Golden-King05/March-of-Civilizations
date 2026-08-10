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

/// How far a price may stray from its base, either way.
///
/// A shortage that cannot raise the price enough to matter is not a shortage,
/// and a glut that drives a good to nothing makes every producer of it
/// permanently worthless. Four times up and a quarter down is wide enough to
/// shut an unprofitable industry and narrow enough that one bad week does not
/// end an economy.
pub const PRICE_CEILING: f32 = 4.0;
pub const PRICE_FLOOR: f32 = 0.25;

/// How hard an imbalance pulls on the price.
///
/// At 1.0 a market with demand and no supply at all reaches the ceiling in one
/// step; anything less is a market that takes a while to notice. This is the
/// dial to turn when shortages feel too gentle or too vicious.
const ELASTICITY: f32 = 1.6;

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
    /// GSC per unit, now.
    pub price: f32,
}

impl Quote {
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
    pub fn quote(&self, good: GoodId, catalogue: &Catalogue) -> Quote {
        match self.quotes.get(good.index()) {
            Some(quote) if self.pulses > 0 => *quote,
            // Before the first pulse — and for a good added since the save was
            // written — the honest answer is the base price and no trade.
            _ => Quote {
                supply: 0.0,
                demand: 0.0,
                price: catalogue
                    .get(good)
                    .map(|good| good.base_price)
                    .unwrap_or(1.0),
            },
        }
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
            // Strictly greater: a building that exactly breaks even is not
            // worth the trouble, and this keeps a zero-output operation out.
            if revenue > bill {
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
        for (index, quote) in self.quotes.iter_mut().enumerate() {
            let Some(good) = catalogue.get(GoodId(index as u16)) else {
                continue;
            };
            let scale = quote.supply.max(quote.demand).max(1.0);
            let pressure = ((quote.demand - quote.supply) / scale).clamp(-1.0, 1.0);
            let target = (good.base_price * (1.0 + ELASTICITY * pressure)).clamp(
                good.base_price * PRICE_FLOOR,
                good.base_price * PRICE_CEILING,
            );
            quote.price += (target - quote.price) * ADJUSTMENT;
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
                        .unwrap_or(1.0);
                    1.0 / price.max(0.01)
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

    /// Grows the table to the catalogue and seeds any new good at its base.
    fn fit(&mut self, catalogue: &Catalogue) {
        if self.quotes.len() >= catalogue.len() {
            return;
        }
        self.quotes.resize(catalogue.len(), Quote::default());
        for (index, quote) in self.quotes.iter_mut().enumerate() {
            if quote.price <= 0.0 {
                quote.price = catalogue
                    .get(GoodId(index as u16))
                    .map(|good| good.base_price)
                    .unwrap_or(1.0);
            }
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
            "key,name,category,description,from_year,until_year,base_price\n\
             olives,Olives,oil_crop,Fruit,,,4\n\
             olive_oil,Olive Oil,oil,Pressed,,,30\n\
             meat,Meat,product,Food,,,6\n\
             cattle,Cattle,livestock,Herd,,,10\n",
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
        assert_eq!(
            market.quote(good(&catalogue, "olives"), &catalogue).supply,
            3.0
        );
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
            three.quote(good(&catalogue, "olives"), &catalogue).supply
                > two.quote(good(&catalogue, "olives"), &catalogue).supply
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
        let olives = market.quote(good(&catalogue, "olives"), &catalogue);
        let oil = market.quote(good(&catalogue, "olive_oil"), &catalogue);
        assert_eq!(olives.supply, 20.0);
        assert_eq!(olives.demand, 5.0, "the press eats five to make one");
        assert_eq!(oil.supply, 1.0);
    }

    #[test]
    fn scarcity_raises_a_price_and_glut_lowers_it() {
        let catalogue = catalogue();
        let base = catalogue
            .get(good(&catalogue, "olives"))
            .unwrap()
            .base_price;

        // Wanted and not produced.
        let mut short = Market::default();
        for _ in 0..8 {
            short.resolve(&[press(&catalogue, 1)], 0, &catalogue);
        }
        assert!(
            short.quote(good(&catalogue, "olives"), &catalogue).price > base,
            "a good nobody supplies should get dearer"
        );

        // Produced and wanted by nobody.
        let mut glut = Market::default();
        for _ in 0..8 {
            glut.resolve(&[grove(&catalogue, 500)], 0, &catalogue);
        }
        assert!(
            glut.quote(good(&catalogue, "olives"), &catalogue).price < base,
            "a good nobody wants should get cheaper"
        );
    }

    #[test]
    fn a_price_never_leaves_its_bounds() {
        let catalogue = catalogue();
        let olives = good(&catalogue, "olives");
        let base = catalogue.get(olives).unwrap().base_price;
        let mut market = Market::default();
        for _ in 0..200 {
            market.resolve(&[press(&catalogue, 40)], 0, &catalogue);
        }
        let price = market.quote(olives, &catalogue).price;
        assert!(
            price <= base * PRICE_CEILING + 0.001,
            "a shortage must not run away: {price}"
        );
        assert!(price >= base * PRICE_FLOOR);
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
        assert_eq!(
            market.quote(good(&catalogue, "olives"), &catalogue).demand,
            0.0
        );
    }

    #[test]
    fn people_want_things_whether_or_not_anyone_makes_them() {
        let catalogue = catalogue();
        let mut market = Market::default();
        market.resolve(&[], 1_000_000, &catalogue);
        let food = market.quote(good(&catalogue, "meat"), &catalogue);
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
        let even = market.quote(meat, &catalogue).demand;

        // Now flood the market with olives so they get cheap, and starve it of
        // meat so meat gets dear.
        for _ in 0..12 {
            market.resolve(&[grove(&catalogue, 4_000)], 1_000_000, &catalogue);
        }
        let after = market.quote(meat, &catalogue).demand;
        assert!(
            after < even,
            "demand for the dear good should fall: {even} then {after}"
        );
        assert!(
            market.quote(olives, &catalogue).demand > market.quote(meat, &catalogue).demand,
            "and move to the cheap one"
        );
    }

    #[test]
    fn a_market_that_has_never_run_quotes_the_base_price() {
        let catalogue = catalogue();
        let market = Market::default();
        let quote = market.quote(good(&catalogue, "olive_oil"), &catalogue);
        assert_eq!(quote.price, 30.0);
        assert!(!market.has_run());
    }
}
