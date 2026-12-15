//! How countries stand with one another: opinions, embargoes, and the agreements they make, of which the first is
//! **transit access**.
//!
//! # Opinions
//!
//! Every country has an **opinion** of every other, from -100 (hostile) to 100 (devoted), starting at nothing. The
//! player's own opinion of anybody is not kept: it is the player's to have. What is kept is what the others think of the
//! player, and of one another. Opinions move slowly: a country can run a campaign to **improve** another's opinion of
//! it (a little over seven points a year) or **worsen** it (a little under thirteen), and they drift back towards nothing
//! by themselves, by about two and a half a year. What a country *does* moves them at once: an embargo costs the
//! embargoed country's opinion of the one that imposed it ten points, or twenty-five if it cuts trade both ways, and
//! while it stands it keeps costing; a transit agreement that is paid and kept warms both a little every week.
//!
//! # Embargoes
//!
//! A country can **embargo** another: *they cannot trade to us* (nothing they make is sold into its market), *we cannot trade
//! to them* (nothing it makes is sold into theirs), or both. It is the embargoing country's to lift, whenever it likes. A
//! country that has been embargoed asks for it to be lifted by negotiating a **release**: a payment, and a **guarantee**, a
//! number of days in which it promises not to embargo them in turn. The talks go as any do.
//!
//! # Transit access
//!
//! An agreement can carry **trade restrictions**: the requester's trade routed through the ports of the host obeys the
//! host's embargoes, so that a country that trades out through Kenya cannot trade with whoever Kenya embargoes. Without,
//! it can: the host's embargo is a matter between the host and its target, and the goods go by. A host that has embargoes
//! to protect will ask for more to lend its ports without the restrictions, and a requester that has trade to protect
//! will pay less with them.
//!
//! A country with no coast has no ports and so no trade capacity (`docs/trade-and-ports.md`), and cannot trade. It can ask
//! a country that has ports to carry its goods: a **request for transit access** names a share of the other country's
//! trade capacity and the money it will pay for it every week. That share of the grantor's capacity is the requester's
//! to use, in the same pool its own imports and exports share, for as long as the agreement stands and the money is paid;
//! it is that much less for the grantor.
//!
//! # Negotiation
//!
//! An agreement is not made, it is negotiated, a turn at a time. Whoever asks makes the first offer. The other party
//! then has three answers, and nothing else:
//!
//! - **accept**, and the agreement is in force;
//! - **reject**, and the talks are over;
//! - **counter**, which is a new offer of terms (a different share, a different price) that the first party answers in
//!   the same three ways.
//!
//! Nobody answers their own offer, so a country can only wait while the other thinks. Talks that go round six times
//! without an agreement end.
//!
//! # Once it is in force
//!
//! The payment is made each week before the week's trade is settled, from the requester's treasury to the grantor's. If the
//! requester cannot pay, the agreement lapses. Either country can end it at any time; the grantor cannot lend what it does
//! not have, so the shares it has lent never add up to more than [`MOST_LENT`] of its capacity.

use serde::{Deserialize, Serialize};

use crate::country::CountryTag;
use crate::economy::GoodId;

/// What a unit of trade capacity is worth a week, in GSC: a fifth of what a unit of goods fetches, which is about what
/// carrying it earns over the cost of doing so.
pub const CAPACITY_VALUE: f32 = 2.0;

/// What a share of a country's trade capacity is worth a week to the country that borrows it.
pub fn fair_payment(total_capacity: f32, share: f32) -> i64 {
    (total_capacity.max(0.0) * share.clamp(0.0, 1.0) * CAPACITY_VALUE).round() as i64
}

/// The most of a country's trade capacity that it will lend, in all.
pub const MOST_LENT: f32 = 0.9;
/// The fewest and the most rounds of offers before talks that have not reached an agreement end.
pub const MOST_ROUNDS: u32 = 6;
/// The smallest share worth asking for.
pub const LEAST_SHARE: f32 = 0.01;

/// Where an agreement stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Status {
    /// Terms are on the table, and it is this country's turn to answer them.
    Proposed { turn: CountryTag },
    /// In force.
    Active,
}

/// What a country can say to the terms in front of it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Reply {
    Accept,
    Reject,
    /// New terms: a share (0 to 1) and a price a week.
    Counter {
        share: f32,
        payment: i64,
        /// Whether the requester's trade through the ports obeys the host's embargoes.
        restricted: bool,
    },
}

/// An agreement to let one country use a share of another's trade capacity.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Transit {
    pub id: u32,
    /// The country that wants to use the ports.
    pub requester: CountryTag,
    /// The country that has them.
    pub grantor: CountryTag,
    /// The share of the grantor's trade capacity, 0 to 1.
    pub share: f32,
    /// What the requester pays a week, in GSC.
    pub payment: i64,
    /// Whether the requester's trade through the ports obeys the host's embargoes (see the module docs).
    #[serde(default)]
    pub restricted: bool,
    pub status: Status,
    /// Who made the terms that stand.
    pub offered_by: CountryTag,
    /// How many offers have been made.
    pub rounds: u32,
}

impl Transit {
    pub fn is_active(&self) -> bool {
        self.status == Status::Active
    }

    /// Whether this country is a party to it.
    pub fn involves(&self, tag: CountryTag) -> bool {
        self.requester == tag || self.grantor == tag
    }

    /// The other party, for one that is.
    pub fn other(&self, tag: CountryTag) -> CountryTag {
        if self.requester == tag {
            self.grantor
        } else {
            self.requester
        }
    }

    /// Whether it is this country's turn to answer.
    pub fn awaits(&self, tag: CountryTag) -> bool {
        self.status == Status::Proposed { turn: tag }
    }
}

/// Something that happened, for the country it happened to.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Notice {
    pub to: CountryTag,
    /// The day of the game it was on.
    pub day: u64,
    pub text: String,
}

/// Every agreement in the world.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Diplomacy {
    next: u32,
    transits: Vec<Transit>,
    notices: Vec<Notice>,
    #[serde(default)]
    embargoes: Vec<Embargo>,
    #[serde(default)]
    releases: Vec<Release>,
    /// What each country thinks of each other, where it is not nothing.
    #[serde(default)]
    opinions: Vec<Opinion>,
    /// The campaigns countries are running on other countries' opinions of them.
    #[serde(default)]
    campaigns: Vec<CampaignRun>,
    /// The promises not to embargo, until a day.
    #[serde(default)]
    guarantees: Vec<Guarantee>,
}

