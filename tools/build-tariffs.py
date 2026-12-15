#!/usr/bin/env python3
"""Builds assets/economy/tariffs_2016.csv: what every country charged on imports in 2016.

Source: the World Bank's indicators TM.TAX.TCOM.SM.AR.ZS (tariff rate, applied, simple mean, primary products, %) and
TM.TAX.MANF.SM.AR.ZS (the same for manufactured products), which come from the WTO/UNCTAD tariff data: the most-favoured
nation rates a country charges anyone it has no better deal with. For each country the latest figure for 2008-2016 is
taken. No other dataset is needed; the sector-specific rules (`tariff_specials.csv`) and the customs unions and free-trade
areas (`trade_blocs.csv`) are written by hand beside it.

Countries the World Bank has no figure for:
  * a few are filled from other published figures (`FOUND`: Taiwan, Kosovo, Eritrea, Turkmenistan, Libya, Iraq), and
    Equatorial Guinea takes its customs union's (Cameroon's);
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
# Countries the World Bank series has nothing recent for, filled from other published figures. Each is
# (primary %, manufactured %, basis). Where only one figure was found, it stands for both, and the basis says so.
FOUND = {
    # WTO World Tariff Profiles 2016: Chinese Taipei's applied MFN means in 2015 were 15.9% on agricultural and 4.8% on
    # non-agricultural goods. The World Bank's primary and manufactured classes are not the WTO's, so they are scaled by the
    # median ratio between the two for the ~50 countries both publish (primary / agricultural 0.68, manufactured /
    # non-agricultural 0.945): 15.9 x 0.68 and 4.8 x 0.945.
    "TWN": (10.81, 4.54, "wto:2015:converted"),
    # Kosovo charged a flat 10% on most goods, with CEFTA trade free: an average applied rate of about 5.3% (Global Trade and
    # Customs Journal, 2013; the same figure stands for both).
    "KOS": (5.30, 5.30, "kosovo:2013:average"),
    # Eritrea and Turkmenistan: the World Bank's last figures, 2006 and 2002 (primary products, and all products for the
    # manufactured rate, which was not published separately).
    "ERI": (9.24, 9.56, "worldbank:2006:all-products"),
    "TKM": (14.73, 5.35, "worldbank:2002:all-products"),
    # Libya: the WTO's applied MFN mean (all products), 4.5%, the nearest published (2024; Libya's schedule changed little).
    "LBY": (4.50, 4.50, "wto:2024:all-products"),
    # Iraq charged a flat 5% reconstruction tariff until the 2016 multi-rate schedule (published sources differ on what
    # applied in 2016, so this is approximate).
    "IRQ": (5.00, 5.00, "iraq:flat-5"),
}
# Equatorial Guinea is in the Central African customs union (CEMAC), whose members share one external tariff: it takes
# Cameroon's schedule.
FOLLOWS = {"GNQ": "CMR"}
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
        if not have and tag in FOUND:
            primary, manufactured, basis = FOUND[tag]
            rows.append((tag, f"{primary:.2f}", f"{manufactured:.2f}", basis))
            continue
        if not have and tag in FOLLOWS:
            source = FOLLOWS[tag]
            basis = f"bloc:{source}"
            have = source in data["primary"] and source in data["manufactured"]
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
