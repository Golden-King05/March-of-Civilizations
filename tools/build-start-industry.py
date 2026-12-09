#!/usr/bin/env python3
"""Builds assets/economy/start_industry_2016.csv: the buildings a 2016 campaign begins with.

The table says, province by province, how many of which building stand there and what each is set to
(and how it is worked), modelled on real industry:

  * Renewable power (hydro, wind, solar, geothermal) from the World Resources Institute's Global Power
    Plant Database: every dam, wind farm, solar park and geothermal field in it goes to the province its
    coordinates are in, and each country's total is made to match its real 2016 generation (Our World in
    Data's energy dataset, from the Energy Institute's Statistical Review and Ember).
  * Lumber camps from the FAO's roundwood production in 2016, in the provinces with forest to cut, in
    proportion to how hard each country really works its forests (m3 a km2 of forest, World Bank forest
    area), by the methods its income suggests (chainsaws and replanting in richer countries, axes and part replanting in poorer ones).

Run it from the repository root. It downloads what it needs to a cache folder (default `.start-industry`,
not committed) and needs `locate-provinces` built:

    cargo build --release -p moc-tools --bin locate-provinces
    python3 tools/build-start-industry.py

The sources are all published openly: WRI Global Power Plant Database v1.3 (CC BY 4.0), Our World in Data
energy data (CC BY 4.0), FAOSTAT Forestry (CC BY-NC-SA 3.0 IGO), World Bank Open Data (CC BY 4.0). The
table it writes is the game's: it can be edited by hand, and this script is for rebuilding it.
"""

import argparse
import collections
import csv
import io
import json
import math
import os
import subprocess
import sys
import zipfile

GPPD_URL = "https://raw.githubusercontent.com/wri/global-power-plant-database/master/output_database/global_power_plant_database.csv"
OWID_URL = "https://raw.githubusercontent.com/owid/energy-data/master/owid-energy-data.csv"
FAO_URL = "https://bulks-faostat.fao.org/production/Forestry_E_All_Data_(Normalized).zip"
WB_URL = "https://api.worldbank.org/v2/country/all/indicator/{indicator}?format=json&per_page=20000&date=2014:2016"

# How much one building makes, in average megawatts: a unit of the game's electricity is about eight. It is
# what makes a reactor (150 units a week) about a gigawatt, and a province of a million people (about twelve
# units for its homes) about a hundred megawatts, which is what a million people use at home.
MW_PER_UNIT = 8.0
HOURS_PER_YEAR = 8766.0

# The game's electricity a building makes a week (outputs.csv), by what it is set to.
POWER = {
    "hydropower": ("renewable_power_plant", 40.0),
    "wind": ("renewable_power_plant", 24.0),
    "solar": ("renewable_power_plant", 16.0),
    "geothermal": ("renewable_power_plant", 30.0),
}
# Which GPPD fuel is which, and what the plant does in a year if the database has no figure (capacity factor).
FUELS = {
    "Hydro": ("hydropower", "hydro_electricity", 0.40),
    "Wind": ("wind", "wind_electricity", 0.26),
    "Solar": ("solar", "solar_electricity", 0.15),
    "Geothermal": ("geothermal", None, 0.70),
}
# People a building employs (buildings.csv), and the share of a province's people one kind of industry may
# take: a province cannot staff a power plant out of people it does not have.
POWER_JOBS = 700.0
LABOUR_SHARE = 0.5

# Logging. One camp to this many of a country's forest slots, for a country that fells as hard as the world
# does on average; harder or lighter in proportion.
CAMPS_PER_SLOT = 0.10
CAMP_JOBS = 1200.0
# The regrowth of a forest a week, and the effort a camp puts on it per slot of room (docs/renewable-stocks.md):
# the most a method may take without the forest settling below two fifths.
REGROWTH = 0.010
EFFORT_PER_CAMP_SLOT = 0.05
# (tools, harvest): output, jobs, share put back.
TOOLS = {"hand_tools": (1.0, 1.0), "chainsaws": (2.6, 0.45)}
HARVEST = {"semi_harvesting": (0.7, 0.6), "regenerative": (0.35, 0.97)}