/// What a country thinks of another, from -100 to 100.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Opinion {
    pub holder: CountryTag,
    pub of: CountryTag,
    pub value: f32,
}

/// What a campaign on another country's opinion is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Campaign {
    Improve,
    Worsen,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct CampaignRun {
    pub actor: CountryTag,
    pub target: CountryTag,
    pub kind: Campaign,
}

/// A promise by one country not to embargo another until a day of the game.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Guarantee {
    pub promiser: CountryTag,
    pub to: CountryTag,
    pub until: u64,
}

/// Why a country laid an embargo, when it was not the player's to say.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Reason {
    /// Nothing was said: a player's embargo.
    #[default]
    Unstated,
    /// Bad blood: it thinks too badly of the other to trade with it.
    Spite,
    /// The other's goods were undercutting one of its main industries.
    Protect(GoodId),
    /// The other leans on what it sells, so cutting it off hurts the other more than it.
    Leverage,
}

/// One country's embargo on another.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Embargo {
    pub by: CountryTag,
    pub against: CountryTag,
    /// The embargoing country sells nothing to the other.
    pub to_them: bool,
    /// The embargoed country sells nothing to the embargoing one.
    pub from_them: bool,
    /// The day of the game it was laid.
    pub since: u64,
    /// Why, if the country that laid it is one nobody plays.
    #[serde(default)]
    pub reason: Reason,
}

impl Embargo {
    /// What the embargoed country thinks of the other the less for it, at once.
    pub fn hit(&self) -> f32 {
        match (self.to_them, self.from_them) {
            (true, true) => EMBARGO_HIT_BOTH,
            (false, false) => 0.0,
            _ => EMBARGO_HIT,
        }
    }

    /// What it costs every week while it stands.
    pub fn drag(&self) -> f32 {
        match (self.to_them, self.from_them) {
            (true, true) => EMBARGO_DRAG_BOTH,
            (false, false) => 0.0,
            _ => EMBARGO_DRAG,
        }
    }

    pub fn is_both(&self) -> bool {
        self.to_them && self.from_them
    }
}

/// Talks to have an embargo lifted: the embargoed country (the **payer**) offers money and a guarantee, and the
/// country that laid it (the **holder**) answers.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Release {
    pub id: u32,
    pub holder: CountryTag,
    pub payer: CountryTag,
    /// Paid once, when the embargo is lifted.
    pub payment: i64,
    /// How many days the payer promises not to embargo the holder.
    pub guarantee_days: u32,
    pub status: Status,
    pub offered_by: CountryTag,
    pub rounds: u32,
}

impl Release {
    pub fn awaits(&self, tag: CountryTag) -> bool {
        self.status == Status::Proposed { turn: tag }
    }

    pub fn other(&self, tag: CountryTag) -> CountryTag {
        if self.holder == tag {
            self.payer
        } else {
            self.holder
        }
    }

    pub fn involves(&self, tag: CountryTag) -> bool {
        self.holder == tag || self.payer == tag
    }
}

/// What a country can say to an offer to have an embargo lifted.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ReleaseReply {
    Accept,
    Reject,
    Counter { payment: i64, guarantee_days: u32 },
}

/// What came of accepting a release: the money that is to change hands.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Paid {
    pub payer: CountryTag,
    pub holder: CountryTag,
    pub payment: i64,
}

/// What a one-way embargo costs the embargoed country's opinion of the other, at once.
pub const EMBARGO_HIT: f32 = 10.0;
/// And one that cuts trade both ways.
pub const EMBARGO_HIT_BOTH: f32 = 25.0;
/// What each costs, every week it stands.
pub const EMBARGO_DRAG: f32 = 0.05;
pub const EMBARGO_DRAG_BOTH: f32 = 0.15;
/// What a campaign to improve an opinion gains in a week, and one to worsen it loses.
pub const IMPROVE_RATE: f32 = 0.15;
pub const WORSEN_RATE: f32 = 0.25;
/// How far an opinion drifts back towards nothing in a week.
pub const DRIFT: f32 = 0.05;
/// What a transit agreement that is kept warms each country's opinion of the other, a week.
pub const GOODWILL: f32 = 0.08;
/// What trade between two countries warms each one's opinion of the other, a week: the least, for any trade at all
/// (less than they forget by), and the most, for a great deal of it.
pub const TRADE_GOODWILL_LEAST: f32 = 0.06;
pub const TRADE_GOODWILL_MOST: f32 = 0.14;
/// The units a week of trade between two countries that count as a great deal.
pub const GREAT_TRADE: f32 = 40.0;
/// The most that goods undercutting its industries sour a country's opinion of their maker, a week.
pub const FRICTION: f32 = 0.3;
/// How much of what a country thinks of another it lets show in what it will sell it: nothing above neutral, and
/// below it the share it will deal falls to [`LEAST_DEALT`] at -68 and worse.
pub const LEAST_DEALT: f32 = 0.15;

/// How willing a country is to do business with one it thinks this much of, from [`LEAST_DEALT`] to 1: a country does
/// not refuse its goods to those it dislikes (that is an embargo) but it gives them the leavings.
pub fn dealings(opinion: f32) -> f32 {
    if opinion >= 0.0 {
        1.0
    } else {
        (1.0 + opinion / 80.0).clamp(LEAST_DEALT, 1.0)
    }
}
/// The longest guarantee, in days: twenty years.
pub const LONGEST_GUARANTEE: u32 = 20 * 365;

/// In words, what an opinion comes to.
pub fn describe_opinion(value: f32) -> &'static str {
    match value {
        v if v <= -60.0 => "hostile",
        v if v <= -20.0 => "cold",
        v if v < 20.0 => "neutral",
        v if v < 60.0 => "friendly",
        _ => "devoted",
    }
}

/// How many notices are kept.
const KEPT: usize = 80;

impl Diplomacy {
    pub fn transits(&self) -> &[Transit] {
        &self.transits
    }

    pub fn get(&self, id: u32) -> Option<&Transit> {
        self.transits.iter().find(|transit| transit.id == id)
    }

