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

The livestock is added by `tools/build-start-herds.py`: run it after this script, which rewrites the whole file.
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
FAO_CROPS_URL = "https://bulks-faostat.fao.org/production/Production_Crops_Livestock_E_All_Data_(Normalized).zip"
FISH_URL = "https://ourworldindata.org/grapher/capture-fishery-production.csv?v=1&csvType=full&useColumnShortNames=true"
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
# The share of a province's people who can be in work at all: every industry in the table draws on one budget,
# in the order it is built (power, logging, fishing, farming), so a province is never asked for more workers
# than it has.
LABOUR_SHARE = 0.4

# Logging. One camp to this many of a country's forest slots, for a country that fells as hard as the world
# does on average; harder or lighter in proportion. A slot and a camp are each a quarter of what they were, so
# this is what keeps the country's felling what it was: a tenth of a camp of the old size a slot, a little less
# because the finer slots add up to a little more forest than the coarse ones did.
CAMPS_PER_SLOT = 0.0835
CAMP_JOBS = 300.0
# The regrowth of a forest a week, and the effort a camp puts on it per slot of room (docs/renewable-stocks.md):
# the most a method may take without the forest settling below two fifths.
REGROWTH = 0.010
EFFORT_PER_CAMP_SLOT = 0.05
# (tools, harvest): output, jobs, share put back.
TOOLS = {"hand_tools": (1.0, 1.0), "chainsaws": (2.6, 0.45)}
HARVEST = {"semi_harvesting": (0.7, 0.6), "regenerative": (0.35, 0.97)}

# Fishing: tonnes of catch a year that one fishery stands for (the world's 80 million tonnes come to about
# 6,700 fisheries, 61% of the 10,900 slots of coast there are), and the people one employs.
TONNES_PER_FISHERY = 12000.0
FISHERY_JOBS = 3000.0
# Farming: hectares of a crop that one field stands for, and the people one employs. The world's 1.25 billion
# hectares harvested come to about 125,000 fields on the 188,000 slots of farmland the map has (a field is a quarter of a thousand square kilometres).
HECTARES_PER_FIELD = 10000.0
FIELD_JOBS = 1250.0

# The FAO's names for the crops the game has, and what each is in the game.
CROPS = {
    "Wheat": "wheat", "Rice": "rice", "Rye": "rye", "Barley": "barley", "Millet": "millet",
    "Sorghum": "millet", "Maize (corn)": "corn", "Oats": "oats", "Potatoes": "potatoes",
    "Sweet potatoes": "potatoes", "Beans, dry": "beans", "Broad beans and horse beans, dry": "beans",
    "Lentils, dry": "lentils", "Soya beans": "soybeans", "Sugar beet": "sugar_beets",
    "Sugar cane": "sugarcane", "Pumpkins, squash and gourds": "pumpkin", "Watermelons": "watermelon",
    "Cassava, fresh": "cassava", "Natural rubber in primary forms": "rubber", "Oil palm fruit": "oil_palm",
    "Coconuts, in shell": "coconuts", "Avocados": "avocados", "Bananas": "bananas",
    "Plantains and cooking bananas": "bananas", "Seed cotton, unginned": "cotton",
    "Flax, raw or retted": "flax", "True hemp, raw or retted": "hemp", "Unmanufactured tobacco": "tobacco",
    "Tea leaves": "tea", "Coffee, green": "coffee", "Cocoa beans": "cacao", "Grapes": "grapes",
    "Olives": "olives", "Sunflower seed": "sunflowers",
}