# FAO names that Our World in Data writes differently.
ALIASES = {
    "United States of America": "United States",
    "Russian Federation": "Russia",
    "Viet Nam": "Vietnam",
    "Iran (Islamic Republic of)": "Iran",
    "Türkiye": "Turkey",
    "Bolivia (Plurinational State of)": "Bolivia",
    "Venezuela (Bolivarian Republic of)": "Venezuela",
    "United Republic of Tanzania": "Tanzania",
    "Democratic Republic of the Congo": "Democratic Republic of Congo",
    "Congo": "Congo",
    "Côte d'Ivoire": "Cote d'Ivoire",
    "Republic of Korea": "South Korea",
    "Democratic People's Republic of Korea": "North Korea",
    "Lao People's Democratic Republic": "Laos",
    "Republic of Moldova": "Moldova",
    "Syrian Arab Republic": "Syria",
    "Czechia": "Czechia",
    "Netherlands (Kingdom of the)": "Netherlands",
    "United Kingdom of Great Britain and Northern Ireland": "United Kingdom",
    "China, mainland": "China",
    "Myanmar": "Myanmar",
    "North Macedonia": "North Macedonia",
    "Eswatini": "Eswatini",
    "Timor-Leste": "East Timor",
    "Brunei Darussalam": "Brunei",
}


def run(*command):
    subprocess.run(command, check=True)


def fetch(url, path):
    if not os.path.exists(path):
        print("fetching", url, file=sys.stderr)
        run("curl", "-sSL", "--fail", "-m", "600", "-o", path + ".part", url)
        os.replace(path + ".part", path)
    return path


def table(path, comment=True):
    with open(path, encoding="utf-8", newline="") as handle:
        lines = (line for line in handle if not (comment and line.startswith("#")))
        return list(csv.DictReader(lines))


def number(text):
    try:
        value = float(text)
    except (TypeError, ValueError):
        return None
    return value if math.isfinite(value) else None


def allocate(total, weights, caps):
    """Splits `total` whole buildings among places by weight, none above its cap; leftovers by largest remainder."""
    keys = list(weights)
    parts = {key: 0 for key in keys}
    left = total
    live = [key for key in keys if caps[key] > 0 and weights[key] > 0]
    while left > 0 and live:
        weight = sum(weights[key] for key in live)
        give = {key: left * weights[key] / weight for key in live}
        for key in live:
            parts[key] = min(caps[key], parts[key] + int(give[key]))
        spent = sum(parts.values())
        left = total - spent
        if left <= 0:
            break
        order = sorted(live, key=lambda key: (give[key] - int(give[key]), weights[key]), reverse=True)
        for key in order:
            if left <= 0:
                break
            if parts[key] < caps[key]:
                parts[key] += 1
                left -= 1
        live = [key for key in live if parts[key] < caps[key]]
        if all(int(give[key]) == 0 for key in keys if key in give):
            # nothing is moving: remainders are all that is left, and they are handed out
            if left <= 0 or not live:
                break
    return {key: value for key, value in parts.items() if value > 0}