    /// What is open or in force between two countries, whichever way round, if anything.
    pub fn between(&self, a: CountryTag, b: CountryTag) -> Option<&Transit> {
        self.transits
            .iter()
            .find(|transit| transit.involves(a) && transit.involves(b))
    }

    /// Every agreement or open offer a country is party to.
    pub fn of(&self, tag: CountryTag) -> impl Iterator<Item = &Transit> {
        self.transits
            .iter()
            .filter(move |transit| transit.involves(tag))
    }

    /// The share of its capacity a country has lent out, and the share it has been lent, in force now.
    pub fn lent(&self, tag: CountryTag) -> (f32, f32) {
        let mut out = 0.0;
        let mut inward = 0.0;
        for transit in self.transits.iter().filter(|transit| transit.is_active()) {
            if transit.grantor == tag {
                out += transit.share;
            }
            if transit.requester == tag {
                inward += transit.share;
            }
        }
        (out, inward)
    }

    pub fn notices_for(&self, tag: CountryTag) -> impl Iterator<Item = &Notice> {
        self.notices.iter().filter(move |notice| notice.to == tag)
    }

    pub fn tell(&mut self, to: CountryTag, day: u64, text: String) {
        self.notices.push(Notice { to, day, text });
        if self.notices.len() > KEPT {
            self.notices.remove(0);
        }
    }

    /// A country asks another for transit access: the first offer. Refuses what makes no sense, and a second request
    /// while one is open or in force between the same two.
    pub fn request(
        &mut self,
        requester: CountryTag,
        grantor: CountryTag,
        share: f32,
        payment: i64,
        restricted: bool,
        day: u64,
    ) -> Result<u32, String> {
        if requester == grantor {
            return Err("a country cannot ask itself".to_owned());
        }
        check_terms(share, payment)?;
        if self.embargo_between(requester, grantor) {
            return Err(
                "there is an embargo between them: nothing is agreed while it stands".to_owned(),
            );
        }
        if let Some(open) = self.between(requester, grantor) {
            return Err(if open.is_active() {
                "there is an agreement between them already: end it to make a new one".to_owned()
            } else {
                "there are talks between them already".to_owned()
            });
        }
        self.next += 1;
        self.transits.push(Transit {
            id: self.next,
            requester,
            grantor,
            share,
            payment,
            restricted,
            status: Status::Proposed { turn: grantor },
            offered_by: requester,
            rounds: 1,
        });
        self.tell(
            grantor,
            day,
            format!(
                "{requester} asks to use {:.0}% of your ports, for {payment} GSC a week{}.",
                share * 100.0,
                if restricted {
                    ", under your trade restrictions"
                } else {
                    ""
                }
            ),
        );
        Ok(self.next)
    }

    /// Answers the terms in front of a country. Only the country whose turn it is may.
    pub fn answer(
        &mut self,
        id: u32,
        by: CountryTag,
        reply: Reply,
        day: u64,
    ) -> Result<(), String> {
        let lent_already = {
            let transit = self
                .get(id)
                .ok_or_else(|| format!("there is no agreement {id}"))?;
            self.lent(transit.grantor).0
        };
        let transit = self
            .transits
            .iter_mut()
            .find(|transit| transit.id == id)
            .ok_or_else(|| format!("there is no agreement {id}"))?;
        if !transit.awaits(by) {
            return Err(if transit.is_active() {
                "it is in force already".to_owned()
            } else {
                "it is not your turn to answer: the other country has the terms".to_owned()
            });
        }
        let other = transit.other(by);
        match reply {
            Reply::Accept => {
                if lent_already + transit.share > MOST_LENT + 1e-4 {
                    return Err(format!(
                        "the grantor has lent {:.0}% of its capacity already, and cannot lend more than {:.0}%",
                        lent_already * 100.0,
                        MOST_LENT * 100.0
                    ));
                }
                transit.status = Status::Active;
                let text = format!(
                    "{by} accepts: {:.0}% of {}'s ports, for {} GSC a week.",
                    transit.share * 100.0,
                    transit.grantor,
                    transit.payment
                );
                self.tell(other, day, text);
            }
            Reply::Reject => {
                let text = format!("{by} rejects the terms and ends the talks.");
                self.transits.retain(|transit| transit.id != id);
                self.tell(other, day, text);
            }
            Reply::Counter {
                share,
                payment,
                restricted,
            } => {
                check_terms(share, payment)?;
                if transit.rounds >= MOST_ROUNDS {
                    let text =
                        format!("The talks with {by} went round too many times and have ended.");
                    self.transits.retain(|transit| transit.id != id);
                    self.tell(other, day, text);
                    return Ok(());
                }
                transit.share = share;
                transit.payment = payment;
                transit.restricted = restricted;
                transit.offered_by = by;
                transit.rounds += 1;
                transit.status = Status::Proposed { turn: other };
                let text = format!(
                    "{by} offers instead {:.0}% of the ports, for {payment} GSC a week, {}.",
                    share * 100.0,
                    if restricted {
                        "under the host's trade restrictions"
                    } else {
                        "with no trade restrictions"
                    }
                );
                self.tell(other, day, text);
            }
        }
        Ok(())
    }

    /// Takes back an offer a country made that has not been answered, or ends an agreement in force: either party may.
    pub fn end(&mut self, id: u32, by: CountryTag, day: u64) -> Result<(), String> {
        let transit = self
            .get(id)
            .ok_or_else(|| format!("there is no agreement {id}"))?;
        if !transit.involves(by) {
            return Err("it is not yours to end".to_owned());
        }
        if !transit.is_active() && transit.offered_by != by {
            return Err("they made the offer: answer it".to_owned());
        }
        let other = transit.other(by);
        let was_active = transit.is_active();
        self.transits.retain(|transit| transit.id != id);
        self.tell(
            other,
            day,
            if was_active {
                format!("{by} ends the transit agreement.")
            } else {
                format!("{by} withdraws the offer.")
            },
        );
        Ok(())
    }

    /// Ends an agreement for a reason that is nobody's choice (the money ran out), telling both.
    pub fn lapse(&mut self, id: u32, why: &str, day: u64) {
        if let Some(transit) = self.get(id).cloned() {
            self.transits.retain(|each| each.id != id);
            for tag in [transit.requester, transit.grantor] {
                self.tell(tag, day, format!("The transit agreement lapsed: {why}."));
            }
        }
    }

