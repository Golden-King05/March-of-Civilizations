# Sub-provinces

A **sub-province** is a part of a province. Sub-provinces have no effect on the game and cannot be clicked in
play. They exist so that a piece of a province can later become something of its own (a city that goes
independent, say) without the map needing a province drawn for it in advance.

## Files

Like provinces, they are authored artwork plus a table (`assets/map/`):

- `subprovinces.png` — same size as `provinces.png`. Each sub-province is a unique RGB colour; black means "no
  sub-province here".
- `subprovinces.csv` — `hex,name,province`. `hex` is the sub-province's colour, `province` is the hex of the
  province it belongs to.

Both files are optional. A sub-province lies inside its parent: pixels outside it are reported as stray and
ignored when loading, and the editor will not paint them. A province with no sub-provinces listed counts as one
sub-province (itself).

## The starter map

`cargo run --release -p moc-tools --bin generate-subprovinces -- --places <ne_10m_populated_places.geojson>`
gives every city of 500,000 or more its own sub-province in the province it stands in (at most five per
province, an ellipse about 8 + 12·√(millions) km across), plus a "Rest of <province>" part for what is left.
That is about 1,760 sub-provinces over some 820 provinces. It is a starting point, to be repainted in the editor.

## Editing

The map editor has a **Sub-provinces** tab. 💧 Pick selects a province (and the sub-province under the pointer),
🖌 Paint and 🧹 Erase work with the brush radius, ➕ adds a part, 🗑 deletes one, and names are edited in place.
Undo and redo work. Everything is saved with the other files.

## The game's map mode

**Sub-provinces** colours each sub-province in its own colour over the province map, so the cuts can be seen.

## The split rule

How much a sub-province takes when it is split off depends on how many parts the province is cut into:
**one of five takes a fifth** of the province's people (tribal people included), buildings (idle and working, by
production mode), schooling and age mix, stock levels, land and deposit pools, local goods and peoples mix.
Each split takes 1/n of what is *left*, so splitting parts off one at a time gives equal parts, and whole things
(people, buildings) are shared with a running carry so the parts always add up exactly.

- `crates/moc-core/src/subdivision.rs` — `fraction`, `take`, `Share`, `split_pools`.
- `GameState::split_province(parent, child, subs, pools)` moves the share to the child plot, moves its market
  cohort to the new owner if the owner differs, and sets the owner. It is tested in
  `crates/moc-core/tests/subdivision.rs`.

## Not done yet

Nothing in a running game turns a sub-province into a province or a country yet. That needs new province ids
beyond the hierarchy, a hierarchy and UI update, and an event that decides when it happens; the split rule above
is what that event will call.
