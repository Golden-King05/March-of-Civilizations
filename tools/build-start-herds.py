#!/usr/bin/env python3
"""Adds the livestock a 2016 campaign begins with to assets/economy/start_industry_2016.csv.

Pastures are sized to the real herds: the FAO's live animal stocks for 2016 (FAOSTAT, Crops and livestock
products, CC BY-NC-SA 3.0 IGO), by country, one pasture to about 150,000 cattle or their equal in smaller
animals. They go where the climate keeps the animal (or `herds_kept.csv` says the country does anyway), first on the farmland the fields have left (favouring the
land least good for crops) and then among the fields, as mixed farms do in China or India, and no further than
the people there could staff.

Run it after tools/build-start-industry.py, which writes the rest of the file. It replaces any pasture rows.

    python3 tools/build-start-herds.py
"""

import argparse
import collections
import csv
import io
import math
import os
import subprocess
import sys
import zipfile

FAO_URL = ("https://bulks-faostat.fao.org/production/"
           "Production_Crops_Livestock_E_All_Data_(Normalized).zip")
# The FAO names countries its own way; this file gives them the three-letter tags the map uses.
NAMES_URL = "https://raw.githubusercontent.com/owid/energy-data/master/owid-energy-data.csv"
ALIASES = {
    "United States of America": "United States", "Russian Federation": "Russia", "Viet Nam": "Vietnam",
    "Iran (Islamic Republic of)": "Iran", "Türkiye": "Turkey", "Bolivia (Plurinational State of)": "Bolivia",
    "Venezuela (Bolivarian Republic of)": "Venezuela", "United Republic of Tanzania": "Tanzania",
    "Democratic Republic of the Congo": "Democratic Republic of Congo", "Côte d'Ivoire": "Cote d'Ivoire",
    "Republic of Korea": "South Korea", "Democratic People's Republic of Korea": "North Korea",
    "Lao People's Democratic Republic": "Laos", "Syrian Arab Republic": "Syria", "China, mainland": "China",
    "China, Taiwan Province of": "Taiwan", "Republic of Moldova": "Moldova", "Czechia": "Czechia",
    "United Kingdom of Great Britain and Northern Ireland": "United Kingdom", "North Macedonia": "North Macedonia",
    "Netherlands (Kingdom of the)": "Netherlands", "Timor-Leste": "East Timor", "Cabo Verde": "Cape Verde",
    "Eswatini": "Eswatini", "Micronesia (Federated States of)": "Micronesia (country)",
    "Brunei Darussalam": "Brunei",
}
# The FAO's animal, the game's, and how many of them one pasture stands for.
ANIMALS = [
    ("Cattle", "cattle", 150_000), ("Buffalo", "water_buffalo", 150_000), ("Sheep", "sheep", 1_500_000),
    ("Goats", "goats", 1_500_000), ("Swine / pigs", "pigs", 500_000), ("Chickens", "chickens", 15_000_000),
    ("Camels", "camels", 150_000), ("Horses", "horses", 200_000), ("Ducks", "ducks", 15_000_000),
    ("Geese", "geese", 8_000_000), ("Turkeys", "turkeys", 5_000_000),
]
LABOUR_SHARE = 0.4


def fetch(url, path):
    if not os.path.exists(path):
        print("fetching", url, file=sys.stderr)
        subprocess.run(["curl", "-sSL", "--fail", "-g", "-m", "900", "-o", path + ".part", url], check=True)
        os.replace(path + ".part", path)
    return path


def table(path, comment=True):
    with open(path, encoding="utf-8", newline="") as handle:
        lines = (line for line in handle if line.strip() and not (comment and line.startswith("#")))
        return list(csv.DictReader(lines))


def allocate(total, weights, caps):
    """Splits `total` whole buildings among places by weight, none above its cap; leftovers by largest remainder."""
    parts = {key: 0 for key in weights}
    left = total
    while left > 0:
        live = [key for key in weights if parts[key] < caps[key] and weights[key] > 0]
        if not live:
            break
        weight = sum(weights[key] for key in live)
        share = {key: left * weights[key] / weight for key in live}
        given = 0
        for key in live:
            give = min(int(share[key]), caps[key] - parts[key])
            parts[key] += give
            given += give
        if given == 0:
            for key in sorted(live, key=lambda key: (-share[key], key))[:left]:
                parts[key] += 1
                given += 1
        left -= given
    return {key: value for key, value in parts.items() if value > 0}


