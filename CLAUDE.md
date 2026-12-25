# March of Civilizations: notes for Claude

A Rust grand strategy game in the spirit of Victoria. Crates: `moc-core` (simulation, data), `moc-map`/`moc-geo`
(map and geometry), `moc-render` (wgpu renderer), `moc-app` (the game: window, UI, sessions, AI), `moc-editor` (map
editor), `moc-tools`, `moc-launcher` (versions and updates). Design notes live in `docs/`; read the one for the area
you touch (`docs/interface.md` for anything on screen).

This file is what must never be forgotten. Read it at the start of a session.

---

## 1. Interfaces: the rules (every screen, panel, window and popup)

**Anything the player sees or clicks goes through the interface system in `crates/moc-app/src/ui/`. There are no
exceptions and no one-off styles.** A new window drawn with raw `egui::Button`s, hard-coded colours, or its own fonts
is a bug even if it works.

### What the system is for

The interface exists so a player who has never seen the game can find what they need, read what they find, and trust
what they click. It must be **usable first** (clear hierarchy, one obvious thing to do, nothing hidden that a player
needs), **good looking second** (consistent, stylised, never default-egui grey), and **consistent always** (the same
thing looks and behaves the same everywhere). The player called the old UI "very confusing"; the rebuild's whole point
is to prevent that coming back.

### The pieces (use them; extend them rather than bypass them)

- `ui/theme.rs`: three whole looks, `Kind::{BrassInk, Parchment, Modern}`, chosen by `Choice::{Auto, Fixed}`
  (`Auto`: 1836 campaign → Parchment, 2016 → Modern, menus → Brass & ink). A look is colours, heading face, corner
  radius and shadow. **Never write a colour literal in a screen.** Ask the theme: `theme::text()`, `text_dim()`,
  `accent()`, `accent_hi()`, `on_accent()`, `panel()`, `panel_raised()`, `panel_sunken()`, `border()`, `danger()`,
  `warn()`, `good()`, `info()`, `rounding()`. Fonts: `theme::display(size)` (headings), `strong(size)`, `prose(size)`;
  Inter and Caladea are bundled in `assets/fonts`. A new colour need means a new palette entry in all three looks.
- `ui/kit.rs`: the components. `panel_frame`, `framed`, `card`, `rule`, `panel_header`, `section`, `tabs`, `stat_row`,
  `kpi`, `pill`, `button_primary`, `button_danger`, `button_icon`, `empty_note`, `bar`, `rail_button`,
  `rail_divider`. If a screen needs a thing the kit lacks (a new row type, a new kind of button), **add it to the kit**
  and use it from there, so the next screen gets it for free.
- `ui/icons.rs`: painted icons (no image files). Add an `Icon` variant and a painter; do not use emoji or text glyphs.
- `ui/commandbar.rs` + `ui/hud.rs`: the shell. A top bar (menu, nation, treasury, date, speed), a left icon rail
  (Country, People, Market, Trade, Diplomacy, Build, Tech) that opens one panel at a time, a map-mode pill at the foot
  of the free map. **New features that need a screen get a rail entry or a tab of an existing panel, not a floating
  window**, unless they are modal (settings, save, confirm).
- `ui/settings.rs` + `src/settings.rs` + `src/audio.rs`: the program's Settings window (see §3). the game settings window (the
  gear under the country list) is a different thing: switches for the campaign about to be played, saved with the game.
- `ui/paintings.rs`: the title screen slideshow. `moc-core/src/i18n.rs` + `assets/lang/`: the translation registry (rule 13). `ui/gallery.rs`: the Art Gallery (search, period and style filters, whole-picture view) opened from the chip under the credit.

### Rules that keep it consistent