def main():
    here = os.path.dirname(os.path.abspath(__file__))
    root = os.path.dirname(here)
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--assets", default=os.path.join(root, "assets"))
    parser.add_argument("--cache", default=os.path.join(root, ".start-industry"))
    parser.add_argument("--locate", default=os.path.join(root, "target", "release", "locate-provinces"))
    parser.add_argument("--output", default=None)
    args = parser.parse_args()
    os.makedirs(args.cache, exist_ok=True)
    output = args.output or os.path.join(args.assets, "economy", "start_industry_2016.csv")

    # ---- The game's own tables.
    maps = os.path.join(args.assets, "map")
    provinces = {row["hex"]: row for row in table(os.path.join(maps, "provinces.csv"), comment=False)}
    country_of_state = {row["key"]: row["country"] for row in table(os.path.join(maps, "states.csv"), comment=False)}
    people = {row["hex"]: int(row["pop_2016"] or 0) for row in table(os.path.join(maps, "population.csv"))}
    resources = {row["hex"]: row for row in table(os.path.join(maps, "province_resources.csv"))}
    geothermal = collections.Counter()
    for row in table(os.path.join(maps, "province_deposits.csv")):
        if row["good"] == "geothermal":
            geothermal[row["hex"]] += int(row["size"])

    def country_tag(hex_):
        return country_of_state.get(provinces[hex_]["state"], "")

    # ---- Real data.
    gppd_path = fetch(GPPD_URL, os.path.join(args.cache, "gppd.csv"))
    owid_path = fetch(OWID_URL, os.path.join(args.cache, "owid-energy.csv"))
    fao_zip = fetch(FAO_URL, os.path.join(args.cache, "fao-forestry.zip"))
    forest_path = fetch(WB_URL.format(indicator="AG.LND.FRST.K2"), os.path.join(args.cache, "wb-forest-area.json"))
    income_path = fetch(WB_URL.format(indicator="NY.GDP.PCAP.PP.CD"), os.path.join(args.cache, "wb-gdp-pc.json"))

    plants = table(gppd_path, comment=False)
    points = os.path.join(args.cache, "gppd-points.csv")
    with open(points, "w", newline="") as handle:
        writer = csv.writer(handle)
        writer.writerow(["id", "lat", "lon"])
        for index, plant in enumerate(plants):
            writer.writerow([index, plant["latitude"], plant["longitude"]])
    located = os.path.join(args.cache, "gppd-located.csv")
    run(args.locate, "--assets", args.assets, points, located)
    hex_of = {int(row["id"]): row["hex"] for row in table(located, comment=False)}

    owid = {}
    for row in table(owid_path, comment=False):
        if row["year"] == "2016" and row["iso_code"] and not row["iso_code"].startswith("OWID"):
            owid[row["iso_code"]] = row
    iso_of_name = {}
    for row in table(owid_path, comment=False):
        if row["iso_code"] and not row["iso_code"].startswith("OWID"):
            iso_of_name[row["country"]] = row["iso_code"]

    def world_bank(path):
        with open(path, encoding="utf-8") as handle:
            data = json.load(handle)[1]
        latest = {}
        for item in data:
            iso, year, value = item["countryiso3code"], int(item["date"]), item["value"]
            if iso and value is not None and (iso not in latest or year > latest[iso][0]):
                latest[iso] = (year, float(value))
        return {iso: value for iso, (_, value) in latest.items()}

    forest_area_km2 = world_bank(forest_path)
    income = world_bank(income_path)

    rows = []

    # ---- Renewable power.
    by_country_fuel = collections.defaultdict(list)
    for index, plant in enumerate(plants):
        fuel = FUELS.get(plant["primary_fuel"])
        hex_ = hex_of.get(index)
        if not fuel or not hex_:
            continue
        year = number(plant["commissioning_year"])
        if year is not None and year > 2016:
            continue
        capacity = number(plant["capacity_mw"]) or 0.0
        gwh = number(plant["generation_gwh_2016"])
        if gwh is None:
            gwh = number(plant["estimated_generation_gwh_2016"])
        if gwh is None or gwh <= 0:
            gwh = capacity * fuel[2] * HOURS_PER_YEAR / 1000.0
        if gwh <= 0:
            continue
        by_country_fuel[(plant["country"], plant["primary_fuel"])].append((hex_, gwh, plant["name"], capacity))

    power_total = collections.Counter()
    for (iso, fuel_name), list_ in sorted(by_country_fuel.items()):
        good, owid_column, _ = FUELS[fuel_name]
        building, units = POWER[good]
        have = sum(gwh for _, gwh, _, _ in list_)
        scale = 1.0
        if owid_column and iso in owid:
            real = number(owid[iso].get(owid_column))
            if real and real > 0 and have > 0:
                # The database is often short of plants, and sometimes long: the country's real generation decides.
                scale = real * 1000.0 / have
        per_hex = collections.defaultdict(float)
        names = collections.defaultdict(list)
        for hex_, gwh, name, capacity in list_:
            per_hex[hex_] += gwh * scale * 1000.0 / HOURS_PER_YEAR
            names[hex_].append((capacity, name))
        unit_mw = units * MW_PER_UNIT
        total_mw = sum(per_hex.values())
        wanted = int(total_mw / unit_mw + 0.5)
        if wanted == 0 and total_mw >= 0.3 * unit_mw:
            wanted = 1
        if wanted == 0:
            continue
        caps = {}
        for hex_ in per_hex:
            labour = max(1, int(LABOUR_SHARE * people.get(hex_, 0) / POWER_JOBS))
            if good == "geothermal":
                labour = min(labour, geothermal.get(hex_, 0))
            caps[hex_] = labour
        for hex_, count in allocate(wanted, per_hex, caps).items():
            top = ", ".join(name for _, name in sorted(names[hex_], reverse=True)[:2])
            rows.append((hex_, building, good, count, "", top))
            power_total[good] += count

    # ---- Logging.
    with zipfile.ZipFile(fao_zip) as archive:
        name = next(name for name in archive.namelist() if name.endswith("All_Data_(Normalized).csv"))
        with archive.open(name) as raw:
            reader = csv.DictReader(io.TextIOWrapper(raw, encoding="utf-8"))
            roundwood = {}
            for row in reader:
                if row["Item Code"] == "1861" and row["Element"] == "Production" and row["Year"] == "2016":
                    value = number(row["Value"])
                    if value:
                        roundwood[row["Area"]] = value
    wood_by_iso = {}
    for area, value in roundwood.items():
        iso = iso_of_name.get(ALIASES.get(area, area))
        if iso:
            wood_by_iso[iso] = wood_by_iso.get(iso, 0.0) + value
    world_wood = sum(wood_by_iso.values())
    world_forest = sum(forest_area_km2.get(iso, 0.0) for iso in wood_by_iso)
    world_intensity = world_wood / world_forest

    slots = {hex_: int(resources[hex_]["forest"] or 0) for hex_ in resources}
    hexes_of = collections.defaultdict(list)
    for hex_ in resources:
        if slots[hex_] > 0 and hex_ in provinces:
            hexes_of[country_tag(hex_)].append(hex_)
    camps_total = 0
    for iso, wood in sorted(wood_by_iso.items()):
        hexes = hexes_of.get(iso)
        area = forest_area_km2.get(iso)
        if not hexes or not area:
            continue
        intensity = (wood / area) / world_intensity
        middle = income.get(iso, 0.0) >= 10000
        tools = "chainsaws" if middle else "hand_tools"
        harvest = "regenerative" if middle else "semi_harvesting"
        effort_output = TOOLS[tools][0] * HARVEST[harvest][0]
        renewal = HARVEST[harvest][1]
        jobs = CAMP_JOBS * TOOLS[tools][1]
        # The most camps a province's forest can carry and still settle above two fifths of itself.
        per_slot = 0.6 * REGROWTH / (EFFORT_PER_CAMP_SLOT * effort_output * (1.0 - renewal)) if renewal < 1 else 99.0
        slots_here = sum(slots[hex_] for hex_ in hexes)
        wanted = int(CAMPS_PER_SLOT * min(intensity, 3.0) * slots_here + 0.5)
        if wanted == 0:
            continue
        weights = {hex_: slots[hex_] * (people.get(hex_, 0) + 2000) ** 0.2 for hex_ in hexes}
        caps = {}
        for hex_ in hexes:
            by_forest = int(min(per_slot, 1.0) * slots[hex_])
            by_labour = int(LABOUR_SHARE * people.get(hex_, 0) / jobs)
            caps[hex_] = min(by_forest, by_labour)
        modes = f"{tools},{harvest}"
        for hex_, count in allocate(wanted, weights, caps).items():
            rows.append((hex_, "lumber_camp", "wood", count, modes, ""))
            camps_total += count

    # A province can hold plants the database files under two countries (a border, a shared dam): one row
    # for each building and product, within what the province can hold.
    merged = {}
    for hex_, building, good, count, modes, note in rows:
        key = (hex_, building, good)
        if key in merged:
            _, _, _, have, modes_have, note_have = merged[key]
            merged[key] = (hex_, building, good, have + count, modes_have or modes, ", ".join(filter(None, [note_have, note])))
        else:
            merged[key] = (hex_, building, good, count, modes, note)
    rows = []
    for (hex_, building, good), (_, _, _, count, modes, note) in merged.items():
        if building == "lumber_camp":
            count = min(count, slots.get(hex_, 0))
        elif good == "geothermal":
            count = min(count, geothermal.get(hex_, 0))
        if count > 0:
            rows.append((hex_, building, good, count, modes, note))
    power_total = collections.Counter()
    camps_total = 0
    for _, building, good, count, _, _ in rows:
        if building == "lumber_camp":
            camps_total += count
        else:
            power_total[good] += count
    rows.sort(key=lambda row: (row[1], row[2], row[0]))
    with open(output, "w", encoding="utf-8", newline="") as handle:
        handle.write(HEADER)
        writer = csv.writer(handle, lineterminator="\n")
        writer.writerow(["hex", "building", "good", "count", "modes", "note"])
        for row in rows:
            writer.writerow(row)
    print(f"{len(rows)} rows: {dict(power_total)} power buildings, {camps_total} lumber camps -> {output}", file=sys.stderr)


