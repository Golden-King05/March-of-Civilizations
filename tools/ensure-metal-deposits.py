#!/usr/bin/env python3
"""Makes sure no country is held back by its deposits from mining as much metal as its own people could ever want.

There is no trade in the game yet, so a country can only smelt what it digs. A country that wants more iron than it
has deposits to dig can never have enough, however many mines anybody builds. This tops up the common metals (the
four that go into metalware: iron, copper, zinc and bauxite for aluminium) until the deposits a country has could
yield twice what its people ask for today, if every one of them were worked.

How much people ask for is what the 2016 world was seen to want: a little under four tenths of a unit a week of each
metal for every million people (the United States wants 118 a week of each). How much a deposit yields is the
mine's yield, then the smelter's: a slot of iron makes about half a unit of iron a week.

It only adds: a province that has a deposit of a metal is left alone, and nothing hand-placed is touched. Where a
country has too few provinces to hold what it would need (a size of ten each is the most there is) it gets as much
as they hold. Which provinces are the same every time: the people's provinces first, in the order a hash of the
province gives, so that a mine has people to staff it.

Run from the repository root, and again after anything that changes a country's people or deposits; it changes
nothing that is already enough. `--check` changes nothing and fails if anything would be added.
"""
import collections
import csv
import hashlib
import io
import os
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
MAPS = os.path.join(ROOT, "assets", "map")

# Units of each metal a week that one person in a million wants, as the 2016 world showed it.
WANT_PER_MILLION = 0.365
# How much more than that the deposits must be able to give.
HEADROOM = 2.0
# Metal made per slot of deposit worked each week: the mines' yield, and the smelter's metal from a unit of ore.
YIELD_PER_SLOT = {"iron": 0.85 * 0.6, "copper": 0.8 * 0.35, "zinc": 1.0 * 0.5, "bauxite": 1.0 * 0.22}
MOST_PER_PROVINCE = 10
# A province this small has too few people to staff a mine, and is filled last.
STAFFED = 500
NOTE = "Added so mines can scale with the country's own demand (tools/ensure-metal-deposits.py)."


def rows(name):
    with open(os.path.join(MAPS, name), encoding="utf-8", newline="") as handle:
        return list(csv.DictReader(line for line in handle if not line.startswith("#")))


def main():
    check = "--check" in sys.argv
    provinces = {r["hex"]: r for r in rows("provinces.csv")}
    country_of_state = {r["key"]: r["country"] for r in rows("states.csv")}

    def country(hex_):
        return country_of_state.get(provinces[hex_]["state"], "")

    people = collections.defaultdict(int)
    where = collections.defaultdict(list)
    for r in rows("population.csv"):
        if r["hex"] in provinces and provinces[r["hex"]]["water"] == "0":
            count = int(r["pop_2016"] or 0)
            people[country(r["hex"])] += count
            where[country(r["hex"])].append((r["hex"], count))
    held = collections.defaultdict(lambda: collections.defaultdict(int))   # metal -> country -> slots
    present = set()
    for r in rows("province_deposits.csv"):
        if r["hex"] in provinces:
            present.add((r["hex"], r["good"]))
            held[r["good"]][country(r["hex"])] += int(r["size"])

    added = []
    for metal, per_slot in YIELD_PER_SLOT.items():
        for tag, count in sorted(people.items()):
            if not tag or count <= 0:
                continue
            wanted = HEADROOM * WANT_PER_MILLION * count / 1e6
            need = int(wanted / per_slot + 0.999) - held[metal][tag]
            if need <= 0:
                continue
            order = sorted(
                (h for h, _ in where[tag] if (h, metal) not in present),
                key=lambda h: (
                    dict(where[tag])[h] < STAFFED,
                    hashlib.sha1(f"{metal}{h}".encode()).hexdigest(),
                ),
            )
            for hex_ in order:
                if need <= 0:
                    break
                size = min(MOST_PER_PROVINCE, need)
                added.append((hex_, metal, size, "", NOTE))
                need -= size
    print(f"{len(added)} deposits to add", file=sys.stderr)
    if check:
        sys.exit(1 if added else 0)
    if not added:
        return
    path = os.path.join(MAPS, "province_deposits.csv")
    out = io.StringIO()
    writer = csv.writer(out, lineterminator="\n")
    for row in added:
        writer.writerow(row)
    with open(path, encoding="utf-8", newline="") as handle:
        text = handle.read()
    if not text.endswith("\n"):
        text += "\n"
    with open(path, "w", encoding="utf-8", newline="") as handle:
        handle.write(text + out.getvalue())


if __name__ == "__main__":
    main()