def main():
    root = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--assets", default=os.path.join(root, "assets"))
    parser.add_argument("--cache", default=os.path.join(root, ".start-industry"))
    args = parser.parse_args()
    os.makedirs(args.cache, exist_ok=True)
    maps = os.path.join(args.assets, "map")
    path = os.path.join(args.assets, "economy", "start_industry_2016.csv")

    provinces = {row["hex"]: row for row in table(os.path.join(maps, "provinces.csv"), comment=False)}
    country_of_state = {row["key"]: row["country"] for row in table(os.path.join(maps, "states.csv"), comment=False)}
    people = {row["hex"]: int(row["pop_2016"] or 0) for row in table(os.path.join(maps, "population.csv"))}
    land = {row["hex"]: int(row["land"] or 0) for row in table(os.path.join(maps, "province_resources.csv"))}
    farming = {row["hex"]: row for row in table(os.path.join(maps, "province_farming.csv"))}
    jobs = {row["building"]: int(row["jobs"] or 0)
            for row in table(os.path.join(args.assets, "economy", "buildings.csv"))}

    with open(path, encoding="utf-8", newline="") as handle:
        lines = handle.read().split("\n")
    comments = [line for line in lines if line.startswith("#")]
    body = [line for line in lines if line and not line.startswith("#")]
    head, rows = body[0], list(csv.reader(body[1:]))
    rows = [row for row in rows if row[1] != "pasture"]

    land_left = dict(land)
    jobs_left = {hex_: LABOUR_SHARE * count for hex_, count in people.items()}
    for hex_, building, _good, count, *_ in rows:
        if building == "field":
            land_left[hex_] = land_left.get(hex_, 0) - int(count)
        jobs_left[hex_] = jobs_left.get(hex_, 0) - int(count) * jobs.get(building, 0)

    names = {}
    for row in table(fetch(NAMES_URL, os.path.join(args.cache, "owid-energy.csv")), comment=False):
        if row["iso_code"] and not row["iso_code"].startswith("OWID"):
            names[row["country"]] = row["iso_code"]
    items = {item for item, _, _ in ANIMALS}
    heads = collections.defaultdict(float)
    with zipfile.ZipFile(fetch(FAO_URL, os.path.join(args.cache, "fao-crops.zip"))) as archive:
        member = next(name for name in archive.namelist() if name.endswith("All_Data_(Normalized).csv"))
        with archive.open(member) as raw:
            for row in csv.DictReader(io.TextIOWrapper(raw, encoding="utf-8")):
                if row["Year"] != "2016" or row["Element"] != "Stocks" or row["Item"] not in items:
                    continue
                iso = names.get(ALIASES.get(row["Area"], row["Area"]))
                if iso and row["Value"]:
                    scale = 1000 if row["Unit"].startswith("1000") else 1
                    heads[(iso, row["Item"])] += float(row["Value"]) * scale

    homes = collections.defaultdict(list)
    for hex_, province in provinces.items():
        if land.get(hex_, 0) > 0 and hex_ in farming:
            homes[country_of_state.get(province["state"], "")].append(hex_)

    totals = collections.Counter()
    short = collections.Counter()
    herds = []
    # The big animals first: they are what most needs the room.
    for item, good, per in ANIMALS:
        for iso in sorted(homes):
            count = int(heads.get((iso, item), 0) / per + 0.5)
            if count == 0 and heads.get((iso, item), 0) >= 0.3 * per:
                count = 1
            if count == 0:
                continue
            eligible = [hex_ for hex_ in homes[iso] if good in farming[hex_]["pastures"].split()]
            def hands(hex_):
                return max(0, int(jobs_left.get(hex_, 0) / jobs["pasture"]))

            def settle(placed):
                for hex_, number in placed.items():
                    herds.append([hex_, "pasture", good, str(number), "", ""])
                    land_left[hex_] -= number
                    jobs_left[hex_] -= number * jobs["pasture"]
                    totals[good] += number
                return sum(placed.values())

            # Open ground first.
            weights = {hex_: land_left[hex_] * (1.1 - float(farming[hex_]["arable"] or 0.1))
                       for hex_ in eligible if land_left[hex_] > 0}
            caps = {hex_: min(land_left[hex_], hands(hex_)) for hex_ in weights}
            left = count - settle(allocate(count, weights, caps))
            # The rest live among the fields.
            if left > 0:
                weights = {hex_: float(land.get(hex_, 0)) for hex_ in eligible}
                caps = {hex_: min(land.get(hex_, 0), hands(hex_)) for hex_ in weights}
                left -= settle(allocate(left, weights, caps))
            short[good] += left

    # One row to a province and animal.
    merged = collections.Counter()
    for row in herds:
        merged[(row[0], row[2])] += int(row[3])
    herds = [[hex_, "pasture", good, str(number), "", ""] for (hex_, good), number in merged.items()]
    rows = sorted(rows + herds, key=lambda row: (row[1], row[2], row[0]))
    note = [
        "#",
        "# Herds: the FAO's live animals for 2016 (FAOSTAT, CC BY-NC-SA 3.0 IGO), one pasture to about 150,000 cattle",
        "# or their equal in smaller animals, on open farmland first and then among the fields (tools/build-start-herds.py).",
    ]
    if not any(line.startswith("# Herds:") for line in comments):
        start = comments.index("# Columns") - 1 if "# Columns" in comments else len(comments)
        comments[start:start] = note
    out = io.StringIO()
    csv.writer(out, lineterminator="\n").writerows(rows)
    with open(path, "w", encoding="utf-8", newline="") as handle:
        handle.write("\n".join(comments + [head]) + "\n" + out.getvalue())
    print(f"{sum(totals.values())} pastures: {dict(totals)}", file=sys.stderr)
    print(f"short of room or people: {dict(short)}", file=sys.stderr)


if __name__ == "__main__":
    main()
