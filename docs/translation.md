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

`audit` looks for strings in the player-facing crates (`moc-app`, `moc-launcher`) that read as words for a person and
are not routed through `tr!`. It is a net with holes; the rule is what matters. A file whose text is for developers
(the console) says `//! i18n-exempt: why` at the top, and one line can say `// no-tr: why`.

## Testing a layout and finding what is not converted

Start the game with `MOC_PSEUDO=1` and choose **Test language (marked English)** in Settings → Language. Every phrase from
the registry is shown with its letters marked and padded by a third (`[Nëw Gámé~~~]`), so text that is *not* marked has
not been routed through the registry, and any layout that breaks on longer words shows up.

## What is not yet in the registry

This is the first stage: the machinery, and the screens converted so far (the main menu, new game and load game, the
Settings window, the age question, the Art Gallery, the painting credit). `i18n audit` lists the rest by file. Still to
do after that:

* **Data text**: names and descriptions that come from the data files and the rules (goods, buildings, technologies,
  countries, peoples, languages, scenario descriptions). They will become phrases with ids generated from the data
  (`good.wheat.name`).
* **Dates and numbers**: month names, thousands separators and the like are formatted in code and need a rule for each
  language.
* **Fonts**: Inter and Caladea cover Latin, Greek and Cyrillic. Chinese, Japanese, Korean, Arabic, Hebrew, Thai and
  Indic scripts need fonts added and, for right-to-left languages, mirrored layouts.
* The **map editor** and the **console** are for the people who make the game and stay in English.
