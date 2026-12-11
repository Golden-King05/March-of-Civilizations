//! The settings of one game.
//!
//! A setting is a switch for the campaign being played, not for the program: it is kept in the game's own
//! state, saved with it, and a different game can have it the other way. The list here is what the game
//! settings window shows; each one says what it is and whether it can be changed once the campaign has begun.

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
    pub fn label(self) -> &'static str {
        match self {
            Setting::EndDate => "The campaign ends on its end date",
            Setting::DisputedCountries => "Disputed countries",
            Setting::Tastes => "Tastes: taboos, fixations and fads",
            Setting::Taxes => "Taxes",
            Setting::ExpandedGoods => "Goods",
            Setting::CountryAi => "Country AI",
        }
    }

    /// For a setting that is a choice between two modes rather than a switch: what each is called, as
    /// (when off, when on).
    pub fn modes(self) -> Option<(&'static str, &'static str)> {
        match self {
            Setting::ExpandedGoods => Some(("Good types", "Expanded goods")),
            _ => None,
        }
    }

    /// What turning it on does, and what turning it off does instead.
    pub fn description(self) -> &'static str {
        match self {
            Setting::EndDate => {
                "On, the campaign stops at the scenario's own end date. Off, it keeps running past it."
            }
            Setting::DisputedCountries => {
                "On, Somaliland, Kosovo and Palestine start as countries of their own. Off, each is folded \
                 into the country that claims it: Somalia, Serbia and Israel."
            }
            Setting::Tastes => {
                "On, peoples and faiths refuse some goods and crave others, and crazes come and go: the \
                 Amish keep their lamps. Off, everyone buys alike."
            }
            Setting::Taxes => {
                "On, every country takes a share of every wage and every building's profit into its \
                 treasury. Off, it takes nothing."
            }
            Setting::CountryAi => {
                "On, every country nobody plays runs its own economy: it builds what will earn the most, \
                 sets what each building makes and how it is worked, and pulls down what loses money. Off, \
                 they only keep what they have."
            }
            Setting::ExpandedGoods => {
                "Good types (the default): a select number of goods, each of which comes in types: there is \
                 meat, and some of it is pork. Expanded goods: every type is a good of its own, so there is \
                 beef, pork, chicken, venison and turkey, each with its own price. It is realistic, and it \
                 means producing them all to keep their prices steady."
            }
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
        let mut labels: Vec<&str> = Setting::ALL.iter().map(|s| s.label()).collect();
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
