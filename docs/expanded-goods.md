# Expanded goods

A game is played with one of two ways of keeping goods, chosen in the game settings before a nation is picked
(the gear under the country list; see `docs/game-settings.md`). It cannot be changed once the campaign has begun,
because it decides which goods the world is built from, and a save remembers which it was played with.

## Good types (the default)

A select number of goods, each of which comes in types. A pasture of pigs and a pasture of cattle both make
*meat*: one good, one price. Where it came from is remembered, so that a people who will not take pork can only
have the meat that is not pork (`docs/tastes.md`, "Sources: the pork in meat").

## Expanded goods

Every type becomes a good of its own. There is beef and pork and mutton and chicken and turkey and venison and
more, each with its own price, its own producers and its own buyers: cow's milk, sheep's milk and goat's milk;
hen eggs and duck eggs; cowhide and pigskin and deerskin; sheep wool and Andean wool; beaver pelts and sable fur.
Cooking oil becomes olive, palm, coconut, sunflower and soybean oil; tallow becomes beef and mutton tallow, lard,
bear grease, duck fat and goose fat; ivory becomes elephant, hippo and walrus ivory; horn becomes cattle horn, antler,
antelope horn and rhino horn. Whale oil comes from the same thing whatever the animal, so it stays one good.

It is more realistic, and it is more to look after: to keep the price of all of them steady you have to make all
of them (and, once there is trade, buy what you do not), because everyone who wanted meat wants a bit of each, and
whichever is scarce gets dear.

## Cooking oil

In good types every oil that is cooked with is one good, *cooking oil*. An oil press is still set to olives, or
palms, or coconuts, and each is pressed from its own crop, but what comes out is cooking oil, and the oil it was is
only remembered (so a people could refuse palm oil with a taste on `cooking_oil:palm_oil`). `assets/economy/kinds.csv`
lists the kinds: in good types they are hidden, and in expanded goods they are goods again and cooking oil is hidden.
Linseed oil is paint, not food, and is a good of its own in both. Fats from animals (tallow) work as meat does, from
`outputs.csv`.

## How it is built

`assets/economy/expanded_goods.csv` says what each good that is made of several things becomes: `source`
(the animal a building is specialised to, or `*` for all the others), `product` (`meat`), and the new good's
key, name and description. Several sources may become one good: deer, elk, reindeer and antelope are all
venison. `Catalogue::load_expanded` reads the usual catalogue and then `Catalogue::expanded` splits it:

- New goods are added **after** the old ones, so every good keeps its place.
- What a building specialised to a source makes becomes the good of that source (pigs make pork and pigskin).
- What people need, eat or wear is carried over to every good the old one became: clothing wants every kind of
  hide, wool and fur; the meat in a diet is every kind of meat, as nourishing as meat was.
- A homestead sells the meat of the animals kept where it stands, in the same proportions.
- A kind in `kinds.csv` is hidden until goods are expanded, and the product it is made into is hidden after.
- A good that was split completely is **hidden**: plain meat is in the catalogue but not sold, wanted or shown.
- A taste on a good is a taste on everything it became (a craze for meat is a craze for all of it), and a taboo on
  the pork in meat is a taboo on pork.

## Not done yet

- **Crops.** The goods that are crops are already goods of their own here (wheat, rice, olives, sunflowers), and
  nothing in the data makes one crop out of several, so nothing is split. Varieties of a crop (several beans, several
  grapes) would be new goods that fields can be set to, with where they grow, and are content still to be written.
- Whale oil, musk and the rarer goods that come from several animals are not split.
- There is no trade between countries yet, so a country that grows no venison has none.
