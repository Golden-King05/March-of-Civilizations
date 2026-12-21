# Translation

The game is being made ready to be translated. Nothing is translated yet; English is the only language. This note is how
the pieces fit, and what to do when text is added.

## Phrases, not words

Text is not kept word by word or by number. A **phrase** is a whole label or sentence, kept with a note of where it is
shown and what it does, so a translator sees what they are translating. All of them are in one file, the **registry**,
`assets/lang/en.tsv`: a line to each phrase, three columns separated by tabs:

| column | what it is |
| --- | --- |
| `id` | where it is kept: `area.screen.thing`, lower case, with dots and underscores (`menu.new_game`) |
| `context` | where it is shown and what it does, for the translator |
| `English` | the text, with `{placeholders}` for what the game fills in |

A tab or line end inside a text is written `\t` or `\n`. The first part of the id is the **area** of the game
(`menu`, `settings`, `gallery`, ...), which is how progress is reported by area.

## In the code

```rust
use moc_core::{tr, tr_plural};

ui.label(tr!("settings.graphics.fullscreen"));                    // a phrase
ui.label(tr!("loadgame.delete_ask", name = save_name));            // with {name} filled in
ui.label(tr_plural!("gallery.count", paintings.len()));            // gallery.count.one / .other, {n} filled in
```

* An id that is not in the registry shows as the id itself, and the check below fails.
* Never build a sentence from pieces. Put the whole sentence in the registry with placeholders, so that a translator can
  put the words in the order their language needs.
* A name that is shown to the player (a style of painting, a look of the interface) is a phrase too: give the enum a
  `label()` that returns `tr!("style.baroque")`, with one literal id to a match arm.
* Plural phrases have one phrase to each form: `id.one` and `id.other` in English. A language with other forms
  (`few`, `many`, or only `other`) says so in `languages.tsv` and adds the forms it needs.

## Languages

`assets/lang/languages.tsv` lists the languages: code, the language's name in itself (`Deutsch`), and its plural rule
(`one_other`, `french`, `other` or `slavic`). Each language has `assets/lang/<code>.tsv`: a line to each phrase it has
translated, `id`, the translation and a short fingerprint of the English it was made from. A player can also put their
own `languages.tsv` and `<code>.tsv` in a `lang` folder in the data directory.

* If a language has no translation for a phrase, the English is shown.
* If the English of a phrase changes after it was translated, the fingerprint no longer fits: the phrase counts as
  **outdated**, still shown, until someone reads it again and the fingerprint is renewed.
* A translation with other `{placeholders}` than the English is **invalid**, and is not used.

A language is judged by how many phrases are *translated* (current), *outdated*, *invalid* and *missing*, in all and by
area. That is shown in Settings → Language, and by the tool.

## The tool

```text
cargo run -p moc-tools --bin i18n -- report            how far each language has got, by area
cargo run -p moc-tools --bin i18n -- check             the registry and the code agree (the gate runs this too)
cargo run -p moc-tools --bin i18n -- audit [--list]    text in the code not yet in the registry
cargo run -p moc-tools --bin i18n -- template de       a file for a translator: every phrase with its context and English
```

`check` fails if the code asks for an id the registry lacks, if a registry phrase is asked for by nothing (it is dead),
if a plural phrase lacks a form, or if a language file names a phrase that is not in the registry.

`audit` looks for strings in the player-facing crate (`moc-app`) that read as words for a person and
are not routed through `tr!`. It is a net with holes; the rule is what matters. A file whose text is for developers
(the console) says `//! i18n-exempt: why` at the top, and one line can say `// no-tr: why`.

## Testing a layout and finding what is not converted

Start the game with `MOC_PSEUDO=1` and choose **Test language (marked English)** in Settings → Language. Every phrase from
the registry is shown with its letters marked and padded by a third (`[Nëw Gámé~~~]`), so text that is *not* marked has
not been routed through the registry, and any layout that breaks on longer words shows up.

## Names and descriptions (data text)

The names and descriptions that come from the data files (goods and their kinds, expanded goods, how a building is set
to work, income tiers, technologies, peoples, languages, religions, the notes on tastes) are phrases too. They are
**generated** into `assets/lang/en_data.tsv` from the CSV files, with ids made from the data (`good.wheat.name`,
`good.wheat.description`, `tech.<key>`, `good_category.grain`). Never edit that file by hand:

```
cargo run -p moc-tools --bin i18n -- sync     rewrite en_data.tsv after changing a name or description in a CSV
```