1. **Look-proof.** Every screen must read correctly in all three looks. Test with at least Parchment (light) and one dark
   look. Text on a light fill must be dark: `widgets.active.fg_stroke` stays `text` (egui's `strong()` uses it), never
   `on_accent`.
2. **Map is separate from the interface look.** `MapChoice` (Match, Classic, Old chart, Graphite, Realistic) and the
   terrain shading toggle are independent of the panel look. A new map style is an entry in `theme::map_style` /
   `relief_style`, shown in Settings → Interface.
3. **Settings are persisted and listed in the Settings window.** A new player preference (a look, a volume, a key, a
   toggle) is not finished until it is: a field in the right struct (`Interface`, `Volumes`, `settings::Settings`), saved
   and read back with a default for anything missing, shown in the right tab of `ui/settings.rs`, applied through an
   `Action`, covered by a parse/round-trip test, and described in `docs/interface.md`. Per-campaign switches are
   game settings, not program settings.
4. **Actions, not mutation.** Screens never change game or app state directly. They push an `ui::Action` (enum in
   `ui/mod.rs`) and `App::apply` does it. A screen function takes read-only data plus `&mut Vec<Action>`. This is also
   what makes screens testable.
5. **Floating `Area`s and the map.** The map click handler asks `egui_wants_pointer_input()`; an `Area` stuck over the
   map swallows map clicks. Prefer panels (`Panel::left/top/bottom`); use `Area` sparingly and check clicks through it.
6. **Every screen that draws must be tested** by running it through `egui::Context::run_ui` in a unit test, and the test
   must call `theme::install(&ctx)` first, or egui panics with "FontFamily::Name("strong") is not bound to any fonts".
   Run two passes (egui lays out on the second what it measured on the first). Assert it pushes no `Action` unasked.
7. **Keyboard and controller.** Nothing hard-codes a key or a button. Game input goes through `settings::Bind` /
   `Keys`; add a `Bind` variant, its keyboard default, its **controller default** (`pad_default`, `None` only if it
   truly has none), its label and its file name, and handle it in `App::run_bind` (or `MapInput::hold` for moving and
   zooming). Escape (menu) and backquote (console) are fixed. Keys listed in `settings::KEY_NAMES` are the rebindable
   ones. A new screen must also work with only a controller: the second stick is a pointer, the click button clicks,
   the D-pad tabs between widgets (`App::pad_pressed`), so use ordinary egui widgets and never rely on hover alone or
   on right-click alone for something a player must reach.
8. **Text.** Short, plain, player-facing words. Say what a thing does, not how it is built. Empty states say why they are
   empty (`kit::empty_note`). No jargon from the code in the UI.
9. **Window sizing.** A tabbed window keeps one height across its tabs (`set_min_height`) so it does not jump and so
   click targets stay put. Windows that are anchored centre grow in both directions: that moves everything when a tab's
   height changes.
10. **Text size and scale.** The player can scale the whole interface 75–200 % (`Graphics::ui_scale` via
    `ctx.set_zoom_factor`). Never size anything in a way that overflows the screen at 200 %; clamp fixed widths to the
    screen (the title card does).
11. **Colour is never the only signal, and colours are adapted.** Colourblind mode (Settings → Accessibility) adapts
    every colour for protanopia, deuteranopia, tritanopia or achromatopsia (`moc_render::colour_vision`, daltonisation).
    So: UI colours come from the theme (already adapted); a colour that comes from game data (a country's, a people's, a
    category's) must go through `theme::adapt(...)`; any new GPU colour conversion must go through
    `colour_vision::adapt_linear`; and a state shown by colour (good/bad, shortage, owner) also needs a second cue
    (a sign, a word, a shape, a label). New colour-coded features get a test or a look at all four kinds.
12. **Docs.** A new screen or setting updates `docs/interface.md` (and the README's current-state list when the player
    would notice).
13. **Text goes through the translation registry. No exceptions.** Every word a player can read (labels, buttons,
    tooltips, notes, errors, names of things, enum names shown on screen) is a **whole phrase in `assets/lang/en.tsv`**
    (id, context for the translator, English) and is asked for with `tr!("area.screen.thing")` /
    `tr!("id", name = value)` / `tr_plural!("id", n)` (`use moc_core::{tr, tr_plural};`). Never write a player-facing
    string literal in code, never glue sentences together from pieces (a translator needs the whole sentence with
    `{placeholders}`), never use a phrase's English as its key. The context column says where it is shown and what it
    does. Plural phrases are `id.one` + `id.other`. Run `cargo run -p moc-tools --bin i18n -- check` (the gate runs the
    same check as a test) and `i18n audit` (lists literals not yet converted). **The console, its commands and
    replies, logs, panics, the map editor and the developer tools are English only, always, like code: they are never
    translated and never put in the registry**; a file says `//! i18n-exempt: why`, a line says `// no-tr: why`.
    Numbers and dates a player reads go through `moc_core::i18n` (`number`, `integer`, `count`, `signed`, `percent`,
    `date_long`), never `format!`. Names and descriptions in the data CSVs are phrases too, generated into
    `assets/lang/en_data.tsv`: **after changing a name or description in a data file run
    `cargo run -p moc-tools --bin i18n -- sync`** (`check` fails if it is stale). **A new language lists the font keys of
    its scripts in the last column of `assets/lang/languages.tsv`** (every script has a Noto font in
    `assets/fonts/scripts/`; table in `docs/translation.md`). Details in `docs/translation.md`.

### Checklist when adding any interface

- [ ] Uses theme accessors and kit components only (no colour literals, no raw styled widgets)
- [ ] New reusable piece went into `kit.rs` / `icons.rs`, not into the screen
- [ ] Looks right in Parchment, Brass & ink and Modern; legible at 75 % and 200 %
- [ ] Reaches the player through the shell (rail entry / tab / modal), not a stray floating window
- [ ] Changes state only through an `Action`
- [ ] Any preference is persisted with defaults, shown in Settings, tested, documented
- [ ] Any key is a `Bind`, rebindable and listed in Settings → Controls
- [ ] A unit test draws it with `theme::install`; `docs/interface.md` updated
- [ ] Every player-visible word is a phrase in `assets/lang/en.tsv` with context, used through `tr!` (rule 13); `i18n check` is clean
- [ ] Looked at in a real screenshot (see §4) in at least two looks

---

## 2. Working rules for this repository

- **Branch:** develop on `claude/modern-day-2016` and push only there. **Never push `main` or `release` unless the user
  explicitly says so** (a push to `release` publishes a dev build). Do not open PRs unless asked.
- **Gate before every push:** `RUSTFLAGS="-D warnings" cargo test --workspace --no-fail-fast`, then `cargo fmt --check`.
  Both must be clean. `-D warnings` makes dead code, unused `mut` and unused imports fail the build. Commit locally while
  the gate runs; push only when it passes.
- **Commit trailers:** end every commit message with
  `Co-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>` and
  `Claude-Session: https://claude.ai/code/session_01AG4bhkeZUtJr6UZGzUjran`.
- **GitHub:** use `gh api` REST only (GraphQL is refused). Never send the user's email or personal details to outside
  services. Use a generic, polite User-Agent for downloads.
- **Never delete the user's files.** Only delete what you generated. Stop only processes you started.
- **Finish what is asked, in the order the user gave.** The user keeps a queue; new asks are added to its end unless they
  say otherwise. Track it with tasks.
- **Christian content:** if it ever comes up, present it from the standpoint of Jehovah's Witnesses (the user is one).
- Long cargo runs: start them in the background and wait for their `EXIT=` line; do not poll with short sleeps. A
  "completed" notice for a wrapper shell is not the gate finishing.
- Disk is limited (the `target` directory is huge). If a write fails with "no space", delete `target/debug/incremental`,
  `target/release` and your temporary downloads. Check `df -h /home` before big downloads.
- Run `cargo fmt -p <crate>` before relying on string edits to code: formatting changes the text you match against.

## 3. How the program's settings work (do not reinvent)

- One **Settings** button (title menu and game menu) → `ui/settings.rs`, eight tabs: Interface, Sound, Graphics, Controls,
  Controller, Accessibility, Game, Language. Each change is an `Action` (`SetInterface`, `SetMapChoice`, `SetTerrain`, `SetVolumes`, `SetGraphics`,
  `SetBehaviour`, `SetLanguage`, `Rebind`, `ClearBind`, `RebindPad`, `ClearPad`, `RebindAxis`, `SetPad`, `ResetKeys`, `SkipTrack`) applied and saved by `App`.
- Files in the data directory (`moc_core::data_root()`; on Linux the folder name is lower-case,
  `~/.local/share/marchofcivilizations`): `interface.txt` (look, map, terrain), `audio.txt` (volumes), `settings.txt`
  (frame cap, vsync, full screen, UI scale, pause-when-unfocused, pan/zoom speed, `language = en`, `key.<bind> = A, Left`). All are
  `name = value` lines; anything missing or unreadable keeps its default so a hand-edited file never stops the game.
- Frame cap: `settings::next_frame_at` + `about_to_wait` (`WaitUntil`), vsync through `GpuContext::set_vsync`
  (`Fifo` / `AutoNoVsync`), full screen through `window.set_fullscreen(Borderless)`.
- **Music:** `assets/music/music.tsv` lists each file once with the playlists it is on (`title`, `game`, or both). A
  track on both lists plays on across the menu → campaign change. Only music has content yet; effects and interface
  volumes are kept for later. `audio::Music` is silent and harmless with no sound device (CI and the sandbox have none).
  Music files are public-domain Musopen recordings converted to Ogg Vorbis (rodio `vorbis` feature; symphonia has no
  Opus). Linux builds need `libasound2-dev` (already in the workflows).
- **Paintings:** `assets/paintings/paintings.tsv` (file, title, artist, year, Wikipedia page, then `mature` if it shows
  nudity and `region:<europe|north_america|south_america|africa|asia|oceania>`, which **every painting needs**; a test
  wants at least five of each region, and the title screen leans ×1.5 towards the region of the capital of the country
  last played, remembered in `title_region.txt`);
  public-domain works only, scaled to 1920 px wide. Credit bottom-right opens the Wikipedia page. **A painting that
  shows nudity must be marked `mature`**. See the age gate just below. `MOC_PAINTING=<file>` pins one painting for screenshots.

### Adding paintings (do it this way, it takes minutes, not hours)

1. **Fetch with `tools/fetch-paintings.py`**, not by guessing Commons file names. `wiki` mode takes Wikipedia *article*
   names (the lead image of the article is the painting) and downloads the 1920 px copy straight from
   `upload.wikimedia.org/.../thumb/.../1920px-<file>` (instant). `met` mode searches the Met Open Access API
   (`/public/collection/v1.1/search`; v1 was retired) for public-domain works and downloads the full image. Never use
   `commons.wikimedia.org/wiki/Special:FilePath/...?width=` or the Commons search API in bulk: they answer 429 (as an HTML
   page that looks like a file) after a few calls and made earlier batches take hours.
2. **Look at every picture** (contact sheet with `montage`): a lead image is sometimes the painter's portrait or a
   detail; Met scans often have a black or paper border (crop 3-8 %, `-gravity center -crop 95%x95%+0+0`); triptychs
   (Bosch) need the middle panel cropped; a portrait (taller than the screen) needs `focus:` so the face shows.
3. Scale to 1920 px wide (`convert ... -resize '1920x>' -strip -interlace Plane -quality 82`), put the file in
   `assets/paintings/`, and add a row to `paintings.tsv`: file, title, artist, year, Wikipedia page (check it returns
   200; use the artist's page if the work has no article), then `region:<...>`, `style:<...>` (keys in `Style`, `ui/paintings.rs`; **every painting needs one**), `mature` if it shows nudity,
   `focus:0.3` for portraits, and `fit` for a very wide picture (a fresco) that must not be cropped: it is shown whole with bars.
4. Public domain only: the artist died over 100 years ago (or it is an old print, drawing or fresco). Twentieth-century
   artists (e.g. Japanese ink painters who died in the 1950s) are not.
5. Run `cargo test -p moc-app -- paintings`: it checks every row has a region and a file, each region has at least five,
   and the famous nudes are marked `mature`.

### The age gate (18+ content)

The player is asked once, on first start, "Are you 18 or older?" (`ui::settings::age_prompt`, worded in general terms
on purpose), and can change it in Settings → Game. The answer is `Behaviour::adult` (`Some(true)`, `Some(false)` or
`None` for unasked). **Anything meant for adults only (nudity in art, and any future mature feature or text) must be
gated by `settings.behaviour.allows_adult_content()`**; unasked counts as not an adult. Do not add a new ad-hoc check,
and do not name the specific content in the prompt; add the gate at the feature and mark data rows (like `mature` in
`paintings.tsv`) so the filter is data-driven.

### Colour vision

`crates/moc-render/src/colour_vision.rs` holds the maths (Machado 2009 matrices, hue-to-lightness for achromatopsia) and
the one global setting; `Interface { colourblind, vision }` persists it (`interface.txt`). The theme's `palette_for`
adapts every palette colour and swaps the four status colours (good/warn/danger/info) for Okabe-Ito sets. Changing it
re-uploads the map's colours (the `map_look` tuple in `App::redraw` includes the vision). The realistic map's photo
raster is not adapted (only the tint over it is); that is a known gap, as is the lack of second cues in some older
colour-only indicators (e.g. the shortage dots, the pause button's colour).

### Controllers and joysticks

`pad.rs` wraps `gilrs`: standard pads report named buttons and axes; an unmapped joystick or flight stick reports raw
numbered ones (`PadButton::Raw`, `PadAxis::Raw`), bound by pressing the button or moving the axis when Settings →
Controller asks. Sticks, the D-pad, triggers and the click button are translated in `App::process_pads` into map pan and
zoom (`MapInput::set_analog`/`hold`), a virtual pointer (`pad_cursor`, drawn by `draw_pad_pointer`, fed to egui as
`PointerMoved`/`PointerButton` events) and Tab/Enter key events for menus. Linux builds need `libudev-dev`. **It cannot
be tested against real hardware in the sandbox**; the pure parts (bindings, dead zones, hat edges, map input) are unit
tested, and a real pad should be tried when one is at hand.

## 4. Looking at the game (screenshots)

- Harness: `/tmp/claude-0/drive.sh "<steps file>"` (xvfb 1600×900 + lavapipe). It lives in `/tmp`, so it may be gone in a
  new session; recreate: run `target/debug/march-of-civilizations` under `xvfb-run` with
  `VK_ICD_FILENAMES=/usr/share/vulkan/icd.d/lvp_icd.json WGPU_BACKEND=vulkan`, drive with `xdotool`, capture with
  `import -window root`. Steps: `click X Y`, `rclick`, `move`, `wait`, `shot NAME`, `type`, `key`, `scroll`.
- Layout shifts move button coordinates; take a first screenshot, read coordinates off it, then script the clicks.
  Hover (`move`) before a click. A heavy sim at high speed starves frames and drops clicks: select tabs before starting
  the clock.
- Settings are read from the data directory at start, so you can pre-seed `interface.txt` / `settings.txt` to test a look
  or scale.

## 5. Lessons learned

- egui `strong()` takes `fg_stroke`; keep it the body text colour or strong text goes pale on light looks.
- `directories` lower-cases the app folder on Linux, so the data path is lower-case.
- Under `-D warnings`, anything unused fails. Modules that are taken up screen by screen (`theme`, `kit`, `icons`) carry
  `#![allow(dead_code)]` with a comment saying why.
- Closure captured by `run_ui` is `FnMut`: do not move a captured `String`/`Option<String>` into a call; clone it.
- Layout tricks: right-aligned date in a top bar needs `Layout::top_down(Align::Max)`; a card's width needs margin
  headroom in a wider font (Modern is wider than the serif looks).
- Wikimedia: `Special:FilePath/<name>?width=2000` works but rate-limits hard (HTTP 429 returns an HTML page that looks like
  a file, so check `file` says JPEG). Pace 20+ s apart, retry after a minute, and expect some guessed filenames to 404.
- The Internet Archive "Musopen Collection as FLAC" is Public Domain Mark; FLACs are large (60–140 MB each), encode to
  Ogg Vorbis q1.5 (about 4–6 MB a track) and delete the FLACs.
- Heavy sim tests are slow (a full moc-app test run is about a minute); the full workspace gate takes several minutes.
- Natural Earth rasters (public domain) back the relief: `relief_shade.jpg` and `relief_colour.jpg` in `assets/map`.
- Economy findings to revisit when the user asks: wheat demand flips weekly because household food demand is split by
  points-per-price with tier gating and unmade goods soak demand; potato/cassava yields are far below real calories
  per hectare (extraction.csv); the start's mix of buildings does not match what people buy (farm gluts beside
  shortages), so paying only for what sells leaves about a quarter fewer at work and the world is about half fed.
- Each good has a value (`Catalogue::base_value`, cost-plus for made goods) that price moves around with the square
  root of scarcity; a workplace is paid only for the share sold last week and unspent money is lent on.

## 6. Buildings: building, building subtype, production methods

**Use this wording exactly: "building subtype"** (not "type", "variant", "kind" or "specialisation") in docs, in
player-facing text, in data file names, in code names and comments for new code, and when talking to the user. The user
asked for this to be written down.

The user's own words: "we have a building and then types so for mine we may have Mine: Iron mine, Cobalt mine, Uranium
mine. All diffrent subtypes. And switching between them is possible (of course with resource dependent buildings only if
the resource is there) but each has a construction level and how long it takes to build and switching between two uses
takes time no matter what. Each building subtype can carry shares or personal production methods to that type?"

- **Building** → **building subtype** → **production methods**. Mine → Iron mine, Cobalt mine, Uranium mine.
- Every building subtype has its own construction cost and build time, and its own bill of materials (`materials.csv`;
  a pyramid: nothing may need what only it can make, `docs/materials.md`).
- Switching subtype is possible (a resource-dependent one only where the resource is) and **always takes time**.
- Production methods are **shared** by all subtypes of a building, or **personal** to one.
- A method may cost construction to put in (`build` in `modes.csv`); the building works on meanwhile.
- The player's new buildings follow **assumed preferences** (their usual mine form and methods), which Settings → Game
  can turn off.
- Mine is one building: open pit or underground follows from how the deposit can be reached.
- Bakery is one building: its subtypes are neighbourhood and industrial. The bread is what it bakes, and changing
  bread is much quicker than changing subtype.