    /// Drops what involves a country that is no more.
    pub fn retain_countries(&mut self, keep: impl Fn(CountryTag) -> bool) {
        self.transits
            .retain(|transit| keep(transit.requester) && keep(transit.grantor));
        self.embargoes
            .retain(|embargo| keep(embargo.by) && keep(embargo.against));
        self.releases
            .retain(|release| keep(release.holder) && keep(release.payer));
        self.opinions
            .retain(|opinion| keep(opinion.holder) && keep(opinion.of));
        self.campaigns
            .retain(|run| keep(run.actor) && keep(run.target));
        self.guarantees
            .retain(|promise| keep(promise.promiser) && keep(promise.to));
    }

    // ---- Opinions ---------------------------------------------------------------------------------------------

    /// What `holder` thinks of `of`, from -100 to 100. Nothing, until something has made it otherwise.
    pub fn opinion(&self, holder: CountryTag, of: CountryTag) -> f32 {
        self.opinions
            .iter()
            .find(|opinion| opinion.holder == holder && opinion.of == of)
            .map_or(0.0, |opinion| opinion.value)
    }

    /// Moves what `holder` thinks of `of`, within -100 and 100.
    pub fn shift_opinion(&mut self, holder: CountryTag, of: CountryTag, by: f32) {
        if holder == of || by == 0.0 {
            return;
        }
        match self
            .opinions
            .iter_mut()
            .find(|opinion| opinion.holder == holder && opinion.of == of)
        {
            Some(opinion) => opinion.value = (opinion.value + by).clamp(-100.0, 100.0),
            None => self.opinions.push(Opinion {
                holder,
                of,
                value: by.clamp(-100.0, 100.0),
            }),
        }
    }

    /// Every opinion `holder` has that is not nothing.
    pub fn opinions_of(&self, holder: CountryTag) -> impl Iterator<Item = &Opinion> {
        self.opinions
            .iter()
            .filter(move |opinion| opinion.holder == holder)
    }

    /// Starts, changes or stops `actor`'s campaign on `target`'s opinion of it.
    pub fn campaign(&mut self, actor: CountryTag, target: CountryTag, kind: Option<Campaign>) {
        self.campaigns
            .retain(|run| !(run.actor == actor && run.target == target));
        if let (Some(kind), true) = (kind, actor != target) {
            self.campaigns.push(CampaignRun {
                actor,
                target,
                kind,
            });
        }
    }

