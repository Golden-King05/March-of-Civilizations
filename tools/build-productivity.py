#!/usr/bin/env python3
"""Builds assets/economy/productivity_2016.csv: how much more or less than usual a worker or a field of each
country makes, from real 2016 figures.

- Every building but farms and works of nature: the country's GDP per person employed (World Bank,
  SL.GDP.PCAP.EM.KD, purchasing power), over the world's.
- Fields, for each crop the game has: the country's harvest per hectare of that crop (FAOSTAT), over the
  world's.

Run it from the repository root:

    python3 -I tools/build-productivity.py --cache <an empty folder for the downloads>
"""

import argparse
import collections
import csv
import importlib.util
import io
import json
import os
import zipfile

# The least and most a country is set from the usual, so that no country makes next to nothing and none
# makes the rest of the world's work idle.
WORKER_RANGE = (0.35, 3.5)
CROP_RANGE = (0.4, 2.5)
# A crop a country grows on less land than this says little about its farming.
LEAST_HECTARES = 5000.0
PER_WORKER = "SL.GDP.PCAP.EM.KD"


def industry_tool():
    """The start-industry tool beside this one, for its downloads and its country names."""
    path = os.path.join(os.path.dirname(os.path.abspath(__file__)), "build-start-industry.py")
    spec = importlib.util.spec_from_file_location("start_industry", path)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def within(value, bounds):
    return min(max(value, bounds[0]), bounds[1])


def main():
    root = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--cache", default=os.path.join(root, ".start-industry"))
    parser.add_argument("--output", default=os.path.join(root, "assets", "economy", "productivity_2016.csv"))
    args = parser.parse_args()
    os.makedirs(args.cache, exist_ok=True)
    tool = industry_tool()

    owid = tool.fetch(tool.OWID_URL, os.path.join(args.cache, "owid-energy.csv"))
    crops_zip = tool.fetch(tool.FAO_CROPS_URL, os.path.join(args.cache, "fao-crops.zip"))
    worker = tool.fetch(tool.WB_URL.format(indicator=PER_WORKER), os.path.join(args.cache, "wb-per-worker.json"))

    iso_of_name = {}
    for row in tool.table(owid, comment=False):
        if row["iso_code"] and not row["iso_code"].startswith("OWID"):
            iso_of_name[row["country"]] = row["iso_code"]

    # Output per person employed: 2016, or the nearest year before it.
    with open(worker, encoding="utf-8") as handle:
        data = json.load(handle)[1]
    per_worker = {}
    for item in data:
        iso, year, value = item["countryiso3code"], int(item["date"]), item["value"]
        if iso and value and year <= 2016 and (iso not in per_worker or year > per_worker[iso][0]):
            per_worker[iso] = (year, float(value))
    world = per_worker["WLD"][1]

    # Each crop's land and harvest in 2016, by country.
    area = collections.defaultdict(float)
    harvest = collections.defaultdict(float)
    with zipfile.ZipFile(crops_zip) as archive:
        name = next(name for name in archive.namelist() if name.endswith("All_Data_(Normalized).csv"))
        with archive.open(name) as raw:
            for row in csv.DictReader(io.TextIOWrapper(raw, encoding="utf-8")):
                if row["Year"] != "2016" or row["Element"] not in ("Area harvested", "Production"):
                    continue
                crop = tool.CROPS.get(row["Item"])
                iso = iso_of_name.get(tool.ALIASES.get(row["Area"], row["Area"]))
                value = tool.number(row["Value"])
                if not (crop and iso and value):
                    continue
                key = (iso, crop, row["Item"])
                if row["Element"] == "Area harvested":
                    area[key] += value
                else:
                    harvest[key] += value
    # Only where both are known for the same item, so that the two are of the same thing.
    hectares = collections.defaultdict(float)
    tonnes = collections.defaultdict(float)
    for key, land in area.items():
        if key in harvest:
            iso, crop, _ = key
            hectares[(iso, crop)] += land
            tonnes[(iso, crop)] += harvest[key]
    world_hectares = collections.defaultdict(float)
    world_tonnes = collections.defaultdict(float)
    for (iso, crop), land in hectares.items():
        world_hectares[crop] += land
        world_tonnes[crop] += tonnes[(iso, crop)]

    rows = []
    for iso, (_, value) in per_worker.items():
        if iso != "WLD" and iso in iso_of_name.values():
            rows.append((iso, "", within(value / world, WORKER_RANGE)))
    for (iso, crop), land in hectares.items():
        if land >= LEAST_HECTARES:
            usual = world_tonnes[crop] / world_hectares[crop]
            rows.append((iso, crop, within(tonnes[(iso, crop)] / land / usual, CROP_RANGE)))

    with open(args.output, "w", encoding="utf-8", newline="") as handle:
        handle.write(
            "# How much more or less than usual each country's workers and fields make, from real 2016 figures.\n"
            "# Built by tools/build-productivity.py; do not edit by hand.\n"
            "#\n"
            "# Columns\n"
            "#   country  the country's tag.\n"
            "#   good     a crop, for what its fields give of it (FAOSTAT harvest per hectare over the world's);\n"
            "#            blank for everything its other buildings make (World Bank output per person employed,\n"
            "#            purchasing power, over the world's). A country or crop with no row is usual: 1.\n"
            "#   factor   what a building's week of output, and of what goes into it, is multiplied by.\n"
            "country,good,factor\n"
        )
        for iso, crop, factor in sorted(rows):
            handle.write(f"{iso},{crop},{factor:.2f}\n")
    print(f"{len(rows)} rows written to {args.output}")


if __name__ == "__main__":
    main()