`check` fails if `en_data.tsv` is stale, and a test checks that the code asks for each kind of data text by the id the
generator writes. The loaders ask `i18n::data(id, english)` as they read the files, so a translated name replaces the
file's English; a phrase with no translation falls back to the file's English. Because the text is read when the data
loads, changing the language shows the new names in the next campaign that is started or loaded. Coverage on the
Language tab and in `i18n report` counts the interface and the data text together.

## Numbers and dates

Never format a number or a date by hand for a player. Ask `moc_core::i18n`: `number(value, decimals)`, `integer`,
`count` (a whole number with grouping), `signed` (always with a sign), `percent`, and `date_long(date)` (the month's
name comes from the `date.month.1` ... `date.month.12` phrases and the order from `date.long`). Each language says in
`assets/lang/languages.tsv` which decimal separator and which group separator it uses (the group column is kept
exactly, because it is often a thin or no-break space; `none` means no grouping). English is the default.

## Fonts for every script

Inter and Caladea, with Noto Sans and Noto Serif behind them, are built in and cover Latin (including Icelandic,
Vietnamese, Turkish, Maltese, Welsh, Sami, the African alphabets and the rest), Greek and Cyrillic. Every other script has
a Noto font in `assets/fonts/scripts/`, listed in `fonts.tsv` (see `assets/fonts/README.md`): 85 files, about 37 MB,
read from disk only when a language that needs them is chosen.

A language names its scripts in the last column of `languages.tsv`, as font keys, first one tried first. Choosing the
language reads those fonts and puts them behind the built-in ones (`Action::SetLanguage` → `App::apply_fonts` →
`theme::set_script_fonts`); a key the manifest lacks is skipped and logged, so the game still starts. The first key
decides which glyph shape a Han character gets, so a Japanese language lists `jpan` before anything else.

| Language | fonts column | Language | fonts column |
|---|---|---|---|
| Arabic, Persian, Pashto, Kurdish (Sorani), Uyghur | `arab` | Urdu | `aran,arab` |
| Hebrew, Yiddish | `hebr` | Hindi, Marathi, Nepali, Sanskrit | `deva` |
| Bengali, Assamese | `beng` | Punjabi (Gurmukhi) | `guru` |
| Gujarati | `gujr` | Odia | `orya` |
| Tamil | `taml` | Telugu | `telu` |
| Kannada | `knda` | Malayalam | `mlym` |
| Sinhala | `sinh` | Thai | `thai` |
| Lao | `laoo` | Khmer | `khmr` |
| Burmese | `mymr` | Tibetan, Dzongkha | `tibt` |
| Georgian | `geor` | Armenian | `armn` |
| Amharic, Tigrinya | `ethi` | Dhivehi | `thaa` |
| Chinese, simplified | `hans` | Chinese, traditional (Taiwan) | `hant` |
| Cantonese, Hong Kong | `hant_hk` | Japanese | `jpan` |
| Korean | `kore` | Mongolian (in Mongolia) | none (Cyrillic) |
| Greek, Russian, Ukrainian, Bulgarian, Serbian | none | Icelandic, Vietnamese, Turkish, Polish, ... | none |

Right to left and joined scripts work: egui reorders Arabic and Hebrew and joins the Arabic letters, and the Indic, Thai,
Khmer and Burmese vowel signs and conjuncts draw in the right places (checked in a running game with Arabic, Hebrew,
Hindi, Thai, Chinese, Japanese, Korean, Bengali, Tamil, Georgian, Armenian, Amharic, Khmer and Burmese). Mirroring the
*layout* for right-to-left languages (panels on the right, rail on the right) is not done.

## The console and developer tools are English only

The developer console (the backquote), its commands and replies, the logs, panics, the map editor, the launcher's
developer output and the tools in `moc-tools` are **always English**. They are for the people who make the game, as code
is, and are never translated, so they are not in the registry. A file of such text says `//! i18n-exempt: why` at its
top (`ui/console.rs`, `session.rs`), and a single line says `// no-tr: why`. What a player sees in the world (map-mode
names, "Idle", province names) is still in the registry.

## What is not yet in the registry

* **Country and province names**: they are proper names and are left as the data has them.
* **The launcher** is a separate program that does not use the game's registry; it stays English for now.
* **Mirrored layout** for right-to-left languages (the text itself is already right to left).
* Dates inside save files and timestamps are written in a fixed English/ISO form on purpose.