# Mines, wells and quarries. How much of the deposits there are in the world the real industry works at the
# start, chosen so that the people they employ are about the real world's: a few million in coal, ten million
# or so in metal mines and in quarries, and the rest of the world's work in the fields. The deposits are
# worked in proportion to the real thing: production for the fuels, mineral rents for the metals, income for
# stone.
FUEL_UTILISATION = {"coal": 0.25, "oil": 0.5, "natural_gas": 0.5}
METAL_UTILISATION = 0.07
QUARRY_UTILISATION = 0.03
URANIUM_UTILISATION = 0.5
# Of what a country's fuel mines make, the part that goes to its power plants, and so how many plants they feed.
FUEL_TO_POWER = 0.5
DIGGERS = ("surface_mine", "mineshaft", "oil_well", "bore_well", "quarry")
SMELTER_JOBS = 2500.0
# A dry dock: the people it employs, the ships it launches in a week, and what a fishery asks of the yards.
DRY_DOCK_JOBS = 1500.0
SHIPS_PER_DOCK = 1.0
# A port: the people it employs, the trade capacity it makes in a week the plain way (the game's
# TRADE_CAPACITY_PER_PORT), how many times that its ways of working multiply it, the ships it wears out in a week,
# and the share of what a country makes that crosses its borders, which is what its ports are sized to carry.
PORT_JOBS = 800.0
CAPACITY_PER_PORT = 20.0
PORT_WAYS = {"": (1.0, 0.2), "steamers": (4.0, 0.25), "motor_ships": (6.0, 0.25)}
TRADE_SHARE = 0.15
BOATS_PER_FISHERY = 0.03
TRAWLERS_PER_FISHERY = 0.04
DIGGER_JOBS = {"surface_mine": 3000.0, "mineshaft": 4000.0, "oil_well": 800.0, "bore_well": 600.0, "quarry": 3000.0}
# What each reaches: a deposit that says how it can be got at (surface, underground) or does not (blank).
REACH = {
    "surface_mine": lambda access: access in ("", "surface"),
    "quarry": lambda access: access in ("", "surface"),
    "mineshaft": lambda access: access in ("", "underground"),
    "oil_well": lambda access: True,
    "bore_well": lambda access: True,
}
# Dug from the surface, in the world as it is: open pits.
SURFACE_GOODS = {"iron", "copper", "cobalt", "lithium", "guano", "bauxite", "phosphates", "manganese", "chromium", "tin", "nickel", "peat", "sulphur", "saltpetre"}
METALS = ["iron", "copper", "tin", "lead", "zinc", "nickel", "cobalt", "manganese", "chromium", "tungsten", "mercury",
          "gold", "silver", "bauxite", "phosphates", "potash", "graphite", "diamonds", "gemstones", "asbestos", "lithium", "guano"]
STONES = ["stone", "limestone", "granite", "marble", "slate", "gravel", "clay", "sand"]
# Uranium mined in 2016, tonnes of uranium (World Nuclear Association, rounded): the game has no
# production table for it.
URANIUM_2016 = {"KAZ": 24575, "CAN": 14039, "AUS": 5654, "NAM": 3654, "NER": 3479, "RUS": 3005,
                "UZB": 2404, "CHN": 1616, "USA": 1125, "UKR": 808, "ZAF": 490, "IND": 385, "CZE": 138}
