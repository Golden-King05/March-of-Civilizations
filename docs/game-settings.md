# Game settings

Switches for **one game**, not for the program. They live in the game's own state (`GameState`), are saved with
it, and a different game can have them the other way round. The list is `moc_core::Setting`
(`crates/moc-core/src/settings.rs`), and each setting says what it is and whether it can only be changed
before the campaign has begun.

| Setting | On | Off | Changeable once begun? |
|---|---|---|---|
| Goods | good types: one good per kind of thing | expanded goods: every type is a good of its own (`docs/expanded-goods.md`) | no: it decides which goods the world is built from |
| The campaign ends on its end date | stops at the scenario's end date | runs on past it | yes |
| Disputed countries | Somaliland, Kosovo and Palestine start as countries | each folded into its claimant | no: it decides how the world is built |
| Tastes | peoples and faiths have taboos, fixations and fads (`docs/tastes.md`) | everyone buys alike | yes |
| Taxes | countries tax wages and profit (`docs/taxes.md`) | they take nothing | yes |
| Country AI | every country nobody plays builds, sets and works its buildings and pulls down what loses (`docs/country-ai.md`) | they only keep what they have | yes |

## Where to find them

A new campaign opens with nobody in charge (see the README, "Choosing a nation"). Under the country list at the
top right are three round buttons; the middle one, a gear, opens the **Game settings** window in the middle of the
screen. Everything behind it is dimmed and cannot be reached, and a click outside it, Escape, or Done closes it.
The other two buttons are not built yet.

Changing *Goods* or *Disputed countries* builds the world again, which takes a few seconds (the expanded goods are read the first time they are asked for); the other switches
you have set stay as they were. The window does not offer it once a nation has been chosen.

## Adding one

Add a variant to `Setting`, a field on `GameState` (with a `#[serde(default = "default_on")]` so an old save
has it on) and a branch in `GameState::setting` and `set_setting`, then use the field where it should change
what the game does. The window lists whatever is in `Setting::ALL`.

## Not done yet

The dimmed backdrop is a dimming, not a blur: blurring the map would need a pass in the renderer.
