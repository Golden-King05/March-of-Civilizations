//! The settings of one game.
//!
//! A setting is a switch for the campaign being played, not for the program: it is kept in the game's own
//! state, saved with it, and a different game can have it the other way. The list here is what the game
//! settings window shows; each one says what it is and whether it can be changed once the campaign has begun.

use crate::tr;

/// One thing that can be turned on or off for a game.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Setting {
    /// Whether the campaign stops at its scenario's end date, or runs on.
    EndDate,
    /// Whether Somaliland, Kosovo and Palestine start as countries of their own.
    DisputedCountries,
    /// Whether peoples and faiths have tastes: taboos, fixations, fads and disfavours.
    Tastes,
    /// Whether countries tax wages and profit.
    Taxes,
    /// Whether what a good is made from is a good of its own: good types (the default), or expanded goods.
    ExpandedGoods,
    /// Whether the countries nobody plays run themselves: build, set what is made and how, and tear down.
    CountryAi,
}

impl Setting {
    /// Every setting, in the order the window lists them.
    pub const ALL: [Setting; 6] = [
        Setting::ExpandedGoods,
        Setting::EndDate,
        Setting::DisputedCountries,
        Setting::Tastes,
        Setting::Taxes,
        Setting::CountryAi,
    ];

    /// The words the settings window uses.
    pub fn label(self) -> String {
        match self {
            Setting::EndDate => tr!("game_setting.end_date"),
            Setting::DisputedCountries => tr!("game_setting.disputed_countries"),
            Setting::Tastes => tr!("game_setting.tastes"),
            Setting::Taxes => tr!("game_setting.taxes"),
            Setting::ExpandedGoods => tr!("game_setting.expanded_goods"),
            Setting::CountryAi => tr!("game_setting.country_ai"),
        }
    }

    /// For a setting that is a choice between two modes rather than a switch: what each is called, as
    /// (when off, when on).
    pub fn modes(self) -> Option<(String, String)> {
        match self {
            Setting::ExpandedGoods => {
                Some((tr!("game_setting.goods_off"), tr!("game_setting.goods_on")))
            }
            _ => None,
        }
    }

    /// What turning it on does, and what turning it off does instead.
    pub fn description(self) -> String {
        match self {
            Setting::EndDate => tr!("game_setting.description.end_date"),
            Setting::DisputedCountries => tr!("game_setting.description.disputed_countries"),
            Setting::Tastes => tr!("game_setting.description.tastes"),
            Setting::Taxes => tr!("game_setting.description.taxes"),
            Setting::CountryAi => tr!("game_setting.description.country_ai"),
            Setting::ExpandedGoods => tr!("game_setting.description.expanded_goods"),
        }
    }

    /// Whether it can only be set before the campaign has begun, because it decides how the world is built.
    pub fn is_fixed_once_begun(self) -> bool {
        matches!(self, Setting::DisputedCountries | Setting::ExpandedGoods)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_setting_says_what_it_is() {
        for setting in Setting::ALL {
            assert!(!setting.label().is_empty());
            assert!(setting.description().len() > 20, "{setting:?}");
        }
        let mut labels: Vec<String> = Setting::ALL.iter().map(|s| s.label()).collect();
        labels.sort_unstable();
        labels.dedup();
        assert_eq!(labels.len(), Setting::ALL.len(), "no two share a label");
    }

    #[test]
    fn only_the_ones_that_build_the_world_are_fixed_once_begun() {
        let fixed: Vec<Setting> = Setting::ALL
            .into_iter()
            .filter(|setting| setting.is_fixed_once_begun())
            .collect();
        assert_eq!(
            fixed,
            vec![Setting::ExpandedGoods, Setting::DisputedCountries]
        );
    }
}
