//! Pipelines: lines laid between two of a country's provinces, along which liquids and gas go without being hauled.
//!
//! A line is put up in sections, each an ordinary construction job in the province it starts from, and carries
//! nothing until every section of it stands. It runs over land only, through its owner's own provinces.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::country::CountryTag;
use crate::economy::{Building, GoodId};
use crate::industry::IndustryLedger;

/// How far one section of line runs.
pub const SECTION_KM: f32 = 200.0;

/// One line, from the first province of its route to the last.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Pipeline {
    /// The building subtype its sections are: which pipeline it is.
    pub kind: GoodId,
    /// The provinces it runs through, end to end.
    pub route: Vec<u32>,
    pub sections: u32,
}

impl Pipeline {
    pub fn from(&self) -> u32 {
        self.route.first().copied().unwrap_or(0)
    }

    pub fn to(&self) -> u32 {
        self.route.last().copied().unwrap_or(0)
    }

    /// Whether this line runs between these two provinces, either way round.
    pub fn joins(&self, a: u32, b: u32) -> bool {
        (self.from() == a && self.to() == b) || (self.from() == b && self.to() == a)
    }
}

/// How many sections a line `km` long takes.
pub fn sections_for(km: f32) -> u32 {
    ((km / SECTION_KM).ceil() as u32).max(1)
}

/// How many sections each line has standing, in the order of `lines`. Sections standing in a province go to the lines
/// of their kind that start there in the order those were laid, so one torn down stops the newest first.
pub fn standing(
    lines: &[Pipeline],
    industry: &IndustryLedger,
    owner: impl Fn(u32) -> Option<CountryTag>,
) -> Vec<u32> {
    if lines.is_empty() {
        return Vec::new();
    }
    let mut built: BTreeMap<(u32, GoodId), u32> = BTreeMap::new();
    for (plot, building, kind, count) in industry.specialised() {
        if building == Building::Pipeline && owner(plot.province) == Some(plot.owner) {
            *built.entry((plot.province, kind)).or_default() += count;
        }
    }
    lines
        .iter()
        .map(|line| {
            let left = built.entry((line.from(), line.kind)).or_default();
            let taken = (*left).min(line.sections);
            *left -= taken;
            taken
        })
        .collect()
}

/// Which lines carry: those with every section standing whose whole route is still one country's.
pub fn working(
    lines: &[Pipeline],
    industry: &IndustryLedger,
    owner: impl Fn(u32) -> Option<CountryTag>,
) -> Vec<bool> {
    standing(lines, industry, &owner)
        .into_iter()
        .zip(lines)
        .map(|(built, line)| {
            let Some(tag) = owner(line.from()) else {
                return false;
            };
            built == line.sections
                && line
                    .route
                    .iter()
                    .all(|&province| owner(province) == Some(tag))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::industry::Plot;

    #[test]
    fn a_line_takes_a_section_for_every_stretch_of_it() {
        assert_eq!(sections_for(0.0), 1);
        assert_eq!(sections_for(SECTION_KM), 1);
        assert_eq!(sections_for(SECTION_KM + 1.0), 2);
    }

    #[test]
    fn standing_sections_go_to_the_oldest_line_and_a_lost_province_cuts_one() {
        let tag = CountryTag::new("USA").unwrap();
        let other = CountryTag::new("FRA").unwrap();
        let kind = GoodId(7);
        let line = |to: u32| Pipeline {
            kind,
            route: vec![0, 1, to],
            sections: 2,
        };
        let lines = [line(2), line(3)];
        let plot = Plot {
            state: 0,
            province: 0,
            owner: tag,
        };
        let mut industry = IndustryLedger::default();
        industry.place(plot, Building::Pipeline, 3);
        industry.assign(plot, Building::Pipeline, kind, 3);
        assert_eq!(standing(&lines, &industry, |_| Some(tag)), vec![2, 1]);
        assert_eq!(working(&lines, &industry, |_| Some(tag)), vec![true, false]);
        // A province on the way changes hands.
        let owner = |province: u32| Some(if province == 1 { other } else { tag });
        assert_eq!(working(&lines, &industry, owner), vec![false, false]);
    }
}