# Plants that burn fuel: (building, good, OWID generation column, fuel a plant takes a week, average megawatts
# a building stands for, jobs, the fuel's good, typical capacity factor).
BURNERS = {
    "Coal": ("fossil_power_plant", "coal_fired", "coal_electricity", 12.0, 30 * MW_PER_UNIT, 1200.0, "coal", 0.55),
    "Gas": ("fossil_power_plant", "gas_fired", "gas_electricity", 6.0, 30 * MW_PER_UNIT, 1200.0, "natural_gas", 0.40),
    "Oil": ("fossil_power_plant", "oil_fired", "oil_electricity", 7.5, 30 * MW_PER_UNIT, 1200.0, "oil", 0.30),
    "Nuclear": ("nuclear_power_plant", "uranium_fuelled", "nuclear_electricity", 1.0, 150 * MW_PER_UNIT, 2500.0, "uranium", 0.85),
}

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
        lines = (line for line in handle if line.strip() and not (comment and line.startswith("#")))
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

    jobs_left = collections.defaultdict(float)
    for hex_, count in people.items():
        jobs_left[hex_] = LABOUR_SHARE * count

    def country_tag(hex_):
        return country_of_state.get(provinces[hex_]["state"], "")

    # ---- Real data.
    gppd_path = fetch(GPPD_URL, os.path.join(args.cache, "gppd.csv"))
    owid_path = fetch(OWID_URL, os.path.join(args.cache, "owid-energy.csv"))
    fao_zip = fetch(FAO_URL, os.path.join(args.cache, "fao-forestry.zip"))
    fao_crops_zip = fetch(FAO_CROPS_URL, os.path.join(args.cache, "fao-crops.zip"))
    fish_path = fetch(FISH_URL, os.path.join(args.cache, "fish.csv"))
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
    gdp = world_bank(fetch(WB_URL.format(indicator="NY.GDP.MKTP.CD"), os.path.join(args.cache, "wb-gdp.json")))
    rents = world_bank(fetch(WB_URL.format(indicator="NY.GDP.MINR.RT.ZS"), os.path.join(args.cache, "wb-mineral-rents.json")))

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

    by_country_burners = collections.defaultdict(list)
    for index, plant in enumerate(plants):
        burner = BURNERS.get(plant["primary_fuel"])
        hex_ = hex_of.get(index)
        if not burner or not hex_:
            continue
        year = number(plant["commissioning_year"])
        if year is not None and year > 2016:
            continue
        capacity = number(plant["capacity_mw"]) or 0.0
        gwh = number(plant["generation_gwh_2016"])
        if gwh is None:
            gwh = number(plant["estimated_generation_gwh_2016"])
        if gwh is None or gwh <= 0:
            gwh = capacity * burner[7] * HOURS_PER_YEAR / 1000.0
        if gwh > 0:
            by_country_burners[(plant["country"], plant["primary_fuel"])].append((hex_, gwh, plant["name"], capacity))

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
            labour = int(jobs_left[hex_] / POWER_JOBS)
            if hex_ in people and labour == 0 and people[hex_] > 500:
                labour = 1
            if good == "geothermal":
                labour = min(labour, geothermal.get(hex_, 0))
            caps[hex_] = labour
        for hex_, count in allocate(wanted, per_hex, caps).items():
            top = ", ".join(name for _, name in sorted(names[hex_], reverse=True)[:2])
            rows.append((hex_, building, good, count, "", top))
            jobs_left[hex_] -= count * POWER_JOBS
            power_total[good] += count

    # ---- Mines, wells, quarries and the plants that burn what they dig.
    yields = {}
    for row in table(os.path.join(args.assets, "economy", "extraction.csv")):
        yields[(row["building"], row["good"])] = float(row["yield"])
    deposit_size = collections.defaultdict(int)     # (hex, good) -> size
    deposit_rows = collections.defaultdict(list)    # (tag, good) -> [(hex, access)]
    pool_left = collections.defaultdict(int)        # (hex, building) -> room
    for row in table(os.path.join(maps, "province_deposits.csv")):
        hex_, good, size, access = row["hex"], row["good"], int(row["size"]), row["access"] or ""
        if hex_ not in provinces:
            continue
        deposit_size[(hex_, good)] += size
        deposit_rows[(country_tag(hex_), good)].append((hex_, access))
        for building in DIGGERS:
            if (building, good) in yields and REACH[building](access):
                pool_left[(hex_, building)] += size
    deposit_left = dict(deposit_size)
    supply = collections.defaultdict(float)         # (tag, good) -> units a week the mines will make
    mined_at = collections.defaultdict(lambda: collections.defaultdict(float))  # (tag, good) -> hex -> ore a week

    def digger(good, access):
        options = [b for b in DIGGERS if (b, good) in yields and REACH[b](access)]
        if not options:
            return None
        if good in SURFACE_GOODS and "surface_mine" in options:
            return "surface_mine"
        for preferred in ("oil_well", "quarry", "mineshaft", "bore_well", "surface_mine"):
            if preferred in options:
                return preferred
        return options[0]

    def open_mines(tag, goods, total):
        """Opens `total` mines on the deposits of these goods in a country; returns how many."""
        keys = {}
        for good in goods:
            for hex_, access in deposit_rows.get((tag, good), []):
                building = digger(good, access)
                if building:
                    keys[(hex_, good, building)] = None
        weights, caps = {}, {}
        for hex_, good, building in keys:
            weights[(hex_, good, building)] = float(deposit_size[(hex_, good)])
            # A mine does not wait for a town to grow up round it: people go to where the work is (the game moves
            # them), so a deposit in a province with anybody at all can have a mine, and more where the people are.
            by_labour = max(int(jobs_left[hex_] / DIGGER_JOBS[building]), 1 if people.get(hex_, 0) >= 200 else 0)
            caps[(hex_, good, building)] = max(0, min(deposit_left[(hex_, good)], pool_left[(hex_, building)], by_labour))
        placed = allocate(total, weights, caps)
        made = 0
        for (hex_, good, building), count in placed.items():
            deposit_left[(hex_, good)] -= count
            pool_left[(hex_, building)] -= count
            jobs_left[hex_] -= count * DIGGER_JOBS[building]
            supply[(tag, good)] += count * yields[(building, good)]
            mined_at[(tag, good)][hex_] += count * yields[(building, good)]
            rows.append((hex_, building, good, count, "", ""))
            made += count
        return made

    def slots(goods):
        return sum(size for (hex_, good), size in deposit_size.items() if good in goods)

    def slots_of(tag, goods):
        return sum(deposit_size[(h, g)] for g in goods for h in {h for h, _ in deposit_rows.get((tag, g), [])})

    tags = sorted({tag for tag, _ in deposit_rows})
    mines_total = collections.Counter()

    def share_out(goods, weight_of, utilisation, label):
        """Mines in proportion to a real weight (production, rent, income) of each country, the world's
        total being `utilisation` of the deposits it has."""
        weight = {tag: weight_of(tag) or 0.0 for tag in tags}
        world = sum(weight.values())
        if world <= 0:
            return
        world_slots = slots(goods)
        for tag in tags:
            if weight[tag] <= 0 or slots_of(tag, goods) == 0:
                continue
            total = int(utilisation * world_slots * weight[tag] / world + 0.5)
            total = min(total, int(0.9 * slots_of(tag, goods)))
            if total > 0:
                mines_total[label] += open_mines(tag, goods, total)

    def owid_value(column):
        return lambda tag: number(owid.get(tag, {}).get(column))

    for good, column in (("coal", "coal_production"), ("oil", "oil_production"), ("natural_gas", "gas_production")):
        share_out([good], owid_value(column), FUEL_UTILISATION[good], good)
    mineral_rent = {iso: rent * gdp[iso] / 100.0 for iso, rent in rents.items() if iso in gdp}
    share_out(METALS, lambda tag: mineral_rent.get(tag), METAL_UTILISATION, "metals")
    share_out(STONES, lambda tag: gdp.get(tag), QUARRY_UTILISATION, "quarries")
    share_out(["uranium"], lambda tag: URANIUM_2016.get(tag), URANIUM_UTILISATION, "uranium")

    # Smelters: a mine digs ore, and the metal is made from it by a smelter set to that metal (recipes.csv). Each
    # country smelts what its own mines dig, one smelter to what a building of it makes in a week, beside the mines for
    # a metal that burns coal and beside a power plant for one that draws electricity.
    smelts = {}
    for row in table(os.path.join(args.assets, "economy", "recipes.csv")):
        if row["building"] == "smelter" and row["input"].endswith("_ore"):
            smelts[row["output"]] = (float(row["per_unit"]), row["energy"])
    power_at = collections.defaultdict(lambda: collections.defaultdict(int))
    for hex_, building, _good, count, _modes, _note in rows:
        if building in ("fossil_power_plant", "renewable_power_plant", "nuclear_power_plant"):
            power_at[country_tag(hex_)][hex_] += count
    smelters_total = collections.Counter()
    for (tag, good), where in sorted(mined_at.items()):
        if good not in smelts:
            continue
        per_unit, energy = smelts[good]
        wanted = int(sum(where.values()) * per_unit + 0.5)
        if wanted <= 0 and sum(where.values()) * per_unit >= 0.1:
            wanted = 1
        if wanted <= 0:
            continue
        sites = dict(power_at[tag]) if energy == "electricity" else dict(where)
        weights = {hex_: float(weight) for hex_, weight in sites.items()}
        caps = {hex_: int(jobs_left[hex_] / SMELTER_JOBS) for hex_ in sites}
        for hex_, count in allocate(wanted, weights, caps).items():
            rows.append((hex_, "smelter", good, count, "", ""))
            jobs_left[hex_] -= count * SMELTER_JOBS
            smelters_total[good] += count

    # Plants that burn them: the real fleet, as far as the country's own mines can feed it.
    plants_total = collections.Counter()
    for (iso, fuel_name), list_ in sorted(by_country_burners.items()):
        kind, good, owid_column, need, unit_mw, jobs_of, fuel_good, _factor = BURNERS[fuel_name]
        have = sum(gwh for _, gwh, _, _ in list_)
        scale = 1.0
        if owid_column and iso in owid:
            real = number(owid[iso].get(owid_column))
            if real and real > 0 and have > 0:
                scale = real * 1000.0 / have
        per_hex = collections.defaultdict(float)
        names = collections.defaultdict(list)
        for hex_, gwh, name, capacity in list_:
            per_hex[hex_] += gwh * scale * 1000.0 / HOURS_PER_YEAR
            names[hex_].append((capacity, name))
        # The plants are fed by the mines of whoever holds the province they stand in: the database files
        # Puerto Rico's under the United States and the game does not.
        by_holder = collections.defaultdict(dict)
        for hex_, megawatts in per_hex.items():
            by_holder[country_tag(hex_)][hex_] = megawatts
        for holder, local in sorted(by_holder.items()):
            wanted = int(sum(local.values()) / unit_mw + 0.5)
            fed = int((0.9 if fuel_good == "uranium" else FUEL_TO_POWER) * supply[(holder, fuel_good)] / need)
            wanted = min(wanted, fed)
            if wanted <= 0:
                continue
            caps = {}
            for hex_ in local:
                caps[hex_] = int(jobs_left[hex_] / jobs_of)
                if caps[hex_] == 0 and people.get(hex_, 0) > 500:
                    caps[hex_] = 1
            for hex_, count in allocate(wanted, local, caps).items():
                top = ", ".join(name for _, name in sorted(names[hex_], reverse=True)[:2])
                rows.append((hex_, kind, good, count, "", top))
                jobs_left[hex_] -= count * jobs_of
                plants_total[good] += count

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
            by_labour = int(jobs_left[hex_] / jobs)
            caps[hex_] = min(by_forest, by_labour)
        modes = f"{tools},{harvest}"
        for hex_, count in allocate(wanted, weights, caps).items():
            rows.append((hex_, "lumber_camp", "wood", count, modes, ""))
            jobs_left[hex_] -= count * jobs
            camps_total += count

    def fleet(iso):
        """What a country's ships are: whether they are steel, what drives them, how its yards forge hulls."""
        coal = (iso, "coal") in mined_at
        oil = (iso, "oil") in mined_at
        steel = income.get(iso, 0.0) >= 10000 and (iso, "iron") in mined_at and (coal or oil)
        return steel, oil, ("" if coal or not oil else "oil_fired")

    # ---- Fishing: the FAO's marine and inland capture in 2016 (tonnes), by country.
    capture = {}
    with open(fish_path, encoding="utf-8", newline="") as handle:
        for row in csv.DictReader(handle):
            if row["year"] == "2016" and row["code"]:
                value = number(row["er_fsh_capt_mt"])
                if value:
                    capture[row["code"]] = value
    marine = {hex_: int(resources[hex_]["marine"] or 0) for hex_ in resources}
    coast_of = collections.defaultdict(list)
    for hex_ in resources:
        if marine[hex_] > 0 and hex_ in provinces:
            coast_of[country_tag(hex_)].append(hex_)
    fisheries_total = 0
    docks_total = collections.Counter()
    for iso, tonnes in sorted(capture.items()):
        hexes = coast_of.get(iso)
        if not hexes:
            continue
        wanted = int(tonnes / TONNES_PER_FISHERY + 0.5)
        if wanted == 0:
            continue
        weights = {hex_: marine[hex_] * (people.get(hex_, 0) + 2000) ** 0.2 for hex_ in hexes}
        caps = {hex_: min(marine[hex_], int(jobs_left[hex_] / FISHERY_JOBS)) for hex_ in hexes}
        # A fishery needs boats every week. The rich fish from trawlers if the country makes the iron for hulls and a
        # fuel to burn; everyone else from wooden boats, which are what a fishery is set to by default.
        trawlers, oil, dock_modes = fleet(iso)
        # Diesel (and oil in the yard) where there is oil; steam on coal otherwise.
        modes = ("diesel_trawlers" if oil else "steel_trawlers") if trawlers else ""
        placed = allocate(wanted, weights, caps)
        for hex_, count in placed.items():
            rows.append((hex_, "fishery", "fish", count, modes, ""))
            jobs_left[hex_] -= count * FISHERY_JOBS
            fisheries_total += count
        # Dry docks beside the fisheries they serve, a fifth more than the week's boats need so a dock being
        # restocked does not stall a fleet.
        ship = "metal_ship" if trawlers else "wooden_ship"
        demand = sum(placed.values()) * (TRAWLERS_PER_FISHERY if trawlers else BOATS_PER_FISHERY)
        docks = max(1, int(demand * 1.2 / SHIPS_PER_DOCK + 0.99))
        dock_weights = {hex_: float(count) for hex_, count in placed.items() if count}
        dock_caps = {hex_: int(jobs_left[hex_] / DRY_DOCK_JOBS) for hex_ in dock_weights}
        for hex_, count in allocate(docks, dock_weights, dock_caps).items():
            rows.append((hex_, "dry_dock", ship, count, dock_modes if trawlers else "", ""))
            jobs_left[hex_] -= count * DRY_DOCK_JOBS
            docks_total[ship] += count

    # ---- Farming: the FAO's area harvested in 2016 for each crop the game has, by country.
    area = collections.defaultdict(lambda: collections.defaultdict(float))
    with zipfile.ZipFile(fao_crops_zip) as archive:
        name = next(name for name in archive.namelist() if name.endswith("All_Data_(Normalized).csv"))
        with archive.open(name) as raw:
            for row in csv.DictReader(io.TextIOWrapper(raw, encoding="utf-8")):
                if row["Year"] != "2016" or row["Element"] != "Area harvested":
                    continue
                crop = CROPS.get(row["Item"])
                iso = iso_of_name.get(ALIASES.get(row["Area"], row["Area"]))
                value = number(row["Value"])
                if crop and iso and value:
                    area[iso][crop] += value
    land = {hex_: int(resources[hex_]["land"] or 0) for hex_ in resources}
    farming = {row["hex"]: row for row in table(os.path.join(maps, "province_farming.csv"))}
    land_left = dict(land)
    farmland = collections.defaultdict(list)
    for hex_ in resources:
        if land[hex_] > 0 and hex_ in provinces and hex_ in farming:
            farmland[country_tag(hex_)].append(hex_)
    fields_total = 0
    lost_fields = 0
    for iso, crops in sorted(area.items()):
        hexes = farmland.get(iso)
        if not hexes:
            continue
        quota = {crop: hectares / HECTARES_PER_FIELD for crop, hectares in crops.items()}
        grows = {hex_: set(farming[hex_]["crops"].split()) for hex_ in hexes}
        # What the country's provinces could hold, so a country whose real farming is bigger than its land
        # is filled and no further, in the real mix.
        room = sum(min(land_left[hex_], int(jobs_left[hex_] / FIELD_JOBS)) for hex_ in hexes)
        wanted = sum(value for value in quota.values() if value >= 0.5)
        fit = min(1.0, room / wanted) if wanted else 0.0
        for crop, value in sorted(quota.items(), key=lambda item: -item[1]):
            count = int(value * fit + 0.5)
            if count == 0:
                continue
            eligible = [hex_ for hex_ in hexes if crop in grows[hex_]]
            weights = {hex_: land_left[hex_] * float(farming[hex_]["arable"] or 0.1) for hex_ in eligible}
            caps = {hex_: min(land_left[hex_], int(jobs_left[hex_] / FIELD_JOBS)) for hex_ in eligible}
            placed = allocate(count, weights, caps)
            lost_fields += count - sum(placed.values())
            for hex_, number_ in placed.items():
                rows.append((hex_, "field", crop, number_, "", ""))
                land_left[hex_] -= number_
                jobs_left[hex_] -= number_ * FIELD_JOBS
                fields_total += number_

    # ---- Ports: a country's trade capacity is sized to carry a share of what it makes, from its coast.
    producing = {
        "field", "pasture", "fishery", "hunting_post", "lumber_camp", "surface_mine", "mineshaft",
        "bore_well", "oil_well", "quarry", "smelter", "oil_press",
    }
    made = collections.Counter()
    for hex_, building, _good, count, _modes, _note in rows:
        if building in producing:
            made[country_tag(hex_)] += count
    ports_total = collections.Counter()
    for iso, units in sorted(made.items()):
        hexes = coast_of.get(iso)
        if not hexes:
            continue
        steel, oil, dock_modes = fleet(iso)
        way = ("motor_ships" if oil else "steamers") if steel else ""
        multiplier, wear = PORT_WAYS[way]
        wanted = max(1, int(TRADE_SHARE * units / (CAPACITY_PER_PORT * multiplier) + 0.99))
        weights = {hex_: marine[hex_] * (people.get(hex_, 0) + 2000) ** 0.2 for hex_ in hexes}
        caps = {hex_: min((marine[hex_] + 1) // 2, int(jobs_left[hex_] / PORT_JOBS)) for hex_ in hexes}
        placed = allocate(wanted, weights, caps)
        for hex_, count in placed.items():
            rows.append((hex_, "port", "trade_capacity", count, way, ""))
            jobs_left[hex_] -= count * PORT_JOBS
            ports_total["steel" if steel else "wooden"] += count
        # Yards for the ships the ports wear out, beside them.
        ship = "metal_ship" if steel else "wooden_ship"
        docks = max(1, int(sum(placed.values()) * wear * 1.2 / SHIPS_PER_DOCK + 0.99)) if placed else 0
        dock_weights = {hex_: float(count) for hex_, count in placed.items() if count}
        dock_caps = {hex_: int(jobs_left[hex_] / DRY_DOCK_JOBS) for hex_ in dock_weights}
        for hex_, count in allocate(docks, dock_weights, dock_caps).items():
            rows.append((hex_, "dry_dock", ship, count, dock_modes if steel else "", ""))
            jobs_left[hex_] -= count * DRY_DOCK_JOBS
            docks_total[ship] += count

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
        elif building == "renewable_power_plant":
            power_total[good] += count
    rows.sort(key=lambda row: (row[1], row[2], row[0]))
    with open(output, "w", encoding="utf-8", newline="") as handle:
        handle.write(HEADER)
        writer = csv.writer(handle, lineterminator="\n")
        writer.writerow(["hex", "building", "good", "count", "modes", "note"])
        for row in rows:
            writer.writerow(row)
    print(
        f"{len(rows)} rows: {dict(power_total)} power buildings, {camps_total} lumber camps, "
        f"{fisheries_total} fisheries, {dict(docks_total)} dry docks, {dict(ports_total)} ports, {fields_total} fields ({lost_fields} short of room), "
        f"{dict(mines_total)} mines, {sum(smelters_total.values())} smelters, {dict(plants_total)} burning plants -> {output}",
        file=sys.stderr,
    )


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
# Fishing: the FAO's capture for 2016, one fishery to about 12,000 tonnes. Each needs boats every week, so each country
# gets dry docks beside its fisheries to build them: wooden boats for most, steel trawlers (metal ships) for a country
# with a middle income or better that mines iron and either coal or oil to make and fuel them: diesel trawlers where
# there is oil, steam trawlers on coal where there is not.
#
# Mines dig ore, and the metal is made from it by a smelter set to that metal (recipes.csv). Each country smelts what its
# own mines dig, one smelter to what a building makes of the ore in a week: beside the mines for the metals that burn
# coal, and beside a power plant for the one that draws electricity (cobalt).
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
