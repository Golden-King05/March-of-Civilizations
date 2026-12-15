#!/usr/bin/env python3
"""Builds assets/economy/tariffs_2016.csv: what every country charged on imports in 2016.

Source: the World Bank's indicators TM.TAX.TCOM.SM.AR.ZS (tariff rate, applied, simple mean, primary products, %) and
TM.TAX.MANF.SM.AR.ZS (the same for manufactured products), which come from the WTO/UNCTAD tariff data: the most-favoured
nation rates a country charges anyone it has no better deal with. For each country the latest figure for 2008-2016 is
taken. No other dataset is needed; the sector-specific rules (`tariff_specials.csv`) and the customs unions and free-trade
areas (`trade_blocs.csv`) are written by hand beside it.

Countries the World Bank has no figure for:
  * territories take their sovereign's schedule (`territory:XXX` in the basis column);
  * independent states with no figure take the median of the countries that have one (`estimate`), which is a guess and
    says so.

    python3 tools/build-tariffs.py          (needs the network; run from the repository root)
"""
import csv
import json
import statistics
import urllib.request

ROOT = "assets/economy"
INDICATORS = {
    "primary": "TM.TAX.TCOM.SM.AR.ZS",
    "manufactured": "TM.TAX.MANF.SM.AR.ZS",
}
# Territories and dependencies, and whose schedule they follow.
TERRITORY = {
    "PRI": "USA", "GUM": "USA", "VIR": "USA", "ASM": "USA", "MNP": "USA",
    "NCL": "FRA", "WLF": "FRA", "SPM": "FRA", "MAF": "FRA", "BLM": "FRA",
    "CUW": "NLD", "SXM": "NLD", "FRO": "DNK", "GRL": "DNK", "ALD": "FIN",
    "AIA": "GBR", "FLK": "GBR", "MSR": "GBR", "PCN": "GBR", "SHN": "GBR", "SGS": "GBR",
    "TCA": "GBR", "VGB": "GBR", "IMN": "GBR", "GGY": "GBR", "JEY": "GBR",
    "COK": "NZL", "NIU": "NZL", "IOA": "AUS", "NFK": "AUS", "AND": "FRA", "LUX": "DEU", "PSX": "PSE",
    "SAH": "MAR", "CYN": "TUR",
}
# Uninhabited or disputed places with nobody to charge anything.
SKIP = {"WLD", "ATA", "ATF", "HMD", "CLP", "KAB", "KAS", "PGA"}


def fetch(indicator):
    url = (
        "https://api.worldbank.org/v2/country/all/indicator/"
        f"{indicator}?date=2008:2016&format=json&per_page=20000"
    )
    with urllib.request.urlopen(url, timeout=120) as response:
        rows = json.load(response)[1]
    best = {}
    for row in rows:
        if row["value"] is None:
            continue
        iso, year = row["countryiso3code"], int(row["date"])
        if iso not in best or year > best[iso][0]:
            best[iso] = (year, row["value"])
    return best


def main():
    tags = []
    with open(f"{ROOT}/demography_countries.csv") as handle:
        lines = [line for line in handle if not line.startswith("#") and line.strip()]
    for record in csv.DictReader(lines):
        tags.append(record["tag"])
    data = {key: fetch(code) for key, code in INDICATORS.items()}
    median = {key: statistics.median(value for _, value in found.values()) for key, found in data.items()}
    rows = []
    for tag in sorted(tags):
        if tag in SKIP:
            continue
        have = tag in data["primary"] and tag in data["manufactured"]
        source = tag
        basis = "worldbank"
        if not have and tag in TERRITORY:
            source = TERRITORY[tag]
            basis = f"territory:{source}"
            have = source in data["primary"] and source in data["manufactured"]
        if have:
            year = min(data["primary"][source][0], data["manufactured"][source][0])
            primary = data["primary"][source][1]
            manufactured = data["manufactured"][source][1]
            if basis == "worldbank":
                basis = f"worldbank:{year}"
        else:
            primary, manufactured = median["primary"], median["manufactured"]
            basis = "estimate"
        rows.append((tag, f"{primary:.2f}", f"{manufactured:.2f}", basis))
    header = (
        "# What every country charged on what came in, in 2016: the simple mean of its applied most-favoured-nation tariff\n"
        "# on primary products (food, raw materials, fuels, ores and metals) and on manufactured products, in percent.\n"
        "# Source: World Bank indicators TM.TAX.TCOM.SM.AR.ZS and TM.TAX.MANF.SM.AR.ZS (WTO/UNCTAD data), the latest\n"
        "# figure for 2008-2016. A territory takes its sovereign's schedule; a state with no figure takes the median\n"
        "# of the rest (`estimate`). Built by tools/build-tariffs.py. Sector rules are in tariff_specials.csv, and\n"
        "# the customs unions and free-trade areas that charge each other nothing in trade_blocs.csv.\n"
    )
    with open(f"{ROOT}/tariffs_2016.csv", "w", newline="") as handle:
        handle.write(header)
        writer = csv.writer(handle)
        writer.writerow(["tag", "primary", "manufactured", "basis"])
        writer.writerows(rows)
    print(len(rows), "countries;", sum(1 for r in rows if r[3] == "estimate"), "estimated")


if __name__ == "__main__":
    main()
