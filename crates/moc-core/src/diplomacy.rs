//! Agreements between countries: the first of them, **transit access**.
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

    fn tell(&mut self, to: CountryTag, day: u64, text: String) {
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
        day: u64,
    ) -> Result<u32, String> {
        if requester == grantor {
            return Err("a country cannot ask itself".to_owned());
        }
        check_terms(share, payment)?;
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
            status: Status::Proposed { turn: grantor },
            offered_by: requester,
            rounds: 1,
        });
        self.tell(
            grantor,
            day,
            format!(
                "{requester} asks to use {:.0}% of your ports, for {payment} GSC a week.",
                share * 100.0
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
            Reply::Counter { share, payment } => {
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
                transit.offered_by = by;
                transit.rounds += 1;
                transit.status = Status::Proposed { turn: other };
                let text = format!(
                    "{by} offers instead {:.0}% of the ports, for {payment} GSC a week.",
                    share * 100.0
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
    }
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
        let id = talks.request(swiss, italy, 0.2, 500, 1).unwrap();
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
        let id = talks.request(swiss, italy, 0.2, 500, 1).unwrap();
        talks
            .answer(
                id,
                italy,
                Reply::Counter {
                    share: 0.1,
                    payment: 900,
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
        assert!(talks.request(swiss, italy, 0.2, 500, 3).is_ok());
    }

    #[test]
    fn talks_that_go_round_too_often_end() {
        let (swiss, italy) = (tag("CHE"), tag("ITA"));
        let mut talks = Diplomacy::default();
        let id = talks.request(swiss, italy, 0.2, 500, 1).unwrap();
        let mut turn = italy;
        for _ in 0..MOST_ROUNDS {
            let counter = Reply::Counter {
                share: 0.2,
                payment: 600,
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
        assert!(talks.request(swiss, swiss, 0.2, 5, 0).is_err());
        assert!(talks.request(swiss, italy, 0.0, 5, 0).is_err());
        assert!(talks.request(swiss, italy, 1.5, 5, 0).is_err());
        assert!(talks.request(swiss, italy, 0.2, -5, 0).is_err());
        assert!(talks.request(swiss, italy, 0.2, 5, 0).is_ok());
        assert!(talks.request(swiss, italy, 0.3, 5, 0).is_err());
        assert!(
            talks.request(italy, swiss, 0.3, 5, 0).is_err(),
            "either way round"
        );
    }

    #[test]
    fn a_country_cannot_lend_more_than_nine_tenths_of_its_ports() {
        let italy = tag("ITA");
        let mut talks = Diplomacy::default();
        let first = talks.request(tag("CHE"), italy, 0.5, 1, 0).unwrap();
        let second = talks.request(tag("AUT"), italy, 0.5, 1, 0).unwrap();
        talks.answer(first, italy, Reply::Accept, 0).unwrap();
        assert!(talks.answer(second, italy, Reply::Accept, 0).is_err());
        talks
            .answer(
                second,
                italy,
                Reply::Counter {
                    share: 0.4,
                    payment: 1,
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
        let id = talks.request(swiss, italy, 0.2, 5, 0).unwrap();
        assert!(talks.end(id, italy, 0).is_err(), "they have to answer it");
        talks.end(id, swiss, 0).unwrap();
        let id = talks.request(swiss, italy, 0.2, 5, 0).unwrap();
        talks.answer(id, italy, Reply::Accept, 0).unwrap();
        talks.end(id, italy, 0).unwrap();
        assert!(talks.get(id).is_none());
        assert!(talks.end(id, italy, 0).is_err());
    }
}