    /// The countries `actor` is running a campaign on, with what kind.
    pub fn campaigns_of(
        &self,
        actor: CountryTag,
    ) -> impl Iterator<Item = (CountryTag, Campaign)> + '_ {
        self.campaigns
            .iter()
            .filter(move |run| run.actor == actor)
            .map(|run| (run.target, run.kind))
    }

    /// What `actor` is doing to `target`'s opinion of it, if anything.
    pub fn campaign_of(&self, actor: CountryTag, target: CountryTag) -> Option<Campaign> {
        self.campaigns
            .iter()
            .find(|run| run.actor == actor && run.target == target)
            .map(|run| run.kind)
    }

    // ---- Embargoes --------------------------------------------------------------------------------------------

    pub fn embargoes(&self) -> &[Embargo] {
        &self.embargoes
    }

    /// `by`'s embargo on `against`, if it has one.
    pub fn embargo(&self, by: CountryTag, against: CountryTag) -> Option<&Embargo> {
        self.embargoes
            .iter()
            .find(|embargo| embargo.by == by && embargo.against == against)
    }

    /// Whether either has an embargo on the other.
    pub fn embargo_between(&self, a: CountryTag, b: CountryTag) -> bool {
        self.embargo(a, b).is_some() || self.embargo(b, a).is_some()
    }

    /// Whether goods may not go from `exporter` into `importer`'s market: the exporter sells nothing to it, or the
    /// importer takes nothing from it.
    pub fn blocked(&self, exporter: CountryTag, importer: CountryTag) -> bool {
        self.embargoes.iter().any(|embargo| {
            (embargo.by == exporter && embargo.against == importer && embargo.to_them)
                || (embargo.by == importer && embargo.against == exporter && embargo.from_them)
        })
    }

    /// Until when `promiser` has promised not to embargo `to`, if it has.
    pub fn guaranteed_until(&self, promiser: CountryTag, to: CountryTag) -> Option<u64> {
        self.guarantees
            .iter()
            .find(|promise| promise.promiser == promiser && promise.to == to)
            .map(|promise| promise.until)
    }

    /// `by` embargoes `against`: it sells nothing to it (`to_them`), buys nothing from it (`from_them`), or both. What
    /// `against` thinks of `by` falls at once, and any transit agreement between them ends. Laying one that is already
    /// there but wider widens it, and costs the difference.
    pub fn impose_embargo(
        &mut self,
        by: CountryTag,
        against: CountryTag,
        to_them: bool,
        from_them: bool,
        day: u64,
    ) -> Result<(), String> {
        self.impose_embargo_because(by, against, to_them, from_them, day, Reason::Unstated, "")
    }

    /// As [`impose_embargo`](Self::impose_embargo), for a reason the embargoed country is told (`note` is the reason in
    /// words, to go in its notice).
    pub fn impose_embargo_because(
        &mut self,
        by: CountryTag,
        against: CountryTag,
        to_them: bool,
        from_them: bool,
        day: u64,
        reason: Reason,
        note: &str,
    ) -> Result<(), String> {
        if by == against {
            return Err("a country cannot embargo itself".to_owned());
        }
        if !to_them && !from_them {
            return Err(
                "an embargo has to stop something: trade to them, from them, or both".to_owned(),
            );
        }
        if let Some(until) = self.guaranteed_until(by, against)
            && until > day
        {
            return Err(format!(
                "you promised not to embargo them, for another {} days",
                until - day
            ));
        }
        let before = self.embargo(by, against).copied();
        let new = Embargo {
            by,
            against,
            to_them: to_them || before.is_some_and(|old| old.to_them),
            from_them: from_them || before.is_some_and(|old| old.from_them),
            since: before.map_or(day, |old| old.since),
            reason: before.map_or(reason, |old| {
                if old.reason == Reason::Unstated {
                    reason
                } else {
                    old.reason
                }
            }),
        };
        if before == Some(new) {
            return Err("that embargo is in force already".to_owned());
        }
        let hit = new.hit() - before.map_or(0.0, |old| old.hit());
        self.embargoes
            .retain(|embargo| !(embargo.by == by && embargo.against == against));
        self.embargoes.push(new);
        self.shift_opinion(against, by, -hit);
        // Nothing is lent between countries that are at odds like this.
        let ended: Vec<u32> = self
            .transits
            .iter()
            .filter(|transit| transit.involves(by) && transit.involves(against))
            .map(|transit| transit.id)
            .collect();
        for id in ended {
            self.lapse(id, "there is an embargo between the two", day);
        }
        self.tell(
            against,
            day,
            format!(
                "{by} has embargoed you: {}.",
                match (new.to_them, new.from_them) {
                    (true, true) => "it will not trade to you, and you cannot trade to it",
                    (true, false) => "it will not sell to you",
                    _ => "you cannot sell to it",
                }
            ) + &if note.is_empty() {
                String::new()
            } else {
                format!(" It says {note}.")
            },
        );
        Ok(())
    }

    /// `by` lifts its embargo on `against`: its own to lift, whenever it likes.
    pub fn lift_embargo(
        &mut self,
        by: CountryTag,
        against: CountryTag,
        day: u64,
    ) -> Result<(), String> {
        if self.embargo(by, against).is_none() {
            return Err("there is no embargo to lift".to_owned());
        }
        self.embargoes
            .retain(|embargo| !(embargo.by == by && embargo.against == against));
        self.releases
            .retain(|release| !(release.holder == by && release.payer == against));
        self.tell(against, day, format!("{by} lifts its embargo on you."));
        Ok(())
    }

    // ---- Talks to have an embargo lifted ----------------------------------------------------------------------

    pub fn releases(&self) -> &[Release] {
        &self.releases
    }

    pub fn release(&self, id: u32) -> Option<&Release> {
        self.releases.iter().find(|release| release.id == id)
    }

    /// The talks between two about the embargo one has on the other, if there are any.
    pub fn release_between(&self, a: CountryTag, b: CountryTag) -> Option<&Release> {
        self.releases
            .iter()
            .find(|release| release.involves(a) && release.involves(b))
    }

    pub fn releases_of(&self, tag: CountryTag) -> impl Iterator<Item = &Release> {
        self.releases
            .iter()
            .filter(move |release| release.involves(tag))
    }

    /// The embargoed country (`payer`) offers money, once, and a promise not to embargo the other for some days, in
    /// return for the lifting of the embargo `holder` has on it.
    pub fn propose_release(
        &mut self,
        payer: CountryTag,
        holder: CountryTag,
        payment: i64,
        guarantee_days: u32,
        day: u64,
    ) -> Result<u32, String> {
        if self.embargo(holder, payer).is_none() {
            return Err("they have no embargo on you to talk about".to_owned());
        }
        check_release_terms(payment, guarantee_days)?;
        if self.release_between(payer, holder).is_some() {
            return Err("there are talks about it already".to_owned());
        }
        self.next += 1;
        self.releases.push(Release {
            id: self.next,
            holder,
            payer,
            payment,
            guarantee_days,
            status: Status::Proposed { turn: holder },
            offered_by: payer,
            rounds: 1,
        });
        self.tell(
            holder,
            day,
            format!(
                "{payer} offers {payment} GSC, and a promise not to embargo you for {} days, to have your embargo lifted.",
                guarantee_days
            ),
        );
        Ok(self.next)
    }

    /// Answers terms for lifting an embargo. Accepting lifts it, and says what is to be paid.
    pub fn answer_release(
        &mut self,
        id: u32,
        by: CountryTag,
        reply: ReleaseReply,
        day: u64,
    ) -> Result<Option<Paid>, String> {
        let release = self
            .release(id)
            .cloned()
            .ok_or_else(|| format!("there are no talks {id}"))?;
        if !release.awaits(by) {
            return Err(
                "it is not your turn to answer: the other country has the terms".to_owned(),
            );
        }
        let other = release.other(by);
        match reply {
            ReleaseReply::Accept => {
                self.releases.retain(|each| each.id != id);
                self.embargoes.retain(|embargo| {
                    !(embargo.by == release.holder && embargo.against == release.payer)
                });
                self.guarantees.retain(|promise| {
                    !(promise.promiser == release.payer && promise.to == release.holder)
                });
                self.guarantees.push(Guarantee {
                    promiser: release.payer,
                    to: release.holder,
                    until: day + u64::from(release.guarantee_days),
                });
                self.tell(
                    other,
                    day,
                    format!(
                        "{by} accepts: the embargo is lifted, for {} GSC and a promise of {} days.",
                        release.payment, release.guarantee_days
                    ),
                );
                Ok(Some(Paid {
                    payer: release.payer,
                    holder: release.holder,
                    payment: release.payment,
                }))
            }
            ReleaseReply::Reject => {
                self.releases.retain(|each| each.id != id);
                self.tell(
                    other,
                    day,
                    format!("{by} rejects the terms and ends the talks."),
                );
                Ok(None)
            }
            ReleaseReply::Counter {
                payment,
                guarantee_days,
            } => {
                check_release_terms(payment, guarantee_days)?;
                if release.rounds >= MOST_ROUNDS {
                    self.releases.retain(|each| each.id != id);
                    self.tell(
                        other,
                        day,
                        format!("The talks with {by} went round too many times and have ended."),
                    );
                    return Ok(None);
                }
                if let Some(each) = self.releases.iter_mut().find(|each| each.id == id) {
                    each.payment = payment;
                    each.guarantee_days = guarantee_days;
                    each.offered_by = by;
                    each.rounds += 1;
                    each.status = Status::Proposed { turn: other };
                }
                self.tell(
                    other,
                    day,
                    format!("{by} offers instead {payment} GSC and {guarantee_days} days."),
                );
                Ok(None)
            }
        }
    }

    /// Takes back an offer that has not been answered.
    pub fn end_release(&mut self, id: u32, by: CountryTag, day: u64) -> Result<(), String> {
        let release = self
            .release(id)
            .cloned()
            .ok_or_else(|| format!("there are no talks {id}"))?;
        if !release.involves(by) || release.offered_by != by {
            return Err("they made the offer: answer it".to_owned());
        }
        self.releases.retain(|each| each.id != id);
        self.tell(release.other(by), day, format!("{by} withdraws the offer."));
        Ok(())
    }

    // ---- Trade and what it does to opinions -------------------------------------------------------------------

    /// Two countries traded `units` between them this week, in one direction or both: each thinks the better of the
    /// other for it, a little for a little trade and more for a great deal.
    pub fn trade_tie(&mut self, a: CountryTag, b: CountryTag, units: f32) {
        if units <= 0.0 {
            return;
        }
        let warmth = TRADE_GOODWILL_LEAST
            + (TRADE_GOODWILL_MOST - TRADE_GOODWILL_LEAST) * (units / GREAT_TRADE).clamp(0.0, 1.0);
        self.shift_opinion(a, b, warmth);
        self.shift_opinion(b, a, warmth);
    }

    /// `holder`'s goods of its own are being undercut by `of`'s, with this much pain (see [`crate::competition`]): it
    /// thinks the worse of `of` for it, up to [`FRICTION`] a week at a pain of one.
    pub fn friction(&mut self, holder: CountryTag, of: CountryTag, pain: f32) {
        self.shift_opinion(holder, of, -FRICTION * pain.clamp(0.0, 1.0));
    }

    // ---- A week -----------------------------------------------------------------------------------------------

    /// A week passes: campaigns work, embargoes rankle, a kept agreement warms, and every opinion drifts back a little
    /// towards nothing. Promises that are past are forgotten.
    pub fn tick_week(&mut self, day: u64) {
        let runs: Vec<CampaignRun> = self.campaigns.clone();
        for run in runs {
            let rate = match run.kind {
                Campaign::Improve => IMPROVE_RATE,
                Campaign::Worsen => -WORSEN_RATE,
            };
            self.shift_opinion(run.target, run.actor, rate);
        }
        let embargoes: Vec<Embargo> = self.embargoes.clone();
        for embargo in embargoes {
            self.shift_opinion(embargo.against, embargo.by, -embargo.drag());
        }
        let kept: Vec<(CountryTag, CountryTag)> = self
            .transits
            .iter()
            .filter(|transit| transit.is_active())
            .map(|transit| (transit.requester, transit.grantor))
            .collect();
        for (requester, grantor) in kept {
            self.shift_opinion(requester, grantor, GOODWILL);
            self.shift_opinion(grantor, requester, GOODWILL);
        }
        for opinion in &mut self.opinions {
            if opinion.value > 0.0 {
                opinion.value = (opinion.value - DRIFT).max(0.0);
            } else if opinion.value < 0.0 {
                opinion.value = (opinion.value + DRIFT).min(0.0);
            }
        }
        self.opinions.retain(|opinion| opinion.value.abs() > 1e-3);
        self.guarantees.retain(|promise| promise.until > day);
        // Talks about an embargo that is gone are moot.
        let embargoes = &self.embargoes;
        self.releases.retain(|release| {
            embargoes
                .iter()
                .any(|embargo| embargo.by == release.holder && embargo.against == release.payer)
        });
    }
}