HEADER = """# The buildings a 2016 campaign begins with, modelled on real industry.
#
# One row says: in this province stand `count` buildings of this kind, set to this good, worked in these ways.
# They belong to whoever holds the province, are standing the first day, and are ordinary buildings from then
# on: they hire, they can be reset, split, demolished. The table is the game's, so it can be edited by hand;
# `tools/build-start-industry.py` is how it was first made, from real data, and rebuilds it.
#
# Renewable power: every dam, wind farm, solar park and geothermal field in the World Resources Institute's
# Global Power Plant Database (v1.3, CC BY 4.0), by the province its coordinates are in. A country's plants
# are scaled to its real 2016 generation (Our World in Data's energy dataset, CC BY 4.0), and a building
# stands for about 8 megawatts of average output for each unit of electricity it makes a week: 320 for a
# hydropower plant, 192 for a wind farm, 128 for a solar park and 240 for a geothermal one. A province cannot
# have more plants than half its people could staff, and geothermal is limited by the field under it.
#
# Logging: the FAO's roundwood production for 2016 (FAOSTAT Forestry, CC BY-NC-SA 3.0 IGO) against each
# country's forest (World Bank, CC BY 4.0), so a country that fells hard for the land it has gets more camps
# than one that does not, in the provinces with forest to cut. Countries with a middle income or better (over
# ten thousand dollars a head) cut with chainsaws and manage the forest for the next generation (regenerative
# forestry); poorer ones use axes and saws and replant only part (semi-harvesting). Camps are limited to what the forest of a province carries without being
# worn down below two fifths, and to what its people could staff.
#
# Columns
#   hex       the province, by its colour in provinces.csv.
#   building  a building in buildings.csv.
#   good      what it is set to (a good in goods.csv that this building can make).
#   count     how many.
#   modes     the ways it is worked (modes.csv keys, comma separated), or blank for the plain way.
#   note      where it came from: the biggest plants in the province.
"""

if __name__ == "__main__":
    main()
