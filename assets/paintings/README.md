# Paintings

The pictures behind the title screen (`crates/moc-app/src/ui/paintings.rs`). Every one is a painting, or a print, by an
artist who died more than a hundred years ago, so the works are in the public domain, and each is a photograph of the
flat original, which adds no new copyright of its own (*Bridgeman Art Library v. Corel*). The copies were fetched from
Wikimedia Commons and scaled to 1920 pixels across.

`paintings.tsv` lists them, a line to each: file, title, artist, year and the Wikipedia page the credit in the corner of
the screen opens. To add one, put the picture here and add a line.

A painting that shows nudity carries the word `mature` after its page. The title screen shows those only to a player
who has said, on first start or in Settings → Game, that they are 18 or older (`Behaviour::allows_adult_content`).
