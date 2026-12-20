# Paintings

The pictures behind the title screen (`crates/moc-app/src/ui/paintings.rs`). Every one is a painting, or a print, by an
artist who died more than a hundred years ago, so the works are in the public domain, and each is a photograph of the
flat original, which adds no new copyright of its own (*Bridgeman Art Library v. Corel*). The copies were fetched from
Wikimedia Commons and scaled to 1920 pixels across.

`paintings.tsv` lists them, a line to each: file, title, artist, year and the Wikipedia page the credit in the corner of
the screen opens. To add one, put the picture here and add a line.

A painting that shows nudity carries the word `mature` after its page. The title screen shows those only to a player
who has said, on first start or in Settings → Game, that they are 18 or older (`Behaviour::allows_adult_content`).

Every line also names the continent the scene belongs to, as `region:<europe|north_america|south_america|africa|asia|oceania>`.
The title screen leans a little (not a guarantee) towards the region of the capital of the country last played. A
portrait or tall picture can add `focus:<0..1>` (how far down the picture to look, 0 the top), so the face stays on
screen. Fetch new ones with `tools/fetch-paintings.py` (see `CLAUDE.md`).

Every line also names its manner as `style:<key>` (the keys are listed in `Style` in `paintings.rs`; the Art Gallery filters by it).
The period shown in the gallery comes from the year, so keep it as a plain year (`1642`, `c. 1485`, `1884–86`, `c. 1275 BC`).
