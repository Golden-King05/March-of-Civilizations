# Tastes: taboos, fixations, fads and disfavours

What peoples and faiths will not buy, cannot get enough of, and are taken with for a while. A taste
changes what a country's households ask for; nothing else about the economy is special-cased.

|               | lasts         | against a good | for a good   |
|---------------|---------------|----------------|--------------|
| **permanent** | for good      | **taboo**      | **fixation** |
| **temporary** | a few months  | **disfavour**  | **fad**      |

- **Taboo.** A group will never consume the good. It belongs to a culture or a religion and never
  goes away. The Old Order Amish will not have electricity in their homes; that is a tenet of the
  faith, not a habit of the people, so it is written against the religion `old_order_amish`.
- **Fixation.** The group puts the good first, always: they feed themselves, then buy this, then spend
  what is left on everything else they want. A Greek, a lover of olive oil, still buys what any other
  person does; the oil just comes right after food, before any other want, however poor they are.
  They also buy a little more of it than their neighbours (`strength`).
- **Fad.** A fixation that comes and goes. It builds, holds and fades; while it lasts, even people
  who would never have eaten the thing (or eat a little) buy more and more of it, and put it first.
- **Disfavour.** A taboo that comes and goes: a good out of fashion, bought less while it lasts. (The
  name is easy to change: it is `Kind::Disfavour` and the word in `tastes.csv`.)

A taste belongs to a **group**: a culture (`culture:amish`), a religion (`religion:old_order_amish`)
or everybody (`everyone`).

## Religion

A person's religion is not stored. It follows from their culture: `culture_religions.csv` says what
share of each culture follows each faith, and a province's people are a mix of cultures, so a faith's
share of a province is the sum over its cultures. Only the Old Order Amish are written so far, as the
framework; every other faith is data to add.

## Files (`assets/culture/`)

```text
religions.csv          key,name,description
culture_religions.csv  culture,religion,share
tastes.csv             kind,scope,group,good,strength,start,rise_weeks,hold_weeks,fall_weeks,note
```

`strength` is how much more is bought, at its height for a fad (`0.5` is half as much again), or how
much less for a disfavour (`1` is none). A taboo has none. A fad or disfavour listed in the file begins on
its `start` date and takes `rise_weeks` to reach its height (default 8), `hold_weeks` there (26) and
`fall_weeks` to fade (26). The loader checks every culture, religion, kind and number, and a test checks that
every good named is one households buy.

## How it is applied

Each week, for each country, the shares of its people that each taste touches are worked out from the
peoples of its provinces (`Tastes::appetites`, in `crates/moc-core/src/taste.rs`). The result, the
country's `Appetites`, is told to its market, which applies it where it works out what households want
(`Market::apply_appetites`):

- A taboo takes its group's share off what the country asks for. Where the good is a food, the energy it
  would have given comes from the foods nobody refuses, so a people that gives up a food is not left hungry.
- A liking is a taste for a good, and it is never harsh: it takes nothing away from anything else. The share
  of the people who have it buy *all* they want of it in a stage of their own right after their food, ahead
  of heating, clothing and every luxury; the rest of what they want is bought after, as it always was. The
  amount is also multiplied (`strength`), and a **craving** adds *servings* on top, among the luxuries. The
  craving is what lets a fad put a food on tables that never had it: a multiplier on nothing is nothing. A
  serving of a food is a twenty-fifth of a person's weekly food energy; of anything else a quarter of what the
  need it answers asks for.
- Electricity is a need that is bought where homes are wired, province by province, so a taboo on it stops
  the people who keep it from being wired at all. They buy lamp goods instead, as any unlit home does.
- People in two groups are taken as independent in each.

Only the modern campaign knows who lives where, so only it has tastes.

A taste on a kind of a good (`olive_oil`) is a taste on cooking oil until goods are expanded, and on olive oil
alone once they are (`docs/expanded-goods.md`). `tastes.csv` ships with the Greek fixation for olive oil.

## Sources: the pork in meat

Goods that are made of something keep track of what from. A pasture of pigs makes meat, and so does a pasture
of cattle or sheep, and the meat is one good sold at one price: but each week the market records how much of
it came from each source (`Market::sources_of`; only what a specialised building makes is counted, so it is
known for meat, milk, wool, leather and the like, and not for a loaf of bread).

A taboo may be on one source of a good, written `good:source` in `tastes.csv`: `meat:pigs` is the pork in meat.
The people with the taboo still want meat, and can have all of it that did not come from pigs:

> Ten meat, five of it beef and five of it pork. A people who will not take the pork want eight, and can have five.
> Everyone else wants two and has all they want. Three of the ten could not be sold.

How it is shared out each week (`Market::ration_sources`): each such people, the strictest first, takes what
it wants from what it may have; then everyone else, and buildings that use the good, take what is left. When
somebody went short while some was left over, what was left over is `Quote::unsold`; it is not counted as
supply when the price is set, because what is scarce is what the people who went short can have. So meat gets
dearer where a great many people will not take the pork, even with pork to spare. Hover the supply and demand of
a good in the market panel to see where it came from and how much could not be sold.

Only taboos can name a source. Whether a source really makes the good is checked by a test (`pigs` makes meat,
nothing makes wheat from pigs). The Muslim pork taboo is written (`islam`, `meat:pigs`), but no culture is yet
listed as following Islam, so it touches nobody until `culture_religions.csv` says who does.

## In a game

```text
fad <good> [group] [strength]         start a craze today (strength 2 by default)
disfavour <good> [group] [strength]   put a good out of fashion (0.8 by default)
trends                                list the fads and disfavours, and how strong each is today
tastes                                list the taboos and fixations
```

Fads and disfavours are saved with the game; the taboos and fixations are read from the files again when it
loads. A fashion that has come and gone is dropped.

## Not done yet

- No religion but the Old Order Amish is written, and only their one taboo. Religious and cultural taboos and
  fixations for the rest of the world are data to add (and a place to show them in the province's page).
- Nothing starts a fad by itself yet. They are put in the file by hand or started from the console; something
  that decides when the world takes to a thing belongs in an events system.
- Which cultures are Muslim, and what share of each, is not written (the pork taboo is waiting for it).
- A source taboo is shared out for the country as a whole, one people at a time, and a person in two such peoples is counted in
  each. It does not follow a people through its tier and its budget, or into the nutrition of one class: that still sees only
  what could be sold.
- The effect is on what a country's households ask for as a whole; it does not yet follow one group through its
  tier and its budget.