fn check_release_terms(payment: i64, guarantee_days: u32) -> Result<(), String> {
    if payment < 0 {
        return Err("a payment cannot be less than nothing".to_owned());
    }
    if guarantee_days > LONGEST_GUARANTEE {
        return Err("a guarantee is for twenty years at most".to_owned());
    }
    Ok(())
}

fn check_terms(share: f32, payment: i64) -> Result<(), String> {
    if !share.is_finite() || !(LEAST_SHARE..=MOST_LENT).contains(&share) {
        return Err(format!(
            "a share is between {:.0}% and {:.0}% of the ports",
            LEAST_SHARE * 100.0,
            MOST_LENT * 100.0
        ));
    }
    if payment < 0 {
        return Err("a payment cannot be less than nothing".to_owned());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tag(code: &str) -> CountryTag {
        CountryTag::new(code).unwrap()
    }

    #[test]
    fn a_request_is_an_offer_the_other_country_has_to_answer() {
        let (swiss, italy) = (tag("CHE"), tag("ITA"));
        let mut talks = Diplomacy::default();
        let id = talks.request(swiss, italy, 0.2, 500, false, 1).unwrap();
        let transit = talks.get(id).unwrap();
        assert!(transit.awaits(italy));
        assert!(!transit.awaits(swiss));
        // Nobody answers their own offer.
        assert!(talks.answer(id, swiss, Reply::Accept, 1).is_err());
        talks.answer(id, italy, Reply::Accept, 2).unwrap();
        assert!(talks.get(id).unwrap().is_active());
        assert_eq!(talks.lent(italy), (0.2, 0.0));
        assert_eq!(talks.lent(swiss), (0.0, 0.2));
        assert_eq!(talks.notices_for(swiss).count(), 1);
    }

    #[test]
    fn rejecting_ends_the_talks_and_a_counter_hands_the_turn_back() {
        let (swiss, italy) = (tag("CHE"), tag("ITA"));
        let mut talks = Diplomacy::default();
        let id = talks.request(swiss, italy, 0.2, 500, false, 1).unwrap();
        talks
            .answer(
                id,
                italy,
                Reply::Counter {
                    share: 0.1,
                    payment: 900,
                    restricted: false,
                },
                1,
            )
            .unwrap();
        let transit = talks.get(id).unwrap();
        assert!(transit.awaits(swiss));
        assert_eq!(
            (transit.share, transit.payment, transit.rounds),
            (0.1, 900, 2)
        );
        assert_eq!(transit.offered_by, italy);
        // And the Italian offer cannot be answered by Italy.
        assert!(talks.answer(id, italy, Reply::Accept, 1).is_err());
        talks.answer(id, swiss, Reply::Reject, 2).unwrap();
        assert!(talks.get(id).is_none());
        // Talks over, so a new request may be made.
        assert!(talks.request(swiss, italy, 0.2, 500, false, 3).is_ok());
    }

    #[test]
    fn talks_that_go_round_too_often_end() {
        let (swiss, italy) = (tag("CHE"), tag("ITA"));
        let mut talks = Diplomacy::default();
        let id = talks.request(swiss, italy, 0.2, 500, false, 1).unwrap();
        let mut turn = italy;
        for _ in 0..MOST_ROUNDS {
            let counter = Reply::Counter {
                share: 0.2,
                payment: 600,
                restricted: false,
            };
            talks.answer(id, turn, counter, 1).unwrap();
            turn = if turn == italy { swiss } else { italy };
            if talks.get(id).is_none() {
                break;
            }
        }
        assert!(talks.get(id).is_none(), "the talks should have ended");
    }

    #[test]
    fn nonsense_terms_and_a_second_request_are_refused() {
        let (swiss, italy) = (tag("CHE"), tag("ITA"));
        let mut talks = Diplomacy::default();
        assert!(talks.request(swiss, swiss, 0.2, 5, false, 0).is_err());
        assert!(talks.request(swiss, italy, 0.0, 5, false, 0).is_err());
        assert!(talks.request(swiss, italy, 1.5, 5, false, 0).is_err());
        assert!(talks.request(swiss, italy, 0.2, -5, false, 0).is_err());
        assert!(talks.request(swiss, italy, 0.2, 5, false, 0).is_ok());
        assert!(talks.request(swiss, italy, 0.3, 5, false, 0).is_err());
        assert!(
            talks.request(italy, swiss, 0.3, 5, false, 0).is_err(),
            "either way round"
        );
    }

    #[test]
    fn a_country_cannot_lend_more_than_nine_tenths_of_its_ports() {
        let italy = tag("ITA");
        let mut talks = Diplomacy::default();
        let first = talks.request(tag("CHE"), italy, 0.5, 1, false, 0).unwrap();
        let second = talks.request(tag("AUT"), italy, 0.5, 1, false, 0).unwrap();
        talks.answer(first, italy, Reply::Accept, 0).unwrap();
        assert!(talks.answer(second, italy, Reply::Accept, 0).is_err());
        talks
            .answer(
                second,
                italy,
                Reply::Counter {
                    share: 0.4,
                    payment: 1,
                    restricted: false,
                },
                0,
            )
            .unwrap();
        talks.answer(second, tag("AUT"), Reply::Accept, 0).unwrap();
        assert!((talks.lent(italy).0 - 0.9).abs() < 1e-4);
    }

    #[test]
    fn either_party_can_end_an_agreement_but_only_the_offerer_withdraws_an_offer() {
        let (swiss, italy) = (tag("CHE"), tag("ITA"));
        let mut talks = Diplomacy::default();
        let id = talks.request(swiss, italy, 0.2, 5, false, 0).unwrap();
        assert!(talks.end(id, italy, 0).is_err(), "they have to answer it");
        talks.end(id, swiss, 0).unwrap();
        let id = talks.request(swiss, italy, 0.2, 5, false, 0).unwrap();
        talks.answer(id, italy, Reply::Accept, 0).unwrap();
        talks.end(id, italy, 0).unwrap();
        assert!(talks.get(id).is_none());
        assert!(talks.end(id, italy, 0).is_err());
    }
    #[test]
    fn opinions_start_at_nothing_are_slow_to_move_and_drift_back() {
        let (usa, can) = (tag("USA"), tag("CAN"));
        let mut talks = Diplomacy::default();
        assert_eq!(talks.opinion(can, usa), 0.0);
        talks.campaign(usa, can, Some(Campaign::Improve));
        for week in 0..52 {
            talks.tick_week(week * 7);
        }
        let after_a_year = talks.opinion(can, usa);
        // A little over seven points in a year, less what drifts back: nowhere near overnight.
        assert!(after_a_year > 3.0 && after_a_year < 8.0, "{after_a_year}");
        // Worsening is faster than improving.
        talks.campaign(usa, can, Some(Campaign::Worsen));
        for week in 0..52 {
            talks.tick_week((52 + week) * 7);
        }
        assert!(talks.opinion(can, usa) < 0.0);
        // With no campaign it drifts back towards nothing by itself.
        talks.campaign(usa, can, None);
        let low = talks.opinion(can, usa);
        for week in 0..52 {
            talks.tick_week((104 + week) * 7);
        }
        assert!(talks.opinion(can, usa) > low);
        // What the holder thinks is its own: the other way round is untouched.
        assert_eq!(talks.opinion(usa, can), 0.0);
        // And it never leaves the scale.
        talks.shift_opinion(can, usa, -1000.0);
        assert_eq!(talks.opinion(can, usa), -100.0);
    }

    #[test]
    fn an_embargo_costs_the_embargoed_countrys_opinion_more_the_more_it_cuts() {
        let (usa, can, mex) = (tag("USA"), tag("CAN"), tag("MEX"));
        let mut talks = Diplomacy::default();
        talks.impose_embargo(usa, can, true, false, 0).unwrap();
        talks.impose_embargo(usa, mex, true, true, 0).unwrap();
        assert_eq!(talks.opinion(can, usa), -EMBARGO_HIT);
        assert_eq!(talks.opinion(mex, usa), -EMBARGO_HIT_BOTH);
        assert!(EMBARGO_HIT_BOTH > 2.0 * EMBARGO_HIT);
        // Widening one costs the difference only.
        talks.impose_embargo(usa, can, false, true, 1).unwrap();
        assert_eq!(talks.opinion(can, usa), -EMBARGO_HIT_BOTH);
        assert!(
            talks.impose_embargo(usa, can, true, true, 1).is_err(),
            "already in force"
        );
        assert!(talks.impose_embargo(usa, usa, true, false, 0).is_err());
        assert!(talks.impose_embargo(usa, can, false, false, 0).is_err());
        // The embargoed country has done nothing to the other.
        assert_eq!(talks.opinion(usa, can), 0.0);
        // It keeps costing while it stands.
        let before = talks.opinion(mex, usa);
        for week in 0..20 {
            talks.tick_week(week * 7);
        }
        assert!(talks.opinion(mex, usa) < before + 20.0 * (DRIFT - EMBARGO_DRAG_BOTH) + 0.01);
    }

    #[test]
    fn what_an_embargo_blocks_is_the_direction_it_names() {
        let (usa, can) = (tag("USA"), tag("CAN"));
        let mut talks = Diplomacy::default();
        // The United States will not sell to Canada.
        talks.impose_embargo(usa, can, true, false, 0).unwrap();
        assert!(talks.blocked(usa, can));
        assert!(!talks.blocked(can, usa));
        talks.lift_embargo(usa, can, 1).unwrap();
        // The United States will not buy from Canada.
        talks.impose_embargo(usa, can, false, true, 1).unwrap();
        assert!(talks.blocked(can, usa));
        assert!(!talks.blocked(usa, can));
        // Both ways.
        talks.impose_embargo(usa, can, true, true, 2).unwrap();
        assert!(talks.blocked(usa, can) && talks.blocked(can, usa));
        // It is the embargoing country's to lift, and nobody else's.
        assert!(talks.lift_embargo(can, usa, 3).is_err());
    }

    #[test]
    fn an_embargo_ends_the_transit_agreements_between_the_two_and_none_can_be_made_while_it_stands()
    {
        let (swiss, italy) = (tag("CHE"), tag("ITA"));
        let mut talks = Diplomacy::default();
        let id = talks.request(swiss, italy, 0.2, 5, false, 0).unwrap();
        talks.answer(id, italy, Reply::Accept, 0).unwrap();
        talks.impose_embargo(italy, swiss, true, false, 1).unwrap();
        assert!(talks.get(id).is_none());
        assert!(talks.request(swiss, italy, 0.2, 5, false, 2).is_err());
        assert!(talks.request(italy, swiss, 0.2, 5, false, 2).is_err());
    }

    #[test]
    fn an_embargo_is_lifted_by_negotiation_for_money_and_a_promise() {
        let (usa, can) = (tag("USA"), tag("CAN"));
        let mut talks = Diplomacy::default();
        // There is nothing to talk about with no embargo.
        assert!(talks.propose_release(can, usa, 100, 365, 0).is_err());
        talks.impose_embargo(usa, can, true, true, 0).unwrap();
        assert!(
            talks.propose_release(can, usa, 100, 99_999, 0).is_err(),
            "twenty years at most"
        );
        let id = talks.propose_release(can, usa, 100, 365, 0).unwrap();
        assert!(talks.release(id).unwrap().awaits(usa));
        assert!(
            talks
                .answer_release(id, can, ReleaseReply::Accept, 0)
                .is_err(),
            "not their turn"
        );
        talks
            .answer_release(
                id,
                usa,
                ReleaseReply::Counter {
                    payment: 500,
                    guarantee_days: 730,
                },
                0,
            )
            .unwrap();
        assert!(talks.release(id).unwrap().awaits(can));
        let paid = talks
            .answer_release(id, can, ReleaseReply::Accept, 10)
            .unwrap()
            .expect("something is to be paid");
        assert_eq!((paid.payer, paid.holder, paid.payment), (can, usa, 500));
        assert!(talks.embargo(usa, can).is_none());
        // And Canada has promised not to embargo the United States for two years.
        assert_eq!(talks.guaranteed_until(can, usa), Some(740));
        assert!(talks.impose_embargo(can, usa, true, false, 100).is_err());
        assert!(
            talks.impose_embargo(can, usa, true, false, 800).is_ok(),
            "the promise is kept for two years, not longer"
        );
        // The United States made no such promise.
        assert!(talks.impose_embargo(usa, can, true, false, 100).is_ok());
    }

    #[test]
    fn talks_about_a_release_end_when_the_embargo_is_lifted_or_rejected() {
        let (usa, can) = (tag("USA"), tag("CAN"));
        let mut talks = Diplomacy::default();
        talks.impose_embargo(usa, can, true, false, 0).unwrap();
        let id = talks.propose_release(can, usa, 100, 365, 0).unwrap();
        talks
            .answer_release(id, usa, ReleaseReply::Reject, 0)
            .unwrap();
        assert!(talks.release(id).is_none());
        let id = talks.propose_release(can, usa, 100, 365, 0).unwrap();
        // The embargoing country can simply let go of its own embargo, and the talks are moot.
        talks.lift_embargo(usa, can, 1).unwrap();
        assert!(talks.release(id).is_none());
        // The offer can be taken back by whoever made it.
        talks.impose_embargo(usa, can, true, false, 2).unwrap();
        let id = talks.propose_release(can, usa, 100, 365, 2).unwrap();
        assert!(talks.end_release(id, usa, 2).is_err());
        talks.end_release(id, can, 2).unwrap();
    }
    #[test]
    fn dislike_cuts_what_a_country_will_deal_and_like_adds_nothing() {
        assert_eq!(dealings(50.0), 1.0);
        assert_eq!(dealings(0.0), 1.0);
        assert!((dealings(-40.0) - 0.5).abs() < 1e-6);
        assert_eq!(dealings(-100.0), LEAST_DEALT);
        assert!(dealings(-10.0) > dealings(-30.0));
    }

    #[test]
    fn trade_warms_and_competition_sours_and_embargoes_say_why() {
        let (usa, can) = (tag("USA"), tag("CAN"));
        let mut talks = Diplomacy::default();
        // A little trade is forgotten, a great deal of it is not.
        for week in 0..52 {
            talks.trade_tie(usa, can, 5.0);
            talks.tick_week(week * 7);
        }
        let little = talks.opinion(can, usa);
        let mut talks = Diplomacy::default();
        for week in 0..52 {
            talks.trade_tie(usa, can, 400.0);
            talks.tick_week(week * 7);
        }
        let lots = talks.opinion(can, usa);
        assert!(lots > little + 2.0, "{little} {lots}");
        assert_eq!(talks.opinion(usa, can), lots, "it warms both");
        // Goods that hurt sour only the one that is hurt.
        talks.friction(can, usa, 1.0);
        assert!(talks.opinion(can, usa) < lots - 0.2);
        assert_eq!(talks.opinion(usa, can), lots);
        // An embargo that says why keeps it, and says it in the notice.
        talks
            .impose_embargo_because(
                usa,
                can,
                false,
                true,
                0,
                Reason::Protect(GoodId(3)),
                "to protect its wheat",
            )
            .unwrap();
        assert_eq!(
            talks.embargo(usa, can).unwrap().reason,
            Reason::Protect(GoodId(3))
        );
        assert!(
            talks
                .notices_for(can)
                .any(|notice| notice.text.contains("to protect its wheat"))
        );
    }
}
