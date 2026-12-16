//! End-to-end checks against the province map the game actually ships.
//!
//! The unit tests work on hand-built rasters a few pixels across. These load
//! the real 8192x4096 artwork and its definitions, which is the only way to
//! catch the failures that only appear at scale: a colour painted but never
//! defined, a state that lost all its provinces, a province index that
//! overflows the raster.

use std::path::PathBuf;

use moc_map::{Continent, ProvinceRaster, definitions};

fn map_directory() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join("assets")
        .join("map")
}

fn hierarchy() -> moc_map::Hierarchy {
    let directory = map_directory();
    assert!(
        directory.join(definitions::PROVINCES_FILE).exists(),
        "the map definitions are missing from {}",
        directory.display()
    );
    moc_map::load_hierarchy(&directory).expect("the shipped map must assemble")
}

fn raster(hierarchy: &moc_map::Hierarchy) -> ProvinceRaster {
    let path = map_directory().join(definitions::PROVINCE_IMAGE);
    assert!(
        path.exists(),
        "provinces.png is missing at {}",
        path.display()
    );
    ProvinceRaster::load(&path, hierarchy).expect("the shipped province map must load")
}

#[test]
fn the_shipped_hierarchy_assembles() {
    let world = hierarchy();
    let counts = world.counts();

    // Assembly already rejects orphans, duplicate colours and empty groupings,
    // so reaching this point proves the map is internally consistent. These
    // bounds simply catch the map being replaced by something far smaller.
    assert!(
        counts.provinces > 10_000,
        "only {} provinces, which is too coarse for city-sized units",
        counts.provinces
    );
    assert!(counts.states > 2_000, "only {} states", counts.states);
    assert!(counts.regions > 100, "only {} regions", counts.regions);
    assert_eq!(counts.continents, 11, "every continent should be populated");
}

#[test]
fn every_continent_has_provinces_and_asia_is_split() {
    let world = hierarchy();
    for continent in Continent::ALL {
        let provinces = world.provinces_of_continent(continent);
        assert!(
            !provinces.is_empty(),
            "{} has no provinces",
            continent.name()
        );
    }

    // The whole point of splitting Asia: none of the three should dominate the
    // way a single Asia would.
    let asia = world.provinces_of_continent(Continent::Asia).len();
    let middle_east = world.provinces_of_continent(Continent::MiddleEast).len();
    let india = world.provinces_of_continent(Continent::India).len();
    let central_asia = world.provinces_of_continent(Continent::CentralAsia).len();
    let siberia = world.provinces_of_continent(Continent::Siberia).len();
    assert!(middle_east > 100, "the Middle East is nearly empty");
    assert!(india > 100, "India is nearly empty");
    assert!(central_asia > 100, "Central Asia is nearly empty");
    assert!(siberia > 100, "Siberia is nearly empty");

    // No single piece of the old Asia should dominate the way one Asia did.
    let europe = world.provinces_of_continent(Continent::Europe).len();
    for (name, count) in [
        ("Asia", asia),
        ("the Middle East", middle_east),
        ("India", india),
        ("Central Asia", central_asia),
        ("Siberia", siberia),
    ] {
        assert!(
            count < europe * 2,
            "{name} has {count} provinces against Europe's {europe}, which is the \
             imbalance splitting Asia was meant to remove"
        );
    }
}

#[test]
fn continents_do_not_stop_at_country_borders() {
    // Continents are geography. A country that straddles a continental
    // boundary has to be split by it, or the Urals would not exist on the map.
    let world = hierarchy();
    let raster = raster(&world);

    let continent_at = |lon: f32, lat: f32| -> Option<Continent> {
        world.continent_of_province(raster.at_world(lon, lat)?)
    };

    // Russia, either side of the Urals.
    assert_eq!(
        continent_at(37.6, 55.7),
        Some(Continent::Europe),
        "Moscow should be in Europe"
    );
    assert_eq!(
        continent_at(82.9, 55.0),
        Some(Continent::Siberia),
        "Novosibirsk should be in Siberia"
    );
    assert_eq!(
        continent_at(131.9, 43.1),
        Some(Continent::Siberia),
        "Vladivostok should be in Siberia"
    );

    // Turkey, either side of the Bosphorus.
    assert_eq!(
        continent_at(26.6, 41.6),
        Some(Continent::Europe),
        "Edirne, in Thrace, should be in Europe"
    );
    assert_eq!(
        continent_at(32.9, 39.9),
        Some(Continent::MiddleEast),
        "Ankara, in Anatolia, should be in the Middle East"
    );
    // The Aegean coast lies west of the Bosphorus but is squarely Anatolian.
    // A longitude-only test put all of this in Europe, which is why the rule
    // needs the Sea of Marmara as well.
    for (place, lon, lat) in [
        ("Izmir", 27.14, 38.42),
        ("Bodrum, in Mugla", 27.43, 37.03),
        ("Balikesir", 27.89, 39.65),
    ] {
        assert_eq!(
            continent_at(lon, lat),
            Some(Continent::MiddleEast),
            "{place} is in Anatolia and should not be in Europe"
        );
    }

    // The Sinai is Asian; the rest of Egypt, including the Red Sea coast on
    // the African side of the gulf, is not.
    assert_eq!(
        continent_at(33.80, 29.50),
        Some(Continent::MiddleEast),
        "the Sinai should be in the Middle East"
    );
    assert_eq!(
        continent_at(33.80, 25.50),
        Some(Continent::Africa),
        "the Red Sea coast, west of the gulf, should stay in Africa"
    );

    // New Guinea is one island and belongs to Oceania whole, even though a
    // border runs down the middle of it and the western half is Indonesian.
    assert_eq!(
        continent_at(140.70, -2.53),
        Some(Continent::Oceania),
        "Jayapura, in Indonesian Papua, should be in Oceania"
    );
    assert_eq!(
        continent_at(147.15, -9.44),
        Some(Continent::Oceania),
        "Port Moresby should be in Oceania"
    );
    // And the rest of Indonesia is still Asian.
    assert_eq!(
        continent_at(106.85, -6.20),
        Some(Continent::Asia),
        "Jakarta should be in Asia"
    );

    // Panama, either side of the canal. Most atlases put the Americas'
    // boundary at the Colombia border instead, which would leave all of
    // Panama in North America; the canal is the deliberate choice here.
    assert_eq!(
        continent_at(-82.43, 8.43),
        Some(Continent::NorthAmerica),
        "David, west of the canal, should be in North America"
    );
    assert_eq!(
        continent_at(-77.80, 8.20),
        Some(Continent::SouthAmerica),
        "the Darién, east of the canal, should be in South America"
    );
}

#[test]
fn central_asia_stands_apart_from_its_neighbours() {
    // The whole reason Central Asia is its own continent: it belongs to none
    // of the spheres around it.
    let world = hierarchy();
    let raster = raster(&world);

    let continent_at = |lon: f32, lat: f32| -> Option<Continent> {
        world.continent_of_province(raster.at_world(lon, lat)?)
    };

    for (place, lon, lat) in [
        ("Tashkent", 69.24, 41.30),
        ("Ashgabat", 58.38, 37.95),
        ("Bishkek", 74.60, 42.87),
        ("Ulaanbaatar", 106.92, 47.92),
    ] {
        assert_eq!(
            continent_at(lon, lat),
            Some(Continent::CentralAsia),
            "{place} should be in Central Asia"
        );
    }

    // And its neighbours are still their own continents.
    assert_eq!(continent_at(77.2, 28.6), Some(Continent::India)); // Delhi
    assert_eq!(continent_at(51.4, 35.7), Some(Continent::MiddleEast)); // Tehran
    assert_eq!(continent_at(116.4, 39.9), Some(Continent::Asia)); // Beijing
}

#[test]
fn the_tiers_partition_the_provinces() {
    // Every province must be reachable from exactly one state, one region and
    // one continent. A province counted twice would be double-counted by every
    // figure the grouping tiers derive.
    let world = hierarchy();
    let total = world.provinces().len();

    let from_states: usize = world
        .states()
        .iter()
        .map(|state| state.provinces.len())
        .sum();
    assert_eq!(from_states, total, "states do not partition the provinces");

    let from_continents: usize = Continent::ALL
        .iter()
        .map(|continent| world.provinces_of_continent(*continent).len())
        .sum();
    assert_eq!(
        from_continents, total,
        "continents do not partition the provinces"
    );
}

#[test]
fn the_artwork_matches_the_definitions() {
    let world = hierarchy();
    let raster = raster(&world);

    assert_eq!(raster.width(), 8192);
    assert_eq!(raster.height(), 4096);

    // A painted colour with no definition is the easiest mistake to make when
    // editing the map by hand, and it silently turns land into ocean.
    assert!(
        raster.undefined_colors().is_empty(),
        "the map paints {} colours that no province claims, starting with {}",
        raster.undefined_colors().len(),
        raster.undefined_colors()[0].0
    );

    // And every defined province must actually appear.
    let unpainted: Vec<&str> = world
        .provinces()
        .iter()
        .filter(|province| {
            raster
                .shape(province.id)
                .map(|shape| shape.is_empty())
                .unwrap_or(true)
        })
        .map(|province| province.name.as_str())
        .collect();
    assert!(
        unpainted.is_empty(),
        "{} provinces are defined but painted nowhere, e.g. {:?}",
        unpainted.len(),
        &unpainted[..unpainted.len().min(5)]
    );
}

#[test]
fn land_covers_a_believable_share_of_the_globe() {
    let world = hierarchy();
    let raster = raster(&world);

    let painted: u64 = raster.shapes().iter().map(|s| u64::from(s.pixels)).sum();
    let share = painted as f64 / (f64::from(raster.width()) * f64::from(raster.height()));

    // Land is about 29% of the Earth, and an equirectangular map stretches the
    // poles, so a third is right. Far outside that means the rasteriser is
    // leaking or dropping polygons.
    assert!(
        (0.25..0.40).contains(&share),
        "land covers {:.1}% of the map",
        share * 100.0
    );
}

#[test]
fn provinces_are_city_sized_rather_than_state_sized() {
    let world = hierarchy();
    let raster = raster(&world);

    let mut sizes: Vec<u32> = raster
        .shapes()
        .iter()
        .filter(|shape| !shape.is_empty())
        .map(|shape| shape.pixels)
        .collect();
    sizes.sort_unstable();

    let median = sizes[sizes.len() / 2];
    println!(
        "province pixels: min {}, median {}, max {}, count {}",
        sizes[0],
        median,
        sizes[sizes.len() - 1],
        sizes.len()
    );

    // At 8192x4096 a pixel is roughly 2.4 km across at the equator, so a
    // few hundred pixels is a city and its hinterland. If the median climbed
    // into the tens of thousands the subdivision would have stopped working.
    assert!(
        median < 20_000,
        "the median province is {median} pixels, which is a state not a city"
    );
}

#[test]
fn well_known_places_resolve_to_the_right_country() {
    // Picking is a single array read through the raster, and it is what a click
    // on the map resolves through. Checking real coordinates catches a flipped
    // axis or an off-by-one in the projection immediately.
    let world = hierarchy();
    let raster = raster(&world);

    for (place, lon, lat, country) in [
        ("Paris", 2.35, 48.85, "FRA"),
        ("Tokyo", 139.69, 35.68, "JPN"),
        ("Buenos Aires", -58.38, -34.60, "ARG"),
        ("Cairo", 31.24, 30.04, "EGY"),
        ("Denver", -104.99, 39.74, "USA"),
        ("Perth", 115.86, -31.95, "AUS"),
    ] {
        let province = raster
            .at_world(lon, lat)
            .unwrap_or_else(|| panic!("{place} landed in the ocean"));
        let state = world
            .state(world.province(province).unwrap().state)
            .expect("every province has a state");
        assert_eq!(
            state.country.as_deref(),
            Some(country),
            "{place} resolved to `{}` in {:?}, expected {country}",
            state.name,
            state.country
        );
    }
}

#[test]
fn the_open_ocean_belongs_to_no_province() {
    let world = hierarchy();
    let raster = raster(&world);

    // Deep in the South Pacific and the mid-Atlantic, far from any island.
    for (place, lon, lat) in [
        ("South Pacific", -140.0, -40.0),
        ("mid-Atlantic", -35.0, 10.0),
        ("Indian Ocean", 80.0, -40.0),
    ] {
        assert_eq!(
            raster.at_world(lon, lat),
            None,
            "{place} was claimed by a province"
        );
    }
}

#[test]
fn adjacency_is_recorded_once_per_pair_and_never_self_referential() {
    let world = hierarchy();
    let raster = raster(&world);
    let adjacency = raster.adjacency();

    assert!(
        adjacency.len() > 10_000,
        "only {} adjacencies for {} provinces",
        adjacency.len(),
        world.provinces().len()
    );

    let mut seen = std::collections::HashSet::with_capacity(adjacency.len());
    for &(a, b) in adjacency {
        assert_ne!(a, b, "a province is recorded as its own neighbour");
        assert!(a < b, "adjacency pairs should be ordered");
        assert!(seen.insert((a, b)), "duplicate adjacency {a} - {b}");
    }
}

#[test]
#[ignore = "traces the full 8192x4096 map; run explicitly with --ignored"]
fn tracing_the_whole_world_is_feasible() {
    let world = hierarchy();
    let raster = raster(&world);

    let started = std::time::Instant::now();
    let outlines = moc_map::trace(
        &raster,
        world.provinces().len(),
        &moc_map::TraceOptions::default(),
    );
    let elapsed = started.elapsed();

    let traced = outlines.iter().filter(|o| !o.is_empty()).count();
    let points: usize = outlines
        .iter()
        .map(moc_map::ProvinceOutline::point_count)
        .sum();
    println!(
        "traced {traced}/{} provinces into {points} points in {:.1} s",
        world.provinces().len(),
        elapsed.as_secs_f64()
    );

    // Every painted province must come out with an outline; a province that
    // traces to nothing would simply vanish from the overlay.
    assert!(
        traced as f64 > world.provinces().len() as f64 * 0.99,
        "only {traced} of {} provinces produced an outline",
        world.provinces().len()
    );
}

#[test]
fn the_shipped_population_covers_both_start_dates() {
    let world = hierarchy();
    let table =
        moc_map::PopulationTable::load(&map_directory(), &world).expect("population.csv must load");

    assert_eq!(
        table.years(),
        [1836, 2016],
        "the map must carry a figure for every scenario's opening year"
    );

    for &year in table.years() {
        let column = table.column(year).unwrap();
        assert_eq!(
            column.len(),
            world.provinces().len(),
            "{year} must have a figure for every province"
        );
    }
}

#[test]
fn world_population_is_right_for_both_eras() {
    // The point of these bounds is to catch a distribution that has silently
    // lost or duplicated people, which is exactly what an apportionment bug
    // looks like. They are wide enough that refining an individual country's
    // figure will not trip them.
    let world = hierarchy();
    let table = moc_map::PopulationTable::load(&map_directory(), &world).unwrap();

    let total =
        |year: i32| -> u64 { moc_map::Totals::new(&world, table.column(year).unwrap()).world() };

    let historic = total(1836);
    assert!(
        (900_000_000..=1_300_000_000).contains(&historic),
        "the world of 1836 held about 1.1 billion people, not {historic}"
    );
    let modern = total(2016);
    assert!(
        (7_000_000_000..=8_000_000_000).contains(&modern),
        "the world of 2016 held about 7.4 billion people, not {modern}"
    );
    assert!(
        modern > historic * 5,
        "population grew about sevenfold between the two scenarios"
    );
}

#[test]
fn every_tier_sums_to_the_same_world() {
    // The hierarchy's promise is that a grouping is nothing but its members.
    // Totalling the world four different ways must therefore give one answer.
    let world = hierarchy();
    let table = moc_map::PopulationTable::load(&map_directory(), &world).unwrap();
    let column = table.column(2016).unwrap();
    let totals = moc_map::Totals::new(&world, column);

    let by_province = totals.world();
    let by_state: u64 = world.states().iter().map(|s| totals.state(s.id)).sum();
    let by_region: u64 = world.regions().iter().map(|r| totals.region(r.id)).sum();
    let by_continent: u64 = Continent::ALL
        .iter()
        .map(|&continent| totals.continent(continent))
        .sum();

    assert_eq!(by_state, by_province, "states must sum to the world");
    assert_eq!(by_region, by_province, "regions must sum to the world");
    assert_eq!(
        by_continent, by_province,
        "continents must sum to the world"
    );
}

#[test]
fn populations_land_where_the_people_actually_are() {
    // Spot checks against figures anyone can verify. Each is a place where a
    // plausible modelling mistake would show up plainly: Siberia is where an
    // area-weighted distribution goes wrong, Bangladesh is where a purely
    // city-weighted one does, and the American West is the case that no
    // transform of modern data gets right without being told.
    let world = hierarchy();
    let table = moc_map::PopulationTable::load(&map_directory(), &world).unwrap();
    let now = moc_map::Totals::new(&world, table.column(2016).unwrap());
    let then = moc_map::Totals::new(&world, table.column(1836).unwrap());

    let check = |label: &str, value: u64, low: u64, high: u64| {
        assert!(
            (low..=high).contains(&value),
            "{label}: expected between {low} and {high}, got {value}"
        );
    };

    check(
        "China in 2016",
        now.country("CHN"),
        1_300_000_000,
        1_450_000_000,
    );
    check(
        "Bangladesh in 2016",
        now.country("BGD"),
        140_000_000,
        180_000_000,
    );
    check(
        "Australia in 2016",
        now.country("AUS"),
        20_000_000,
        30_000_000,
    );
    check(
        "Siberia in 2016",
        now.continent(Continent::Siberia),
        25_000_000,
        55_000_000,
    );

    check(
        "China in 1836",
        then.country("CHN"),
        350_000_000,
        450_000_000,
    );
    check(
        "the United States in 1836",
        then.country("USA"),
        14_000_000,
        18_000_000,
    );
    // The one the model cannot derive and has to be told: in 1836 Siberia is a
    // fur trade and a penal colony, not the fifth of Russia it is now.
    check(
        "Siberia in 1836",
        then.continent(Continent::Siberia),
        3_000_000,
        9_000_000,
    );
    check(
        "Antarctica in 1836",
        then.continent(Continent::Antarctica),
        0,
        0,
    );
}

#[test]
fn every_province_name_is_unique() {
    let world = hierarchy();
    let mut names: Vec<&str> = world.provinces().iter().map(|p| p.name.as_str()).collect();
    names.sort_unstable();
    let mut deduped = names.clone();
    deduped.dedup();
    assert_eq!(
        names.len(),
        deduped.len(),
        "province names must be unique so the sidebar and search never show \
         two provinces under the same label"
    );
}

#[test]
fn well_known_cities_name_their_province() {
    // The point of naming provinces after their largest city: clicking on the
    // province containing a well-known city should show that city's name, not
    // a placeholder.
    let world = hierarchy();
    let raster = raster(&world);

    // Exact coordinates from Natural Earth's populated-places layer, the same
    // dataset the generator resolves against — a city a fraction of a degree
    // off can land in a neighbouring auto-generated province, since province
    // boundaries are grown pixel by pixel rather than drawn around cities.
    for (city, lon, lat) in [
        ("Paris", 2.352992_f32, 48.858092_f32),
        ("Tokyo", 139.749_47_f32, 35.686963_f32),
        ("Moscow", 37.613_58_f32, 55.75411_f32),
        ("London", -0.118668_f32, 51.501_94_f32),
        // New York itself is no longer one place on this map — it is drawn as
        // its boroughs — so these coordinates, lower Manhattan, are expected
        // to land in the province named for the borough.
        ("Manhattan", -73.995_72_f32, 40.721_56_f32),
    ] {
        let province = raster
            .at_world(lon, lat)
            .unwrap_or_else(|| panic!("{city} landed in the ocean"));
        let name = &world.province(province).unwrap().name;
        assert!(
            name.contains(city),
            "expected the province at {city} to be named after it, got `{name}`"
        );
    }
}

#[test]
fn historical_names_only_apply_to_the_year_they_are_authored_for() {
    let world = hierarchy();
    let names = moc_map::HistoricalNames::load(&map_directory(), &world)
        .expect("historical_names.csv must load");
    assert!(
        !names.is_empty(),
        "the shipped map should carry at least the well-known 1836 renamings"
    );

    // Istanbul is the flagship case: renamed in 1930, so the grand campaign of
    // 1836 must see Constantinople.
    let raster = raster(&world);
    let istanbul = raster
        .at_world(28.98, 41.01)
        .expect("Istanbul must land on a province");
    assert_eq!(names.name_for(1836, istanbul), Some("Constantinople"));
    // No override exists for 2016: the province keeps its `provinces.csv` name.
    assert_eq!(names.name_for(2016, istanbul), None);
    assert_eq!(world.province(istanbul).unwrap().name, "Istanbul");
}

#[test]
fn the_shipped_capitals_all_resolve() {
    // Every line in `capitals.csv` names a province that has to exist inside
    // the country or state it claims. The loader warns and skips a line it
    // cannot place, which keeps a campaign playable — and would also let the
    // whole file quietly rot, so the count is pinned here instead.
    let hierarchy = hierarchy();
    let capitals = moc_map::Capitals::load(&map_directory(), &hierarchy);
    assert!(
        !capitals.is_empty(),
        "the capitals table should have loaded"
    );

    for (tag, city) in [
        ("GBR", "London"),
        ("FRA", "Paris"),
        ("RUS", "Moscow"),
        ("JPN", "Tokyo"),
        ("BRA", "Brasília"),
        ("AUS", "Canberra"),
        ("MUS", "Port Louis"),
    ] {
        let province = capitals
            .country(tag, 2016)
            .unwrap_or_else(|| panic!("{tag} has no capital"));
        // The map disambiguates repeated names in brackets, so London is
        // painted "London (Lambeth)" and the file quite reasonably says
        // "London".
        let painted = &hierarchy.province(province).unwrap().name;
        assert!(
            painted == city || painted.starts_with(&format!("{city} (")),
            "{tag} should be run from {city}, not {painted}"
        );
    }
}

#[test]
fn a_state_capital_is_the_seat_rather_than_the_biggest_town() {
    // The whole reason the override file exists. Albany governs New York and
    // Springfield governs Illinois, and no amount of counting heads produces
    // either.
    let hierarchy = hierarchy();
    let capitals = moc_map::Capitals::load(&map_directory(), &hierarchy);
    let state_of = |key: &str| {
        hierarchy
            .states()
            .iter()
            .find(|state| state.key == key)
            .unwrap_or_else(|| panic!("no state `{key}`"))
            .id
    };
    for (key, city) in [
        ("usa_new_york", "Albany"),
        ("usa_ohio", "Columbus"),
        ("usa_california", "Sacramento"),
        // The redrawn Indianapolis province is far smaller than Richmond's, so
        // the default rule would seat Indiana at the wrong end of the state.
        ("usa_indiana", "Indianapolis"),
    ] {
        let province = capitals
            .state(state_of(key), 2016)
            .unwrap_or_else(|| panic!("{key} has no capital"));
        let painted = &hierarchy.province(province).unwrap().name;
        assert!(
            painted == city || painted.starts_with(&format!("{city} (")),
            "{key} should be seated at {city}, not {painted}"
        );
    }
}

#[test]
fn the_default_capital_is_the_largest_named_place() {
    // What answers for the other three and a half thousand states. Which city
    // that turns out to be depends on how the map was drawn — a redrawn
    // province keeps whatever population it was given — so this checks the
    // rule rather than pinning a name: the seat is a real place, never
    // numbered filler, and no other real place in the state out-populates it.
    let hierarchy = hierarchy();
    let population = moc_map::PopulationTable::load(&map_directory(), &hierarchy)
        .expect("the shipped population table must load");
    let column = population.column(1836).expect("1836 figures");

    let indiana = hierarchy
        .states()
        .iter()
        .find(|state| state.key == "usa_indiana")
        .expect("Indiana is on the map");
    let seat = moc_map::capitals::largest(
        hierarchy.provinces_of_state(indiana.id).iter().copied(),
        &hierarchy,
        column,
    )
    .expect("Indiana has provinces");

    let is_filler = |name: &str| {
        name.rsplit_once(' ')
            .is_some_and(|(_, tail)| tail.parse::<u32>().is_ok())
    };
    let people = |id: moc_map::ProvinceId| column.get(id.index()).copied().unwrap_or(0);
    let seat_name = &hierarchy.province(seat).unwrap().name;
    assert!(
        !is_filler(seat_name),
        "the seat of government is `{seat_name}`, which is numbered filler, not a place"
    );
    for id in hierarchy.provinces_of_state(indiana.id).iter().copied() {
        let province = hierarchy.province(id).unwrap();
        assert!(
            is_filler(&province.name) || people(id) <= people(seat),
            "`{}` out-populates the seat `{seat_name}`",
            province.name
        );
    }
}

#[test]
fn every_state_can_be_seated_somewhere() {
    // A holding with no capital has no construction labour and can never build
    // anything, so a state the rule cannot seat is a state that is dead to the
    // player. There must not be one.
    let hierarchy = hierarchy();
    let population = moc_map::PopulationTable::load(&map_directory(), &hierarchy)
        .expect("the shipped population table must load");
    let column = population.column(1836).unwrap_or(&[]);
    let mut unseated = Vec::new();
    for state in hierarchy.states() {
        let provinces = hierarchy.provinces_of_state(state.id);
        if provinces.is_empty() {
            continue;
        }
        if moc_map::capitals::largest(provinces.iter().copied(), &hierarchy, column).is_none() {
            unseated.push(state.key.as_str());
        }
    }
    assert!(
        unseated.is_empty(),
        "these states cannot be seated: {unseated:?}"
    );
}

#[test]
fn a_capital_is_the_one_the_scenario_s_own_century_had() {
    // The whole reason the table carries a year. A campaign opening in 1836
    // that ran Brazil from Brasília — a city built from nothing in the middle
    // of a continent in the 1950s — would be a plain anachronism.
    let hierarchy = hierarchy();
    let capitals = moc_map::Capitals::load(&map_directory(), &hierarchy);
    let name = |province: moc_map::ProvinceId| hierarchy.province(province).unwrap().name.clone();

    for (tag, victorian, modern) in [
        ("BRA", "Rio de Janeiro", "Brasília"),
        ("TUR", "Istanbul", "Ankara"),
        ("IND", "Kolkata", "Delhi"),
        ("AUS", "Melbourne", "Canberra"),
        ("JPN", "Kyoto", "Tokyo"),
        ("NGA", "Lagos", "Abuja"),
        ("PAK", "Karachi", "Islamabad"),
    ] {
        let then = capitals
            .country(tag, 1836)
            .unwrap_or_else(|| panic!("{tag} has no 1836 capital"));
        let now = capitals
            .country(tag, 2016)
            .unwrap_or_else(|| panic!("{tag} has no modern capital"));
        assert!(
            name(then).starts_with(victorian),
            "{tag} in 1836 should be {victorian}, got {}",
            name(then)
        );
        assert!(
            name(now).starts_with(modern),
            "{tag} in 2016 should be {modern}, got {}",
            name(now)
        );
    }

    // And a seat that never moved reads the same in both centuries.
    for tag in ["GBR", "FRA", "CHN"] {
        assert_eq!(
            capitals.country(tag, 1836),
            capitals.country(tag, 2016),
            "{tag} did not move its capital"
        );
    }
}

/// Every province filed under a state, by the state's key.
fn provinces_of(hierarchy: &moc_map::Hierarchy, key: &str) -> Vec<moc_map::ProvinceId> {
    let state = hierarchy
        .states()
        .iter()
        .find(|state| state.key == key)
        .unwrap_or_else(|| panic!("no state `{key}`"));
    hierarchy.provinces_of_state(state.id).to_vec()
}

#[test]
fn every_culture_the_map_places_is_one_the_catalogue_defines() {
    // The cross-file check. `province_cultures.csv` names cultures by key and
    // `assets/culture/cultures.csv` defines them, and nothing in either file
    // can catch a typo on its own — the distribution loader takes any string,
    // because it has no way to know what a culture is.
    let hierarchy = hierarchy();
    let table = moc_map::CultureTable::load(&map_directory(), &hierarchy);
    assert!(!table.is_empty(), "the culture table should have loaded");

    let assets = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
    let cultures =
        moc_core::Cultures::load(&assets).expect("the shipped culture catalogue must load");

    let mut unknown = std::collections::BTreeSet::new();
    for year in table.years() {
        for province in hierarchy.provinces() {
            for share in table.of(province.id, year) {
                if cultures.culture_by_key(&share.culture).is_none() {
                    unknown.insert(share.culture.clone());
                }
            }
        }
    }
    assert!(unknown.is_empty(), "no such cultures: {unknown:?}");
}

#[test]
fn japan_has_its_few_thousand_kurds_in_saitama_where_they_really_live() {
    // About two thousand Kurds live in Japan, most of them in Warabi and Kawaguchi in Saitama (the "Warabistan" of
    // the press), a few in Tokyo.
    let hierarchy = hierarchy();
    let table = moc_map::CultureTable::load(&map_directory(), &hierarchy);
    // A state's Kurds as a share of its people, summed over its provinces.
    let kurds_in = |state: &str| -> f64 {
        provinces_of(&hierarchy, state)
            .into_iter()
            .map(|id| {
                let shares = table.of(id, 2016);
                let total: f32 = shares.iter().map(|share| share.share).sum();
                let kurd: f32 = shares
                    .iter()
                    .filter(|share| share.culture == "kurd")
                    .map(|share| share.share)
                    .sum();
                f64::from(kurd / total.max(f32::EPSILON))
            })
            .sum()
    };
    assert!(kurds_in("jpn_saitama") > 0.0005, "Saitama has them");
    assert!(kurds_in("jpn_tokyo") > 0.0, "and Tokyo a few");
    assert_eq!(kurds_in("jpn_saka"), 0.0, "but not Osaka");
    // The rest of the people are still the same people, summing as before.
    let saitama = provinces_of(&hierarchy, "jpn_saitama");
    for id in saitama {
        let total: f32 = table.of(id, 2016).iter().map(|share| share.share).sum();
        assert!((total - 1.0).abs() < 0.001, "Saitama sums to {total}");
    }
}

#[test]
fn a_province_can_hold_several_peoples_and_one_of_them_can_be_tiny() {
    // The design's own ask, against the shipped data: a province's people are
    // split into groups by culture, and a group can be a small minority.
    // Indiana still has the Miami in it, and Louisiana is genuinely split.
    let hierarchy = hierarchy();
    let table = moc_map::CultureTable::load(&map_directory(), &hierarchy);

    let indiana = provinces_of(&hierarchy, "usa_indiana");
    assert!(
        indiana.iter().any(|&id| table.of(id, 1836).len() > 1),
        "some Indiana province should hold more than one people"
    );
    let miami = indiana
        .iter()
        .flat_map(|&id| table.of(id, 1836))
        .find(|share| share.culture == "miami")
        .expect("the Miami are still in Indiana in 1836");
    assert!(miami.share < 0.2, "and they are a small minority");

    // Louisiana is the one state in the Union with two languages, and the
    // shares should say so rather than rounding it to one.
    let cajun = provinces_of(&hierarchy, "usa_louisiana")
        .into_iter()
        .flat_map(|id| table.of(id, 1836))
        .find(|share| share.culture == "cajun")
        .expect("Louisiana is partly Cajun");
    assert!(cajun.share > 0.2 && cajun.share < 0.8);

    // A province's shares always sum to one, whatever the file said.
    for key in ["usa_indiana", "usa_louisiana", "can_quebec", "usa_texas"] {
        for id in provinces_of(&hierarchy, key) {
            let total: f32 = table.of(id, 1836).iter().map(|share| share.share).sum();
            assert!(
                (total - 1.0).abs() < 0.001,
                "a province of `{key}` has shares summing to {total}, not one"
            );
        }
    }
}

#[test]
fn a_province_splits_its_own_people_by_share() {
    // Five hundred of one culture and five hundred of another, out of a
    // thousand: the groups are the province's people, not the state's.
    let hierarchy = hierarchy();
    let table = moc_map::CultureTable::load(&map_directory(), &hierarchy);
    let id = provinces_of(&hierarchy, "usa_louisiana")
        .into_iter()
        .find(|&id| table.of(id, 1836).len() > 1)
        .expect("a Louisiana province holds several peoples");
    let groups = table.people(id, 1836, 1000);
    assert!(groups.len() > 1);
    assert_eq!(
        groups.iter().map(|(_, people)| people).sum::<u64>(),
        1000,
        "the groups should add back up to the province's whole population"
    );
}

#[test]
fn californian_and_cascadian_are_not_placed_in_1836() {
    // Both cultures are defined in `cultures.csv` for a later era, but the
    // 1836 map data deliberately does not place them — California, Oregon,
    // Washington, Idaho, Nevada and British Columbia should all read as the
    // placeholder (or, for British Columbia, as Canadian) rather than as
    // ranch country or a fur-trade culture that has not formed yet.
    let hierarchy = hierarchy();
    let table = moc_map::CultureTable::load(&map_directory(), &hierarchy);

    for key in [
        "usa_california",
        "usa_oregon",
        "usa_washington",
        "usa_idaho",
        "usa_nevada",
    ] {
        if !hierarchy.states().iter().any(|state| state.key == key) {
            continue;
        }
        for id in provinces_of(&hierarchy, key) {
            for share in table.of(id, 1836) {
                assert_ne!(
                    share.culture, "californian",
                    "`{key}` should not be Californian in 1836"
                );
                assert_ne!(
                    share.culture, "cascadian",
                    "`{key}` should not be Cascadian in 1836"
                );
            }
        }
    }
}

#[test]
fn texas_holds_the_starker_divide_and_indiana_holds_three_peoples() {
    let hierarchy = hierarchy();
    let table = moc_map::CultureTable::load(&map_directory(), &hierarchy);
    let peoples = |key: &str| -> std::collections::BTreeSet<String> {
        provinces_of(&hierarchy, key)
            .into_iter()
            .flat_map(|id| table.of(id, 1836))
            .map(|share| share.culture)
            .collect()
    };

    let texas = peoples("usa_texas");
    assert!(texas.contains("texan"), "Texas still has Texans");
    assert!(
        texas.contains("tejano"),
        "and now has Tejanos as a distinct people"
    );
    assert!(
        texas.contains("african_american"),
        "and African Americans, the sizable oversight"
    );

    assert!(
        peoples("usa_indiana").contains("potawatomi"),
        "Indiana should hold the Potawatomi alongside the Miami"
    );
}

/// A culture's share of one state's provinces, averaged province by province.
///
/// Province by province rather than head-count weighted, because the question is
/// where a people *lives*: a single lumped metropolis should not decide what
/// Utah or Montana is.
fn mean_share(
    hierarchy: &moc_map::Hierarchy,
    table: &moc_map::CultureTable,
    state: &str,
    year: i32,
    culture: &str,
) -> f32 {
    let provinces = provinces_of(hierarchy, state);
    let total: f32 = provinces
        .iter()
        .map(|&id| {
            table
                .of(id, year)
                .iter()
                .find(|share| share.culture == culture)
                .map_or(0.0, |share| share.share)
        })
        .sum();
    total / provinces.len() as f32
}

fn province_named<'a>(hierarchy: &'a moc_map::Hierarchy, name: &str) -> &'a moc_map::Province {
    hierarchy
        .provinces()
        .iter()
        .find(|province| province.name == name)
        .unwrap_or_else(|| panic!("no province named `{name}`"))
}

#[test]
fn every_american_land_province_has_2016_peoples() {
    // The 2016 scenario is authored for the whole United States, so no
    // American province should show as "Unwritten" in it.
    let hierarchy = hierarchy();
    let table = moc_map::CultureTable::load(&map_directory(), &hierarchy);

    let mut unwritten = Vec::new();
    for province in hierarchy.provinces().iter().filter(|province| {
        !province.is_water
            && hierarchy
                .state(province.state)
                .is_some_and(|state| state.key.starts_with("usa_"))
    }) {
        let shares = table.of(province.id, 2016);
        if shares
            .iter()
            .all(|share| share.culture == moc_map::cultures::FALLBACK)
        {
            unwritten.push(province.name.clone());
        }
    }
    assert!(
        unwritten.is_empty(),
        "{} American provinces have no 2016 peoples, e.g. {:?}",
        unwritten.len(),
        &unwritten[..unwritten.len().min(8)]
    );
}

#[test]
fn the_2016_united_states_follows_the_geography_it_was_written_from() {
    let hierarchy = hierarchy();
    let table = moc_map::CultureTable::load(&map_directory(), &hierarchy);
    let mean = |state: &str, culture: &str| mean_share(&hierarchy, &table, state, 2016, culture);
    // A regional people is part of its parent: the native-born Californian and
    // the Cascadian are West Coasters with a name, the German American is a
    // Midwesterner of German descent, the Texan a Southerner with a flag.
    let west = |state: &str| {
        mean(state, "west_coaster") + mean(state, "californian") + mean(state, "cascadian")
    };
    let midwest = |state: &str| mean(state, "midwesterner");

    // Utah is largely Yankee, from the Mormon settlement: the Latter-day Saints are
    // New Englanders by origin and are not a culture of their own.
    assert!(
        mean("usa_utah", "yankee") > 0.5,
        "Utah should be mostly Yankee"
    );

    // The West Coast's white majority is the West Coaster, and so is the
    // interior West that runs east from it.
    for state in [
        "usa_california",
        "usa_oregon",
        "usa_washington",
        "usa_nevada",
    ] {
        // California is also the largest Mexican American population in the
        // country, so its West Coast peoples are a plurality, not a majority.
        // Nevada is nearly three in ten Latino, so its West Coasters are half, not most.
        let needed = match state {
            "usa_california" => 0.35,
            "usa_nevada" => 0.45,
            _ => 0.5,
        };
        assert!(
            west(state) > needed,
            "`{state}` should be mostly West Coaster, Californian or Cascadian"
        );
    }

    // ...until it meets the Germans of Montana, the Dakotas and Idaho, who are
    // the Midwesterner of German descent...
    assert!(midwest("usa_north_dakota") > 0.5);
    assert!(midwest("usa_south_dakota") > 0.5);
    assert!(midwest("usa_montana") > 0.3);
    assert!(midwest("usa_idaho") > 0.2);
    assert!(
        mean("usa_north_dakota", "midwesterner") > 0.5
            && mean("usa_south_dakota", "midwesterner") > 0.5,
        "the Dakotas' Germans from Russia are Midwesterners"
    );
    // ...the Yankees of Utah and southeast Idaho...
    assert!(mean("usa_idaho", "yankee") > 0.2);
    // ...and the Southerners of Texas and eastern New Mexico.
    // Texas is Southern, and also the Tejano border and the Mexican American
    // cities: Southerner is its largest old stock, not its only people.
    // In the all-residents ancestry map most of Texas is Mexican, so the state is
    // Southerner and Texan in the east and north and Mexican American and Tejano
    // across the south, west and centre.
    assert!(mean("usa_texas", "dixie") + mean("usa_texas", "texan") > 0.3);
    assert!(
        mean("usa_texas", "texan") > 0.08,
        "Texans are a people of their own"
    );
    assert!(
        mean("usa_texas", "mexican_american") + mean("usa_texas", "tejano") > 0.3,
        "most of Texas is Mexican American or Tejano"
    );
    assert!(mean("usa_texas", "tejano") > 0.08);
    assert!(mean("usa_new_mexico", "dixie") > 0.1);
    let roswell = province_named(&hierarchy, "Roswell");
    let dixie_at_roswell = table
        .of(roswell.id, 2016)
        .iter()
        .find(|share| share.culture == "dixie")
        .map_or(0.0, |share| share.share);
    // East New Mexico is Little Texas and the Spanish-ancestry border at once.
    assert!(dixie_at_roswell > 0.2, "east New Mexico is Southern");

    // The Midwest, the South, the mountains.
    assert!(midwest("usa_ohio") > 0.3);
    assert!(mean("usa_west_virginia", "appalachian") > 0.5);
    assert!(mean("usa_georgia", "african_american") > 0.2);
    assert!(mean("usa_new_york", "yankee") > 0.35, "upstate is Yankee");
    assert!(mean("usa_vermont", "yankee") > 0.7);
}

#[test]
fn the_2016_cities_hold_the_peoples_they_were_asked_for() {
    let hierarchy = hierarchy();
    let table = moc_map::CultureTable::load(&map_directory(), &hierarchy);
    let share_in = |name: &str, culture: &str| {
        table
            .of(province_named(&hierarchy, name).id, 2016)
            .iter()
            .find(|share| share.culture == culture)
            .map_or(0.0, |share| share.share)
    };

    // New York is where Italian America lives.
    assert!(share_in("Manhattan (New York)", "italian_american") >= 0.12);
    assert!(
        share_in("Manhattan (New York)", "italian_american")
            > share_in("Los Angeles", "italian_american") * 3.0
    );
    // Korean Americans are a distinct presence in Los Angeles especially.
    assert!(share_in("Los Angeles", "korean_american") > 0.06);
    assert!(
        share_in("Los Angeles", "korean_american") > share_in("Seattle", "korean_american") * 2.0
    );
    // All three Asian American cultures are present on the West Coast, where
    // the merged identity and the specific ones sit side by side.
    for culture in ["asian_american", "chinese_american", "korean_american"] {
        assert!(share_in("Los Angeles", culture) > 0.0, "{culture}");
    }
    assert!(
        share_in("San Francisco (California)", "chinese_american")
            > share_in("San Francisco (California)", "korean_american")
    );
    // Cajun country is Cajun.
    for name in ["Lafayette (Louisiana)", "Houma (Louisiana)"] {
        let peoples = table.of(province_named(&hierarchy, name).id, 2016);
        assert_eq!(peoples[0].culture, "cajun", "{name} should be mostly Cajun");
        assert!(peoples[0].share > 0.38, "{name}");
    }
    // A Southern Black majority city, and a Northern one.
    assert!(share_in("Jackson (Mississippi)", "african_american") >= 0.4);
    assert!(share_in("Detroit", "african_american") > 0.3);
}

#[test]
fn the_2016_united_states_is_mixed_not_a_patchwork_of_pure_provinces() {
    // The brief asked for variety along borders, and for groups where you would
    // not expect them: African Americans in Chicago, New York, Los Angeles,
    // Seattle and Atlanta, and every big city holding several peoples.
    let hierarchy = hierarchy();
    let table = moc_map::CultureTable::load(&map_directory(), &hierarchy);
    let share_in = |name: &str, culture: &str| {
        table
            .of(province_named(&hierarchy, name).id, 2016)
            .iter()
            .find(|share| share.culture == culture)
            .map_or(0.0, |share| share.share)
    };

    // The Great Migration reached all of these, and further than the South.
    for name in [
        "Chicago",
        "Manhattan (New York)",
        "Los Angeles",
        "Seattle",
        "Atlanta",
        "Portland (Oregon)",
        "Denver",
        "Minneapolis",
        "Boston",
        "Detroit",
        "Phoenix",
    ] {
        assert!(
            share_in(name, "african_american") >= 0.05,
            "{name} should have a real African American community"
        );
    }
    // The Appalachian migration north, and Southerners well outside the South.
    assert!(share_in("Detroit", "appalachian") >= 0.05);
    assert!(share_in("Cincinnati", "appalachian") >= 0.1);
    assert!(share_in("Chicago", "dixie") >= 0.03);
    assert!(share_in("Los Angeles", "dixie") >= 0.025);
    // The Gulf coast's French South runs on into Texas.
    assert!(share_in("Houston", "cajun") >= 0.04);

    // Borders blend: the places where two peoples meet hold both.
    for (name, a, b) in [
        ("Roswell", "dixie", "west_coaster"),
        ("Idaho Falls", "yankee", "west_coaster"),
        ("Billings", "midwesterner", "crow"),
    ] {
        assert!(share_in(name, a) >= 0.12, "{name}: {a}");
        assert!(share_in(name, b) >= 0.12, "{name}: {b}");
    }

    let mut three = 0;
    let mut four = 0;
    let mut pure = 0;
    let mut land = 0;
    for province in hierarchy.provinces().iter().filter(|province| {
        !province.is_water
            && hierarchy
                .state(province.state)
                .is_some_and(|state| state.key.starts_with("usa_"))
    }) {
        land += 1;
        let shares = table.of(province.id, 2016);
        // The migrating American cultures are present a little everywhere.
        assert!(
            shares
                .iter()
                .any(|share| share.culture == "african_american"),
            "`{}` has no African Americans at all",
            province.name
        );
        if shares[0].share >= 0.95 {
            pure += 1;
        }
        let peoples = shares.iter().filter(|share| share.share >= 0.02).count();
        if peoples >= 3 {
            three += 1;
        }
        if peoples >= 4 {
            four += 1;
        }
    }
    assert!(
        pure * 20 < land,
        "{pure} of {land} provinces are essentially one culture"
    );
    assert!(
        three * 10 > land * 9,
        "nearly every province should hold three peoples of 2% or more"
    );
    assert!(
        four * 100 > land * 35,
        "a good share should hold four or more"
    );
}

#[test]
fn the_black_belt_is_an_arc_of_african_american_majorities_across_the_south() {
    // From the Mississippi Delta through the Alabama Black Prairie and Georgia
    // to the Carolinas: provinces where African Americans are the majority, set
    // against the uplands beside them where they are a small minority.
    let hierarchy = hierarchy();
    let table = moc_map::CultureTable::load(&map_directory(), &hierarchy);
    let share_in = |name: &str| {
        table
            .of(province_named(&hierarchy, name).id, 2016)
            .iter()
            .find(|share| share.culture == "african_american")
            .map_or(0.0, |share| share.share)
    };

    for name in [
        "Greenville (Mississippi)",
        "Montgomery",
        "Selma",
        "Albany (Georgia)",
        "Monroe",
    ] {
        assert!(share_in(name) >= 0.5, "{name} is in the Black Belt");
    }
    // The belt against the uplands beside it.
    assert!(share_in("Greenville (Mississippi)") > share_in("Tupelo") * 1.4);
    assert!(share_in("Montgomery") > share_in("Huntsville") * 2.5);
    assert!(share_in("Albany (Georgia)") > share_in("Dalton") * 3.0);
    assert!(
        share_in("Charleston (South Carolina)") > share_in("Greenville (South Carolina)") * 2.5
    );

    // And it is an arc rather than a handful of cities.
    let south = [
        "usa_alabama",
        "usa_arkansas",
        "usa_georgia",
        "usa_louisiana",
        "usa_mississippi",
        "usa_north_carolina",
        "usa_south_carolina",
        "usa_virginia",
    ];
    let majority = south
        .iter()
        .flat_map(|state| provinces_of(&hierarchy, state))
        .filter(|&id| {
            table
                .of(id, 2016)
                .iter()
                .any(|share| share.culture == "african_american" && share.share >= 0.5)
        })
        .count();
    assert!(
        majority >= 10,
        "only {majority} southern provinces are majority African American"
    );
}

#[test]
fn every_2016_american_culture_turns_up_well_outside_its_home() {
    // No culture should sit in one block of the map. Counting the states where a
    // culture has at least 5% of some province: the migrating, retiring and
    // diaspora cultures all reach far beyond where their map says they live.
    let hierarchy = hierarchy();
    let table = moc_map::CultureTable::load(&map_directory(), &hierarchy);

    let states_reached = |culture: &str, at_least: f32| {
        let mut states = std::collections::BTreeSet::new();
        for province in hierarchy.provinces() {
            let has = table
                .of(province.id, 2016)
                .iter()
                .any(|share| share.culture == culture && share.share >= at_least);
            if has && let Some(state) = hierarchy.state(province.state) {
                if state.key.starts_with("usa_") {
                    states.insert(state.key.clone());
                }
            }
        }
        states.len()
    };

    for (culture, at_least, states) in [
        ("yankee", 0.05, 40),
        ("midwesterner", 0.05, 33),
        ("dixie", 0.05, 30),
        ("appalachian", 0.05, 20),
        ("african_american", 0.05, 38),
        ("italian_american", 0.05, 22),
        ("west_coaster", 0.05, 17),
        ("asian_american", 0.05, 12),
        ("chinese_american", 0.03, 9),
        ("korean_american", 0.03, 8),
        ("cajun", 0.05, 4),
    ] {
        let reached = states_reached(culture, at_least);
        assert!(
            reached >= states,
            "`{culture}` reaches only {reached} states at {:.0}% (wanted {states})",
            at_least * 100.0
        );
    }
}

#[test]
fn the_2016_enclaves_are_where_they_actually_are() {
    // Communities outside their natural range, each pinned to the place that
    // carries it: the real-world pockets this was written from.
    let hierarchy = hierarchy();
    let table = moc_map::CultureTable::load(&map_directory(), &hierarchy);
    let share_in = |name: &str, culture: &str| {
        table
            .of(province_named(&hierarchy, name).id, 2016)
            .iter()
            .find(|share| share.culture == culture)
            .map_or(0.0, |share| share.share)
    };

    for (name, culture, at_least) in [
        // Italian America beyond New York: the mill towns, the Sicilian ports,
        // the mining and farming pockets of the West, and Florida.
        ("Utica", "italian_american", 0.25),
        ("Providence", "italian_american", 0.25),
        ("Pittsburgh", "italian_american", 0.15),
        ("Kansas City (Missouri)", "italian_american", 0.05),
        ("Tampa", "italian_american", 0.08),
        ("Trinidad (Colorado)", "italian_american", 0.1),
        ("Price", "italian_american", 0.1),
        ("Monterey", "italian_american", 0.1),
        ("New Orleans", "italian_american", 0.06),
        ("Las Vegas (Nevada)", "italian_american", 0.05),
        ("West Palm Beach", "italian_american", 0.08),
        // Germans in Texas, retirees in the Sun Belt.
        ("San Marcos (Texas)", "midwesterner", 0.12),
        ("Sarasota", "midwesterner", 0.17),
        ("Lake Havasu City", "midwesterner", 0.2),
        // Yankees: retirees, the Mormon corridor, the old Yankee Upper Peninsula.
        ("Sarasota", "yankee", 0.2),
        ("Safford", "yankee", 0.3),
        ("Powell", "yankee", 0.3),
        ("Traverse City", "yankee", 0.4),
        ("Flagstaff", "yankee", 0.1),
        // Okies, and the Hillbilly Highway north.
        ("Bakersfield", "dixie", 0.14),
        ("Bakersfield", "appalachian", 0.14),
        ("Klamath Falls", "dixie", 0.12),
        ("Kokomo", "appalachian", 0.15),
        ("Dayton", "appalachian", 0.15),
        ("Hobbs", "dixie", 0.4),
        // African Americans outside the South.
        ("Benton Harbor", "african_american", 0.25),
        ("Lancaster", "african_american", 0.12),
        ("Kansas City (Kansas)", "african_american", 0.2),
        ("Gary", "african_american", 0.4),
        ("Omaha", "african_american", 0.12),
        ("Tulsa", "african_american", 0.12),
        // Asian America beyond the coasts.
        ("Yuba City", "asian_american", 0.11),
        ("Wausau", "asian_american", 0.05),
        ("Greenville (Mississippi)", "chinese_american", 0.015),
        // French Louisiana in Texas and on the Gulf.
        ("Beaumont", "cajun", 0.18),
        ("Houston", "cajun", 0.05),
        ("Galveston", "cajun", 0.08),
        ("Gulfport", "cajun", 0.1),
        // Californians in the mountains and in Texas.
        ("Austin", "west_coaster", 0.2),
        ("Missoula", "west_coaster", 0.35),
        ("Boise", "west_coaster", 0.4),
    ] {
        assert!(
            share_in(name, culture) >= at_least,
            "{name} should be at least {:.1}% {culture}, is {:.1}%",
            at_least * 100.0,
            share_in(name, culture) * 100.0
        );
    }
}

#[test]
fn the_2016_map_holds_the_real_communities_the_first_pass_left_out() {
    // Latino peoples, Native nations, Alaska Natives, the Asian and European
    // communities that hold their own towns: each of them is the biggest or a
    // large part of the places a visitor would expect.
    let hierarchy = hierarchy();
    let table = moc_map::CultureTable::load(&map_directory(), &hierarchy);
    let share_in = |name: &str, culture: &str| {
        table
            .of(province_named(&hierarchy, name).id, 2016)
            .iter()
            .find(|share| share.culture == culture)
            .map_or(0.0, |share| share.share)
    };

    for (name, culture, at_least) in [
        // The border and the Southwest.
        ("Laredo", "tejano", 0.7),
        ("McAllen", "tejano", 0.75),
        ("El Paso", "mexican_american", 0.7),
        ("Santa Fe (New Mexico)", "hispano", 0.4),
        ("Las Vegas (New Mexico)", "hispano", 0.6),
        ("Trinidad (Colorado)", "hispano", 0.4),
        ("Gallup", "navajo", 0.35),
        ("Farmington", "navajo", 0.35),
        ("El Centro", "mexican_american", 0.7),
        ("Garden City", "mexican_american", 0.3),
        ("Yakima", "mexican_american", 0.35),
        // Florida's and the Northeast's Latino peoples.
        ("Miami", "cuban_american", 0.28),
        ("Orlando", "puerto_rican", 0.2),
        ("Manhattan (New York)", "dominican_american", 0.06),
        ("Boston", "haitian_american", 0.03),
        // Native nations.
        ("Polson", "salish", 0.4),
        ("Mobridge", "lakota", 0.2),
        ("McAlester", "choctaw", 0.2),
        ("Ardmore", "chickasaw", 0.15),
        ("Lumberton", "lumbee", 0.4),
        ("Vernal", "ute", 0.12),
        ("Riverton", "shoshone", 0.2),
        ("Riverton", "arapaho", 0.2),
        ("Bemidji", "ojibwe", 0.2),
        ("Presque Isle", "acadian", 0.3),
        // Alaska and Hawaii.
        ("Bethel", "yupik", 0.5),
        ("Utqiaġvik", "inupiat", 0.5),
        ("Sitka", "tlingit_haida", 0.3),
        ("Atka", "aleut", 0.5),
        ("Honolulu", "japanese_american", 0.1),
        ("Honolulu", "filipino_american", 0.1),
        ("Honolulu", "native_hawaiian", 0.05),
        // Peoples with their own towns.
        ("Hancock", "midwesterner", 0.4),
        ("Grand Rapids", "midwesterner", 0.4),
        ("Fargo", "midwesterner", 0.4),
        ("Manchester (New Hampshire)", "franco_american", 0.2),
        ("Buffalo", "polish_american", 0.11),
        ("Fresno", "armenian_american", 0.04),
        ("Elko", "basque_american", 0.04),
    ] {
        assert!(
            share_in(name, culture) >= at_least,
            "{name} should be at least {:.1}% {culture}, is {:.1}%",
            at_least * 100.0,
            share_in(name, culture) * 100.0
        );
    }

    // Every culture the 2016 catalogue added is somewhere on the map in force.
    let assets = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
    let cultures = moc_core::Cultures::load(&assets).expect("catalogue");
    let added_for_2016 = [
        "mexican_american",
        "hispano",
        "puerto_rican",
        "cuban_american",
        "dominican_american",
        "salvadoran_american",
        "guatemalan_american",
        "ecuadorian_american",
        "irish_american",
        "polish_american",
        "franco_american",
        "portuguese_american",
        "amish",
        "jewish_american",
        "russian_american",
        "basque_american",
        "armenian_american",
        "arab_american",
        "vietnamese_american",
        "indian_american",
        "filipino_american",
        "hmong_american",
        "japanese_american",
        "native_hawaiian",
        "samoan_american",
        "haitian_american",
        "lakota",
        "apache",
        "pueblo",
        "choctaw",
        "creek",
        "crow",
        "blackfeet",
        "inupiat",
        "yupik",
        "athabaskan",
        "tlingit_haida",
        "aleut",
        "shoshone",
        "arapaho",
        "cheyenne",
        "nez_perce",
        "salish",
        "tohono_oodham",
        "osage",
        "comanche",
        "chickasaw",
        "lumbee",
        "wabanaki",
    ];
    let mut placed = std::collections::BTreeSet::new();
    for province in hierarchy.provinces() {
        for share in table.of(province.id, 2016) {
            if share.share >= 0.05 {
                placed.insert(share.culture);
            }
        }
    }
    for key in added_for_2016 {
        assert!(
            cultures.culture_by_key(key).is_some(),
            "`{key}` is not defined"
        );
        assert!(
            placed.contains(key),
            "`{key}` is defined but is 5% of no province in 2016"
        );
    }
}

#[test]
fn alaska_is_mostly_alaska_native_villages_not_one_colour() {
    // About five hundred of the provinces are Alaska; most of its land is the
    // homeland of one of five peoples, and the map should say so.
    let hierarchy = hierarchy();
    let table = moc_map::CultureTable::load(&map_directory(), &hierarchy);
    let natives = ["inupiat", "yupik", "athabaskan", "tlingit_haida", "aleut"];
    let alaska = provinces_of(&hierarchy, "usa_alaska");
    let led = alaska
        .iter()
        .filter(|&&id| natives.contains(&table.of(id, 2016)[0].culture.as_str()))
        .count();
    assert!(
        led * 100 > alaska.len() * 65,
        "{led} of {} Alaska provinces are led by an Alaska Native people",
        alaska.len()
    );
    for people in natives {
        assert!(
            alaska
                .iter()
                .any(|&id| table.of(id, 2016)[0].culture == people),
            "no Alaska province is led by the {people}"
        );
    }
}

#[test]
fn black_hubs_are_black_hubs_and_stand_apart_from_the_state_around_them() {
    // Cities that are African American centres now, whatever their history:
    // Detroit, Gary, Flint and Benton Harbor in the Great Lakes, East St. Louis,
    // and the Southern cities. Each leads its province, far above the state
    // around it, while the other peoples who live there are still on the map.
    let hierarchy = hierarchy();
    let table = moc_map::CultureTable::load(&map_directory(), &hierarchy);
    let share_in = |name: &str, culture: &str| {
        table
            .of(province_named(&hierarchy, name).id, 2016)
            .iter()
            .find(|share| share.culture == culture)
            .map_or(0.0, |share| share.share)
    };
    let leader_of = |name: &str| {
        table.of(province_named(&hierarchy, name).id, 2016)[0]
            .culture
            .clone()
    };

    for (name, at_least) in [
        ("Detroit", 0.48),
        ("Gary", 0.5),
        ("Flint", 0.44),
        ("Benton Harbor", 0.6),
        ("Belleville", 0.4),
        ("Memphis", 0.55),
        ("Jackson (Mississippi)", 0.6),
        ("Birmingham (Alabama)", 0.55),
        ("Montgomery", 0.55),
        ("New Orleans", 0.45),
        ("Savannah", 0.5),
        ("Macon", 0.55),
        ("Atlanta", 0.39),
        ("Cleveland", 0.3),
        ("Milwaukee", 0.27),
        ("Philadelphia", 0.27),
        ("St. Louis", 0.33),
    ] {
        assert!(
            share_in(name, "african_american") >= at_least,
            "{name} should be at least {:.0}% African American, is {:.0}%",
            at_least * 100.0,
            share_in(name, "african_american") * 100.0
        );
    }
    for name in [
        "Detroit",
        "Gary",
        "Flint",
        "Benton Harbor",
        "Memphis",
        "Jackson (Mississippi)",
        "Birmingham (Alabama)",
        "New Orleans",
    ] {
        assert_eq!(leader_of(name), "african_american", "{name} leads");
    }

    // The hub against the rest of its state: Gary is what separates Indiana's
    // northwest from everywhere else in Indiana, and Detroit does the same for
    // Michigan.
    for (hub, state) in [
        ("Gary", "usa_indiana"),
        ("Detroit", "usa_michigan"),
        ("Belleville", "usa_illinois"),
    ] {
        let rest = mean_share(&hierarchy, &table, state, 2016, "african_american");
        assert!(
            share_in(hub, "african_american") > rest * 3.0,
            "{hub} should stand well apart from the rest of {state} ({:.0}% vs a {:.0}% mean)",
            share_in(hub, "african_american") * 100.0,
            rest * 100.0
        );
    }

    // Everyone else who lives in a hub is still there.
    assert!(
        share_in("Gary", "mexican_american") >= 0.05,
        "East Chicago's Mexican Americans"
    );
    assert!(share_in("Gary", "italian_american") >= 0.04);
    assert!(share_in("Detroit", "arab_american") >= 0.05, "Dearborn");
    assert!(
        share_in("Detroit", "appalachian") >= 0.05,
        "the Hillbilly Highway"
    );
    assert!(share_in("Memphis", "dixie") >= 0.15);
    assert!(share_in("New Orleans", "cajun") >= 0.1);
}

#[test]
fn the_2016_map_is_not_one_big_block() {
    // Many peoples lead somewhere, no single culture covers a quarter of the
    // country's provinces, and about half of all provinces show a second culture
    // on the culture map. The regional peoples (Cascadian, Texan, Californian,
    // German American) lead on their home ground instead of sitting as a faint
    // layer under their parents.
    let hierarchy = hierarchy();
    let table = moc_map::CultureTable::load(&map_directory(), &hierarchy);

    let mut leaders: std::collections::BTreeMap<String, usize> = Default::default();
    let mut land = 0usize;
    let mut striped = 0usize;
    for province in hierarchy.provinces().iter().filter(|province| {
        !province.is_water
            && hierarchy
                .state(province.state)
                .is_some_and(|state| state.key.starts_with("usa_"))
    }) {
        land += 1;
        let shares = table.of(province.id, 2016);
        *leaders.entry(shares[0].culture.clone()).or_default() += 1;
        let pattern = {
            let leader = shares[0].share;
            shares.get(1).is_some_and(|second| {
                second.share >= 0.15 && (leader < 0.5 || second.share >= 0.6 * leader)
            })
        };
        if pattern {
            striped += 1;
        }
    }
    assert!(
        leaders.len() >= 32,
        "only {} cultures lead anywhere",
        leaders.len()
    );
    let biggest = leaders.values().max().copied().unwrap_or(0);
    assert!(
        biggest * 4 < land,
        "one culture leads {biggest} of {land} provinces"
    );
    assert!(
        striped * 100 >= land * 40,
        "only {striped} of {land} provinces show a second culture"
    );
    for regional in ["cascadian", "texan", "californian"] {
        assert!(
            leaders.get(regional).copied().unwrap_or(0) >= 1,
            "`{regional}` leads no province"
        );
    }
}

#[test]
fn irish_america_is_concentrated_where_it_really_is_and_leads_some_of_it() {
    let hierarchy = hierarchy();
    let table = moc_map::CultureTable::load(&map_directory(), &hierarchy);
    let share_in = |name: &str| {
        table
            .of(province_named(&hierarchy, name).id, 2016)
            .iter()
            .find(|share| share.culture == "irish_american")
            .map_or(0.0, |share| share.share)
    };

    for (name, at_least) in [
        ("Boston", 0.2),
        ("Newport", 0.3),
        ("Staten Island", 0.16),
        ("Albany (New York)", 0.2),
        ("Wilkes-Barre", 0.25),
        ("Wilmington (Delaware)", 0.16),
        ("Philadelphia", 0.12),
        ("Dubuque", 0.25),
        ("Chicago", 0.06),
        ("San Francisco (California)", 0.06),
        ("Savannah", 0.05),
    ] {
        assert!(
            share_in(name) >= at_least,
            "{name} should be at least {:.0}% Irish American, is {:.0}%",
            at_least * 100.0,
            share_in(name) * 100.0
        );
    }
    // Irish America leads in places, not only as a runner-up.
    let mut leads = 0;
    let mut tenth = std::collections::BTreeSet::new();
    for province in hierarchy.provinces() {
        let shares = table.of(province.id, 2016);
        if shares[0].culture == "irish_american" {
            leads += 1;
        }
        if shares
            .iter()
            .any(|share| share.culture == "irish_american" && share.share >= 0.1)
            && let Some(state) = hierarchy.state(province.state)
        {
            tenth.insert(state.key.clone());
        }
    }
    assert!(leads >= 2, "Irish America leads only {leads} provinces");
    assert!(
        tenth.len() >= 10,
        "Irish America reaches 10% in only {} states",
        tenth.len()
    );
}

#[test]
fn the_2016_map_follows_the_ancestry_map_it_was_checked_against() {
    // A county map of the most common ancestry of white North Americans shows
    // German as the plurality across the Midwest, the Plains, Montana, the
    // Idaho panhandle and Alaska; Spanish across New Mexico and the border;
    // Norwegian in the Red River Valley; French in northern New England; and
    // Portuguese on the Hawaiian islands. Each of those is pinned here.
    let hierarchy = hierarchy();
    let table = moc_map::CultureTable::load(&map_directory(), &hierarchy);
    let leader_of = |name: &str| {
        table.of(province_named(&hierarchy, name).id, 2016)[0]
            .culture
            .clone()
    };
    let share_in = |name: &str, culture: &str| {
        table
            .of(province_named(&hierarchy, name).id, 2016)
            .iter()
            .find(|share| share.culture == culture)
            .map_or(0.0, |share| share.share)
    };

    // German America leads across the middle of the country.
    let leads_in = |state: &str, culture: &str| {
        provinces_of(&hierarchy, state)
            .into_iter()
            .filter(|&id| table.of(id, 2016)[0].culture == culture)
            .count()
    };
    for (state, at_least) in [
        ("usa_iowa", 8),
        ("usa_nebraska", 10),
        ("usa_kansas", 12),
        ("usa_south_dakota", 15),
        ("usa_north_dakota", 8),
        ("usa_montana", 20),
        ("usa_wisconsin", 6),
    ] {
        assert!(
            leads_in(state, "midwesterner") >= at_least,
            "The Midwesterner should lead at least {at_least} provinces of {state}, leads {}",
            leads_in(state, "midwesterner")
        );
    }
    for name in ["Cedar Rapids", "Ames", "Mitchell", "Dickinson", "Hays"] {
        assert_eq!(leader_of(name), "midwesterner", "{name}");
    }

    // Spanish across New Mexico and the border.
    assert!(
        ["hispano", "mexican_american", "tejano"].contains(&leader_of("Albuquerque").as_str()),
        "Albuquerque is led by a Spanish-ancestry people"
    );
    assert_eq!(leader_of("Roswell"), "mexican_american");
    assert_eq!(leader_of("Las Vegas (New Mexico)"), "hispano");

    // Norwegian in the Red River Valley, French in northern Maine, Portuguese in Hawaii.
    assert_eq!(leader_of("Moorhead"), "midwesterner");
    assert_eq!(leader_of("Grand Forks"), "midwesterner");
    assert!(
        ["acadian", "franco_american"].contains(&leader_of("Presque Isle").as_str()),
        "northern Maine is French"
    );
    assert!(share_in("Lihue", "portuguese_american") >= 0.04);
    assert!(share_in("Wailuku", "portuguese_american") >= 0.04);

    // And the places the map showed as English, Scotch-Irish, Irish and Italian.
    assert_eq!(leader_of("Boston"), "irish_american");
    assert_eq!(leader_of("Staten Island"), "italian_american");
    assert!(
        share_in("Knoxville", "appalachian") >= 0.4,
        "Scotch-Irish in the mountains"
    );
}

#[test]
fn german_norwegian_and_midwestern_are_one_people_the_game_calls_midwesterner() {
    // German Americans, Norwegian Americans and the Midwesterner are the same
    // group of people, and the game calls them Midwesterner: there is no separate
    // German or Norwegian culture, and the Midwesterner leads nearly every
    // province of the Midwest and Plains, with their languages as its heritage.
    let hierarchy = hierarchy();
    let table = moc_map::CultureTable::load(&map_directory(), &hierarchy);
    let assets = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
    let cultures = moc_core::Cultures::load(&assets).expect("catalogue");

    for gone in [
        "german_american",
        "norwegian_american",
        "swedish_american",
        "danish_american",
        "scandinavian_american",
        "dutch_american",
        "finnish_american",
        "czech_american",
    ] {
        assert!(
            cultures.culture_by_key(gone).is_none(),
            "`{gone}` is the Midwesterner and should not be a culture of its own"
        );
    }
    let midwesterner = cultures
        .culture_by_key("midwesterner")
        .expect("midwesterner");
    for language in [
        "german",
        "norwegian",
        "swedish",
        "danish",
        "dutch",
        "finnish",
        "czech",
    ] {
        let id = cultures.language_by_key(language).expect(language).id;
        assert!(
            midwesterner.secondary.contains(&id),
            "{language} is a heritage language of the Midwesterner"
        );
    }

    let leads = |state: &str| {
        let provinces = provinces_of(&hierarchy, state);
        let led = provinces
            .iter()
            .filter(|&&id| table.of(id, 2016)[0].culture == "midwesterner")
            .count();
        (led, provinces.len())
    };
    for state in [
        "usa_iowa",
        "usa_nebraska",
        "usa_kansas",
        "usa_south_dakota",
        "usa_north_dakota",
        "usa_wisconsin",
        "usa_minnesota",
        "usa_indiana",
    ] {
        let (led, total) = leads(state);
        assert!(
            led * 10 >= total * 8,
            "the Midwesterner should lead 80% of {state}, leads {led} of {total}"
        );
    }
}

#[test]
fn the_2016_map_follows_the_all_residents_ancestry_map_and_the_amish_are_named() {
    // A second reference map counts everyone, not only white residents. It shows
    // Mexican as the largest group across most of California, south and central
    // Arizona and most of Texas; the Navajo as a large block of the Southwest;
    // Filipino leading most of Hawaii and the Native Hawaiians the Big Island;
    // Chinese leading San Francisco; and the white plurality of south-central
    // Alaska as German, which the game calls Midwesterner.
    let hierarchy = hierarchy();
    let table = moc_map::CultureTable::load(&map_directory(), &hierarchy);
    let assets = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
    let cultures = moc_core::Cultures::load(&assets).expect("catalogue");

    let leader_of = |name: &str| {
        table.of(province_named(&hierarchy, name).id, 2016)[0]
            .culture
            .clone()
    };
    let leads = |state: &str, culture: &str| {
        provinces_of(&hierarchy, state)
            .into_iter()
            .filter(|&id| table.of(id, 2016)[0].culture == culture)
            .count()
    };
    let leads_either = |state: &str| leads(state, "mexican_american") + leads(state, "tejano");

    assert!(leads_either("usa_california") >= 20, "California");
    assert!(leads_either("usa_arizona") >= 6, "Arizona");
    assert!(leads_either("usa_texas") >= 45, "Texas");
    assert!(
        leads("usa_arizona", "navajo") + leads("usa_new_mexico", "navajo") >= 12,
        "the Navajo Nation is a large block"
    );

    assert_eq!(leader_of("Lihue"), "filipino_american");
    assert_eq!(leader_of("Honolulu"), "filipino_american");
    assert_eq!(leader_of("Hilo"), "native_hawaiian");
    assert_eq!(leader_of("San Francisco (California)"), "chinese_american");
    assert_eq!(leader_of("Anchorage"), "midwesterner");

    // Pennsylvania German is the Amish, and is named so.
    assert!(cultures.culture_by_key("pennsylvania_german").is_none());
    let amish = cultures.culture_by_key("amish").expect("amish");
    assert_eq!(amish.name, "Amish");
    let amish_in = |name: &str| {
        table
            .of(province_named(&hierarchy, name).id, 2016)
            .iter()
            .find(|share| share.culture == "amish")
            .map_or(0.0, |share| share.share)
    };
    assert!(amish_in("Harrisburg") >= 0.25, "Lancaster County's Amish");
    assert!(amish_in("Mansfield") >= 0.2, "Holmes County's Amish");
}

#[test]
fn the_2016_cultures_do_not_leak_into_1836() {
    // Italian, Appalachian, West Coast and Asian American peoples are 2016's;
    // 1836 has its own distribution and must not borrow them.
    let hierarchy = hierarchy();
    let table = moc_map::CultureTable::load(&map_directory(), &hierarchy);
    assert!(table.years().any(|year| year == 1836));
    assert!(table.years().any(|year| year == 2016));

    let new_in_2016 = [
        "appalachian",
        "italian_american",
        "west_coaster",
        "asian_american",
        "chinese_american",
        "korean_american",
    ];
    for province in hierarchy.provinces() {
        for share in table.of(province.id, 1836) {
            assert!(
                !new_in_2016.contains(&share.culture.as_str()),
                "`{}` is placed in 1836 in `{}`",
                share.culture,
                province.name
            );
        }
    }
}

#[test]
fn the_unwritten_world_is_visibly_unwritten() {
    // Everywhere outside North America falls to the placeholder, which is wrong
    // and is supposed to look wrong. Pinning it means the day somebody writes
    // France, this test tells them the fallback is no longer universal.
    let hierarchy = hierarchy();
    let table = moc_map::CultureTable::load(&map_directory(), &hierarchy);

    for key in ["fra_ile_de_france", "chn_beijing", "jpn_tokyo"] {
        if !hierarchy.states().iter().any(|state| state.key == key) {
            continue;
        }
        for id in provinces_of(&hierarchy, key) {
            let shares = table.of(id, 1836);
            assert_eq!(
                shares.len(),
                1,
                "every province of `{key}` should be entirely the placeholder"
            );
            assert_eq!(shares[0].culture, moc_map::cultures::FALLBACK);
        }
    }
}

#[test]
fn what_grows_is_a_fact_about_the_province_not_its_state() {
    let hierarchy = hierarchy();
    let resources = moc_map::ResourceTable::load(&map_directory(), &hierarchy);

    // Every province carries its own row, so nearly the whole map can grow
    // something: only ice, open water and bare rock should come up empty.
    let farmable = hierarchy
        .provinces()
        .iter()
        .filter(|province| {
            resources
                .farming(province.id)
                .is_some_and(|farming| !farming.crops.is_empty())
        })
        .count();
    assert!(
        farmable * 10 > hierarchy.provinces().len() * 6,
        "only {farmable} of {} provinces can grow anything — the province farming table \
         is probably not loading",
        hierarchy.provinces().len()
    );

    // Indianapolis sits in the corn belt.
    let indianapolis = hierarchy
        .provinces()
        .iter()
        .find(|province| province.name == "Indianapolis")
        .expect("Indianapolis is on the map");
    let farming = resources
        .farming(indianapolis.id)
        .expect("Indianapolis has a farming row");
    assert!(farming.allows("corn"), "Indianapolis should grow corn");
    assert!(farming.arable > 0.0);
}

#[test]
fn the_ruc_of_quang_binh_are_a_few_hundred_people_in_one_province() {
    // The Rục of Minh Hóa district are written down at their true size inside
    // Quảng Bình, which is one province on the map.
    let hierarchy = hierarchy();
    let table = moc_map::CultureTable::load(&map_directory(), &hierarchy);
    let population = moc_map::PopulationTable::load(&map_directory(), &hierarchy)
        .expect("the shipped population table must load");

    let quang_binh = province_named(&hierarchy, "Đồng Hới");
    assert_eq!(
        hierarchy.state(quang_binh.state).unwrap().key,
        "vnm_qu_ng_binh",
        "Đồng Hới is Quảng Bình's one province"
    );
    let people = table.people(
        quang_binh.id,
        2016,
        u64::from(population.get(2016, quang_binh.id)),
    );
    let ruc = people
        .iter()
        .find(|(culture, _)| culture == "ruc")
        .map_or(0, |(_, count)| *count);
    assert!(
        (400..=1_000).contains(&ruc),
        "a few hundred Rục, not {ruc}: that is the size of the people"
    );
    assert_eq!(
        people[0].0, "viet",
        "the Vietnamese are the rest of Quảng Bình"
    );

    // Nowhere else, and not in 1836, where nothing in Vietnam is written.
    for province in hierarchy.provinces() {
        let anywhere = |year| {
            table
                .of(province.id, year)
                .iter()
                .any(|share| share.culture == "ruc")
        };
        assert!(!anywhere(1836), "{} has Rục in 1836", province.name);
        assert_eq!(
            anywhere(2016),
            province.id == quang_binh.id,
            "{} in 2016",
            province.name
        );
    }
}

/// The Canadian provinces of the map, by state key.
fn canadian_provinces(hierarchy: &moc_map::Hierarchy) -> Vec<moc_map::ProvinceId> {
    hierarchy
        .provinces()
        .iter()
        .filter(|province| !province.is_water)
        .filter(|province| {
            hierarchy
                .state(province.state)
                .is_some_and(|state| state.country.as_deref() == Some("CAN"))
        })
        .map(|province| province.id)
        .collect()
}

#[test]
fn every_canadian_land_province_has_2016_peoples() {
    let hierarchy = hierarchy();
    let table = moc_map::CultureTable::load(&map_directory(), &hierarchy);
    let provinces = canadian_provinces(&hierarchy);
    assert!(
        provinces.len() > 2000,
        "{} Canadian provinces",
        provinces.len()
    );
    for id in provinces {
        let shares = table.of(id, 2016);
        assert!(
            shares.iter().all(|share| share.culture != "other"),
            "{} is still the placeholder in 2016",
            hierarchy.province(id).unwrap().name
        );
        let total: f32 = shares.iter().map(|share| share.share).sum();
        assert!((total - 1.0).abs() < 0.01, "shares sum to {total}");
    }
}

#[test]
fn canada_reads_as_its_own_regions() {
    let hierarchy = hierarchy();
    let table = moc_map::CultureTable::load(&map_directory(), &hierarchy);
    let mean = |state: &str, culture: &str| mean_share(&hierarchy, &table, state, 2016, culture);

    // Each region is the people it is known for.
    // Quebec is Québécois in the south, and in the north Cree, Inuit and Innu.
    assert!(
        mean("can_quebec", "quebecois") > 0.45,
        "Quebec is Québécois"
    );
    assert!(mean("can_nunavut", "inuit") > 0.8, "Nunavut is Inuit");
    assert!(mean("can_newfoundland_and_labrador", "newfoundlander") > 0.6);
    assert!(mean("can_british_columbia", "cascadian") > 0.55);
    assert!(mean("can_ontario", "canadian") > 0.5);
    // The northern halves of the Prairie provinces are Cree and Dene country, so the
    // provincial averages sit lower than the farm belt to the south.
    for (state, at_least) in [
        ("can_alberta", 0.5),
        ("can_saskatchewan", 0.35),
        ("can_manitoba", 0.4),
    ] {
        assert!(
            mean(state, "prairie_canadian") > at_least,
            "{state} is Prairie"
        );
    }
    assert!(
        mean("can_northwest_territories", "dene") > 0.35,
        "the NWT is Dene"
    );
    assert!(mean("can_new_brunswick", "acadian") > 0.2);
    assert!(mean("can_nova_scotia", "cape_bretoner") > 0.03);

    // And the minorities are where they should be.
    assert!(mean("can_saskatchewan", "ukrainian_canadian") > 0.05);
    assert!(mean("can_manitoba", "metis") > 0.04);
    assert!(mean("can_saskatchewan", "cree") > 0.04);
    assert!(mean("can_ontario", "franco_ontarian") > 0.02);
}

#[test]
fn canadian_cities_hold_the_peoples_they_are_known_for() {
    let hierarchy = hierarchy();
    let table = moc_map::CultureTable::load(&map_directory(), &hierarchy);
    let share_in = |name: &str, culture: &str| {
        table
            .of(province_named(&hierarchy, name).id, 2016)
            .iter()
            .find(|share| share.culture == culture)
            .map_or(0.0, |share| share.share)
    };
    for (name, culture, at_least) in [
        // The big metros are the most mixed places in the country.
        ("Toronto", "chinese_canadian", 0.07),
        ("Toronto", "black_canadian", 0.06),
        ("Toronto", "italian_canadian", 0.05),
        ("Toronto", "punjabi_canadian", 0.04),
        ("Toronto", "tamil_canadian", 0.015),
        ("Vancouver", "chinese_canadian", 0.15),
        ("Vancouver", "punjabi_canadian", 0.08),
        ("Montréal", "quebecois", 0.45),
        ("Montréal", "arab_canadian", 0.05),
        ("Montréal", "jewish_canadian", 0.03),
        ("Montréal", "italian_canadian", 0.04),
        ("Winnipeg", "filipino_canadian", 0.1),
        ("Winnipeg", "metis", 0.06),
        ("Edmonton", "ukrainian_canadian", 0.08),
        ("Ottawa", "franco_ontarian", 0.1),
        ("Halifax", "black_canadian", 0.04),
        ("Québec", "quebecois", 0.89),
        ("St. John's", "newfoundlander", 0.8),
        // Towns that are one people's.
        ("Hearst", "franco_ontarian", 0.7),
        ("Edmundston", "acadian", 0.85),
        ("Sydney (Nova Scotia)", "cape_bretoner", 0.55),
        ("Gimli", "icelandic_canadian", 0.15),
        ("Norway House", "cree", 0.8),
        ("Iqaluit", "inuit", 0.5),
        ("Inuvik", "inuit", 0.25),
        ("Kitchener", "mennonite", 0.07),
        ("Dauphin", "ukrainian_canadian", 0.28),
        ("Sept-Îles", "innu", 0.12),
    ] {
        assert!(
            share_in(name, culture) >= at_least,
            "{name} should be at least {:.0}% {culture}, is {:.1}%",
            at_least * 100.0,
            share_in(name, culture) * 100.0
        );
    }
    // A Canadian city is not one people.
    for name in ["Toronto", "Vancouver", "Montréal", "Calgary", "Winnipeg"] {
        let peoples = table
            .of(province_named(&hierarchy, name).id, 2016)
            .iter()
            .filter(|share| share.share >= 0.04)
            .count();
        assert!(
            peoples >= 4,
            "{name} holds only {peoples} peoples of 4% or more"
        );
    }
}

#[test]
fn every_new_canadian_and_american_culture_is_placed_and_defined() {
    let hierarchy = hierarchy();
    let table = moc_map::CultureTable::load(&map_directory(), &hierarchy);
    let assets = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
    let cultures = moc_core::Cultures::load(&assets).expect("catalogue");

    // key, the share it must reach somewhere on the map.
    let added = [
        ("cree", 0.5),
        ("innu", 0.2),
        ("inuit", 0.8),
        ("dene", 0.6),
        ("metis", 0.2),
        ("northwest_coast", 0.3),
        ("coast_salish", 0.1),
        ("interior_salish", 0.2),
        ("newfoundlander", 0.8),
        ("prairie_canadian", 0.7),
        ("franco_ontarian", 0.6),
        ("ukrainian_canadian", 0.25),
        ("mennonite", 0.2),
        ("black_canadian", 0.04),
        ("chinese_canadian", 0.15),
        ("punjabi_canadian", 0.08),
        ("filipino_canadian", 0.1),
        ("italian_canadian", 0.04),
        ("portuguese_canadian", 0.02),
        ("tamil_canadian", 0.015),
        ("jewish_canadian", 0.03),
        ("arab_canadian", 0.05),
        ("cape_bretoner", 0.5),
        ("icelandic_canadian", 0.15),
        ("greek_american", 0.02),
        ("ukrainian_american", 0.02),
        ("iranian_american", 0.013),
        ("central_american", 0.02),
        ("colombian_american", 0.04),
        ("honduran_american", 0.025),
        ("venezuelan_american", 0.025),
        ("peruvian_american", 0.018),
        ("assyrian_american", 0.015),
        ("west_indian_american", 0.05),
        ("west_african_american", 0.02),
        ("somali_american", 0.02),
        ("cambodian_american", 0.02),
        ("hopi", 0.1),
        ("dakota", 0.1),
        ("california_indian", 0.2),
    ];
    let mut peak = std::collections::HashMap::<String, f32>::new();
    for province in hierarchy.provinces() {
        for share in table.of(province.id, 2016) {
            let entry = peak.entry(share.culture).or_default();
            *entry = entry.max(share.share);
        }
    }
    for (key, at_least) in added {
        assert!(
            cultures.culture_by_key(key).is_some(),
            "`{key}` is not defined"
        );
        let reached = peak.get(key).copied().unwrap_or(0.0);
        assert!(
            reached >= at_least,
            "`{key}` peaks at {:.1}% of a province, expected at least {:.1}%",
            reached * 100.0,
            at_least * 100.0
        );
    }
    // The Latter-day Saints are Yankee, not a culture of their own.
    assert!(
        cultures.culture_by_key("mormon").is_none(),
        "Mormon is folded into Yankee"
    );
    // None of them is a 1836 culture.
    for province in hierarchy.provinces() {
        for share in table.of(province.id, 1836) {
            assert!(
                !added.iter().any(|(key, _)| *key == share.culture),
                "`{}` is placed in 1836 in {}",
                share.culture,
                province.name
            );
        }
    }
}

#[test]
fn the_canadian_first_nations_that_cross_the_border_are_written_once() {
    // Peoples who live on both sides are one culture in both countries, not two.
    let hierarchy = hierarchy();
    let table = moc_map::CultureTable::load(&map_directory(), &hierarchy);
    let in_state = |state: &str, culture: &str| {
        let provinces: Vec<_> = hierarchy
            .provinces()
            .iter()
            .filter(|province| {
                hierarchy
                    .state(province.state)
                    .is_some_and(|candidate| candidate.key == state)
            })
            .map(|province| province.id)
            .collect();
        provinces.iter().any(|&id| {
            table
                .of(id, 2016)
                .iter()
                .any(|share| share.culture == culture && share.share >= 0.05)
        })
    };
    for (american, canadian, culture) in [
        ("usa_minnesota", "can_ontario", "ojibwe"),
        ("usa_maine", "can_new_brunswick", "wabanaki"),
        ("usa_montana", "can_alberta", "blackfeet"),
        ("usa_new_york", "can_ontario", "mohawk"),
        ("usa_washington", "can_british_columbia", "cascadian"),
    ] {
        assert!(in_state(american, culture), "{culture} in {american}");
        assert!(in_state(canadian, culture), "{culture} in {canadian}");
    }
}

#[test]
fn a_provincial_border_in_canada_is_not_a_wall() {
    // Peoples run over provincial and national borders along rivers, valleys and railways,
    // so a place beside a border holds a good deal of the people on the other side.
    let hierarchy = hierarchy();
    let table = moc_map::CultureTable::load(&map_directory(), &hierarchy);
    let share_in = |name: &str, culture: &str| {
        table
            .of(province_named(&hierarchy, name).id, 2016)
            .iter()
            .find(|share| share.culture == culture)
            .map_or(0.0, |share| share.share)
    };
    for (name, culture, at_least) in [
        // Ontario and Quebec, along the Ottawa River.
        ("Ottawa", "quebecois", 0.05),
        ("Cornwall", "quebecois", 0.08),
        ("Québec 201", "canadian", 0.12),
        ("Sherbrooke", "canadian", 0.04),
        // Quebec and the Maritimes, New Brunswick's two halves.
        ("Moncton", "acadian", 0.3),
        ("Saint John", "acadian", 0.1),
        // Ontario and Manitoba, and the Rockies.
        ("Kenora", "prairie_canadian", 0.2),
        ("Fort St. John", "prairie_canadian", 0.25),
        ("Fort St. John", "cascadian", 0.25),
        ("Cranbrook", "prairie_canadian", 0.1),
        // And across the border with the United States.
        ("Winnipeg", "midwesterner", 0.03),
        ("Regina", "midwesterner", 0.03),
        ("Sherbrooke", "yankee", 0.03),
    ] {
        assert!(
            share_in(name, culture) >= at_least,
            "{name} should be at least {:.0}% {culture}, is {:.1}%",
            at_least * 100.0,
            share_in(name, culture) * 100.0
        );
    }
    // And the walls that are real stay real: the Prairies and the coast do not become one.
    assert!(share_in("Calgary", "cascadian") < 0.03);
    assert!(share_in("Vancouver", "prairie_canadian") < 0.05);
}

#[test]
fn every_people_in_the_catalogue_is_on_the_2016_map() {
    let assets = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
    let cultures = moc_core::Cultures::load(&assets).expect("catalogue");
    assert!(
        cultures.cultures().len() >= 1_800,
        "the world's peoples are catalogued: {} cultures",
        cultures.cultures().len()
    );

    // No bucket categories made it in as if they were peoples.
    for culture in cultures.cultures() {
        assert!(
            !culture.name.starts_with("Other ") && !culture.name.contains("unspecified"),
            "`{}` is a bucket, not a people",
            culture.name
        );
    }

    // A spread of well-known peoples, from every inhabited continent, is there.
    let sample = [
        "yoruba",
        "igbo",
        "hausa",
        "zulu",
        "amhara",
        "kikuyu",
        "viet",
        "han",
        "tibetan",
        "javanese",
        "pashtun",
        "uyghur",
        "kazakh",
        "turkish",
        "mapuche",
        "aymara",
        "guarani",
        "maori_new_zealand",
        "aboriginal_australian",
        "sami",
        "basque",
        "welsh",
        "scottish",
        "catalan",
        "ukrainian",
    ];
    let present = sample
        .iter()
        .filter(|key| cultures.culture_by_key(key).is_some())
        .count();
    assert!(present >= 22, "only {present} of the sample are defined");

    // The people the first catalogue wrote for Vietnam, and the group that holds them.
    assert!(cultures.culture_by_key("ruc").is_some());
    assert!(
        cultures.culture_by_key("chut").is_some(),
        "the Chứt, whose Rục are already written"
    );

    // Every people the catalogue names is on the 2016 map somewhere: the one that is not is the
    // placeholder that stands for an unwritten province.
    let hierarchy = hierarchy();
    let table = moc_map::CultureTable::load(&map_directory(), &hierarchy);
    let placed: std::collections::HashSet<String> = hierarchy
        .provinces()
        .iter()
        .flat_map(|province| {
            table
                .of(province.id, 2016)
                .into_iter()
                .map(|share| share.culture)
                .collect::<Vec<_>>()
        })
        .collect();
    let missing: Vec<&str> = cultures
        .cultures()
        .iter()
        .map(|culture| culture.key.as_str())
        .filter(|key| *key != moc_map::cultures::FALLBACK && !placed.contains(*key))
        .collect();
    assert!(missing.is_empty(), "peoples that are nowhere: {missing:?}");
}

#[test]
fn the_worlds_peoples_speak_their_own_languages_not_a_stand_in() {
    let assets = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
    let cultures = moc_core::Cultures::load(&assets).expect("catalogue");

    // No group stand-in ("Chadic languages") is left: every people has a language of its own,
    // or the one the country speaks.
    assert!(
        cultures
            .languages()
            .iter()
            .all(|language| !language.key.starts_with("lang_")),
        "a group stand-in language survived"
    );

    // (people, primary language, a secondary one it should also have, if any)
    let expected: &[(&str, &str, Option<&str>)] = &[
        ("yoruba", "yoruba", None),
        ("baganda", "luganda", None),
        ("mossi", "moore", None),
        ("viet", "vietnamese", None),
        ("han", "chinese", None),
        ("jamaican", "english", Some("jamaican_patois")),
        ("scottish", "english", Some("scottish_gaelic")),
        ("swiss_german", "swiss_german", Some("german")),
        ("haitian", "haitian_creole", Some("french")),
        ("afrikaner", "afrikaans", Some("english")),
        ("sakha", "sakha", Some("russian")),
        ("quechua_and_kichwa", "quechua", Some("spanish")),
        ("afro_brazilian", "portuguese", None),
        ("muisca", "spanish", None),
    ];
    for (people, primary, secondary) in expected {
        let culture = cultures
            .culture_by_key(people)
            .unwrap_or_else(|| panic!("`{people}` is not defined"));
        let speaks = |key: &str, among: &[moc_core::LanguageId]| {
            cultures
                .language_by_key(key)
                .is_some_and(|language| among.contains(&language.id))
        };
        assert!(
            speaks(primary, &culture.primary),
            "`{people}` should speak `{primary}`"
        );
        if let Some(secondary) = secondary {
            let all: Vec<_> = culture.languages().collect();
            assert!(
                speaks(secondary, &all),
                "`{people}` should also speak `{secondary}`"
            );
        }
    }

    // A minority in Russia or China is not monolingual in a language of its own.
    for key in ["tuvan", "buryat", "evenk"] {
        let culture = cultures.culture_by_key(key).expect(key);
        let russian = cultures.language_by_key("russian").expect("russian").id;
        assert!(culture.speaks(russian), "`{key}` also speaks Russian");
    }
}

#[test]
fn a_people_whose_members_mostly_speak_the_countrys_language_lists_it_beside_its_own() {
    // Like the Cherokee, some of whom speak Cherokee and a lot of whom speak English: the
    // country's language is a primary language of such a people, not a second one.
    let assets = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
    let cultures = moc_core::Cultures::load(&assets).expect("catalogue");
    for (people, own, national) in [
        ("cherokee", "cherokee", "english"),
        ("cree", "cree", "english"),
        ("navajo", "navajo", "english"),
        ("ojibwe", "ojibwe", "english"),
        ("mohawk", "mohawk", "english"),
        ("nahua", "nahua", "spanish"),
        ("maya", "maya", "spanish"),
        ("mixtec", "mixtec", "spanish"),
        ("tuvan", "tuvan", "russian"),
        ("buryat", "buryat", "russian"),
        ("mari", "mari", "russian"),
    ] {
        let culture = cultures.culture_by_key(people).expect(people);
        let primary = |key: &str| {
            cultures
                .language_by_key(key)
                .is_some_and(|language| culture.primary.contains(&language.id))
        };
        assert!(primary(national), "`{people}` speaks {national} at home");
        // Their own language is still one of the languages they have, even where few speak it.
        let own_id = cultures.language_by_key(own).expect(own).id;
        assert!(culture.speaks(own_id), "`{people}` keeps {own}");
    }
}

/// The language mix of one province in 2016, as `(language, share)`.
fn language_mix(
    hierarchy: &moc_map::Hierarchy,
    province: moc_map::ProvinceId,
) -> Vec<(String, f32)> {
    let assets = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
    let catalogue = moc_core::Cultures::load(&assets).expect("catalogue");
    let cultures = moc_map::CultureTable::load(&map_directory(), hierarchy);
    let languages = moc_map::LanguageTable::load(&map_directory(), hierarchy);
    languages
        .of(province, 2016, &cultures, &catalogue)
        .into_iter()
        .map(|share| (share.culture, share.share))
        .collect()
}

fn language_share(mix: &[(String, f32)], language: &str) -> f32 {
    mix.iter()
        .find(|(key, _)| key == language)
        .map_or(0.0, |(_, share)| *share)
}

#[test]
fn a_provinces_languages_come_from_its_people_not_just_its_culture() {
    let hierarchy = hierarchy();
    let assets = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
    let catalogue = moc_core::Cultures::load(&assets).expect("catalogue");
    let cultures = moc_map::CultureTable::load(&map_directory(), &hierarchy);
    let languages = moc_map::LanguageTable::load(&map_directory(), &hierarchy);
    assert!(
        !languages.is_empty(),
        "province_languages.csv ships with the map"
    );

    // The Cherokee: most speak English, and more speak Cherokee in Oklahoma than in North Carolina.
    let cherokee_speakers = |state: &str| -> f32 {
        provinces_of(&hierarchy, state)
            .into_iter()
            .map(|id| {
                let cherokee_people = cultures
                    .of(id, 2016)
                    .iter()
                    .find(|share| share.culture == "cherokee")
                    .map_or(0.0, |share| share.share);
                cherokee_people * language_share(&language_mix(&hierarchy, id), "cherokee")
            })
            .fold(0.0, f32::max)
    };
    assert!(
        cherokee_speakers("usa_oklahoma") > cherokee_speakers("usa_north_carolina"),
        "Oklahoma should speak more Cherokee than North Carolina"
    );
    // ...but a province of Cherokee people is English-speaking nearly everywhere.
    let mut checked = 0;
    for id in provinces_of(&hierarchy, "usa_oklahoma")
        .into_iter()
        .chain(provinces_of(&hierarchy, "usa_north_carolina"))
    {
        let cherokee = cultures
            .of(id, 2016)
            .iter()
            .find(|share| share.culture == "cherokee")
            .map_or(0.0, |share| share.share);
        if cherokee < 0.1 {
            continue;
        }
        checked += 1;
        let mix = language_mix(&hierarchy, id);
        assert_eq!(
            mix[0].0, "english",
            "a mostly Cherokee province speaks English first"
        );
        assert!(language_share(&mix, "cherokee") > 0.0);
    }
    assert!(
        checked > 0,
        "there are provinces where the Cherokee are most of the people"
    );

    let _ = catalogue;
}

#[test]
fn language_and_culture_come_apart_where_they_should() {
    let hierarchy = hierarchy();
    let cultures = moc_map::CultureTable::load(&map_directory(), &hierarchy);

    // Provinces whose leading people is Cajun speak English first; only Acadiana speaks French.
    let mut cajun_led = 0;
    for province in hierarchy.provinces().iter().filter(|p| !p.is_water) {
        let shares = cultures.of(province.id, 2016);
        if shares[0].culture != "cajun" {
            continue;
        }
        cajun_led += 1;
        let mix = language_mix(&hierarchy, province.id);
        assert_eq!(
            mix[0].0, "english",
            "{} is Cajun but speaks English",
            province.name
        );
        assert!(language_share(&mix, "french") > 0.0);
    }
    assert!(cajun_led > 0);

    // The Amish speak Pennsylvania German at home.
    let amish = hierarchy
        .provinces()
        .iter()
        .filter(|p| !p.is_water)
        .max_by(|a, b| {
            let share = |id| {
                cultures
                    .of(id, 2016)
                    .iter()
                    .find(|s| s.culture == "amish")
                    .map_or(0.0, |s| s.share)
            };
            share(a.id).total_cmp(&share(b.id))
        })
        .unwrap();
    let mix = language_mix(&hierarchy, amish.id);
    assert!(
        language_share(&mix, "pennsylvania_german") > 0.1,
        "{}: {mix:?}",
        amish.name
    );

    // Spanish: the Rio Grande border speaks far more of it than the Midwest does.
    let spanish_in = |state: &str| -> f32 {
        provinces_of(&hierarchy, state)
            .into_iter()
            .map(|id| language_share(&language_mix(&hierarchy, id), "spanish"))
            .fold(0.0, f32::max)
    };
    assert!(
        spanish_in("usa_texas") > 0.35,
        "the Rio Grande valley is Spanish-speaking"
    );
    assert!(spanish_in("usa_ohio") < 0.2);
}

#[test]
fn canada_speaks_french_english_and_the_languages_of_the_north_where_it_should() {
    let hierarchy = hierarchy();
    let speaks = |name: &str, language: &str| -> f32 {
        language_share(
            &language_mix(&hierarchy, province_named(&hierarchy, name).id),
            language,
        )
    };
    let leader = |name: &str| -> String {
        language_mix(&hierarchy, province_named(&hierarchy, name).id)[0]
            .0
            .clone()
    };
    assert_eq!(leader("Québec"), "french");
    assert_eq!(leader("Montréal"), "french");
    assert!(speaks("Montréal", "english") > 0.15, "English Montréal");
    assert!(speaks("Montréal", "arabic") > 0.02);
    assert_eq!(leader("Toronto"), "english");
    assert!(speaks("Toronto", "chinese") > 0.03 && speaks("Toronto", "punjabi") > 0.02);
    assert_eq!(leader("Vancouver"), "english");
    assert!(speaks("Vancouver", "chinese") > 0.05);
    assert_eq!(leader("Hearst"), "french", "northern Ontario's French");
    assert_eq!(leader("Edmundston"), "french");
    assert_eq!(leader("Rankin Inlet"), "inuktitut");
    assert_eq!(leader("Norway House"), "cree");
    assert!(speaks("Winnipeg", "tagalog") > 0.03);
    // No written Canadian province is left unknown.
    let cultures = moc_map::CultureTable::load(&map_directory(), &hierarchy);
    let languages = moc_map::LanguageTable::load(&map_directory(), &hierarchy);
    let assets = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
    let catalogue = moc_core::Cultures::load(&assets).expect("catalogue");
    for id in canadian_provinces(&hierarchy) {
        let mix = languages.of(id, 2016, &cultures, &catalogue);
        let unknown: f32 = mix
            .iter()
            .filter(|share| share.culture == "other")
            .map(|share| share.share)
            .sum();
        assert!(unknown < 0.01, "{}", hierarchy.province(id).unwrap().name);
        let total: f32 = mix.iter().map(|share| share.share).sum();
        assert!((total - 1.0).abs() < 1e-3);
    }
}

/// Land provinces of the countries with these three-letter tags.
fn provinces_of_countries(
    hierarchy: &moc_map::Hierarchy,
    countries: &[&str],
) -> Vec<moc_map::ProvinceId> {
    hierarchy
        .provinces()
        .iter()
        .filter(|province| !province.is_water)
        .filter(|province| {
            hierarchy.state(province.state).is_some_and(|state| {
                state
                    .country
                    .as_deref()
                    .is_some_and(|tag| countries.contains(&tag))
            })
        })
        .map(|province| province.id)
        .collect()
}

const CENTRAL_AMERICA_AND_CARIBBEAN: &[&str] = &[
    "GTM", "BLZ", "HND", "SLV", "NIC", "CRI", "PAN", "CUB", "HTI", "DOM", "JAM", "BHS", "BRB",
    "TTO", "GRD", "LCA", "VCT", "ATG", "KNA", "DMA", "PRI", "VIR", "CYM", "TCA", "AIA", "MSR",
    "VGB", "ABW", "CUW", "SXM", "MAF", "BLM",
];

#[test]
fn every_central_american_and_caribbean_province_has_2016_peoples() {
    let hierarchy = hierarchy();
    let table = moc_map::CultureTable::load(&map_directory(), &hierarchy);
    let provinces = provinces_of_countries(&hierarchy, CENTRAL_AMERICA_AND_CARIBBEAN);
    assert!(provinces.len() > 400, "{} provinces", provinces.len());
    for id in provinces {
        let shares = table.of(id, 2016);
        assert!(
            shares.iter().all(|share| share.culture != "other"),
            "{} is still the placeholder in 2016",
            hierarchy.province(id).unwrap().name
        );
        let total: f32 = shares.iter().map(|share| share.share).sum();
        assert!((total - 1.0).abs() < 0.01, "shares sum to {total}");
    }
}

#[test]
fn central_america_and_the_caribbean_read_as_their_own_countries() {
    let hierarchy = hierarchy();
    let table = moc_map::CultureTable::load(&map_directory(), &hierarchy);
    // The mean share of a people across a country's provinces.
    let mean = |country: &str, culture: &str| -> f32 {
        let provinces = provinces_of_countries(&hierarchy, &[country]);
        let total: f32 = provinces
            .iter()
            .map(|&id| {
                table
                    .of(id, 2016)
                    .iter()
                    .find(|share| share.culture == culture)
                    .map_or(0.0, |share| share.share)
            })
            .sum();
        total / provinces.len() as f32
    };
    for (country, culture, at_least) in [
        ("GTM", "ladino", 0.45),
        ("GTM", "qeqchi", 0.08),
        ("GTM", "kiche", 0.06),
        ("HND", "mestizo_honduras", 0.5),
        ("SLV", "mestizo_el_salvador", 0.75),
        ("NIC", "mestizo_nicaragua", 0.65),
        ("CRI", "mestizo_costa_rica", 0.75),
        ("PAN", "mestizo_panama", 0.5),
        ("CUB", "cuban", 0.55),
        ("CUB", "afro_cuban", 0.25),
        ("HTI", "haitian", 0.95),
        ("DOM", "dominican_republic", 0.7),
        ("JAM", "jamaican", 0.9),
        ("TTO", "indo_caribbean", 0.3),
    ] {
        let found = mean(country, culture);
        assert!(found > at_least, "{culture} in {country}: {found}");
    }
    // The border between Haiti and the Dominican Republic is a border: the national peoples do not
    // blur across it, and neither do the mestizos of one isthmus country into the next.
    assert!(mean("HTI", "dominican_republic") < 0.01);
    assert!(mean("HND", "mestizo_el_salvador") < 0.01);
    assert!(mean("SLV", "mestizo_honduras") < 0.01);
    // Regional peoples do cross: the Garifuna, Miskitu and Maya live on both sides.
    assert!(mean("HND", "miskitu") > 0.005 && mean("NIC", "miskitu") > 0.02);
    assert!(mean("BLZ", "qeqchi") > 0.05);
}

#[test]
fn central_american_and_caribbean_places_hold_the_peoples_they_are_known_for() {
    let hierarchy = hierarchy();
    let table = moc_map::CultureTable::load(&map_directory(), &hierarchy);
    let share_in = |name: &str, culture: &str| {
        table
            .of(province_named(&hierarchy, name).id, 2016)
            .iter()
            .find(|share| share.culture == culture)
            .map_or(0.0, |share| share.share)
    };
    for (name, culture, at_least) in [
        ("Cobán", "qeqchi", 0.6),
        ("Guatemala City", "ladino", 0.7),
        ("Bluefields", "nicaraguan_creole", 0.05),
        ("Belize City", "belizean_kriol", 0.3),
        ("Havana", "cuban", 0.5),
        ("Port-au-Prince", "haitian", 0.99),
        ("Tegucigalpa", "mestizo_honduras", 0.8),
        ("Managua", "mestizo_nicaragua", 0.8),
        ("Kuna Yala 1", "guna", 0.8),
        ("Castries", "saint_lucian", 0.8),
        ("San Juan", "puerto_rican", 0.6),
    ] {
        let found = share_in(name, culture);
        assert!(found > at_least, "{culture} in {name}: {found}");
    }
}

#[test]
fn central_america_and_the_caribbean_speak_what_they_should() {
    let hierarchy = hierarchy();
    let speaks = |name: &str, language: &str| -> f32 {
        language_share(
            &language_mix(&hierarchy, province_named(&hierarchy, name).id),
            language,
        )
    };
    let leader = |name: &str| -> String {
        language_mix(&hierarchy, province_named(&hierarchy, name).id)[0]
            .0
            .clone()
    };
    assert_eq!(leader("Guatemala City"), "spanish");
    assert_eq!(leader("Cobán"), "qeqchi");
    assert_eq!(leader("Havana"), "spanish");
    assert_eq!(leader("Port-au-Prince"), "haitian_creole");
    assert_eq!(leader("Kuna Yala 1"), "guna");
    assert_eq!(leader("San Juan"), "spanish");
    assert!(speaks("San Juan", "english") > 0.01);
    assert_eq!(leader("Kingston (Saint Catherine)"), "jamaican_patois");
    assert!(speaks("Kingston (Saint Catherine)", "english") > 0.3);
    assert_eq!(leader("Castries"), "saint_lucian_creole");
    assert_eq!(leader("Belize City"), "belize_kriol");
    // No written province is left unknown on the language map.
    let cultures = moc_map::CultureTable::load(&map_directory(), &hierarchy);
    let languages = moc_map::LanguageTable::load(&map_directory(), &hierarchy);
    let assets = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
    let catalogue = moc_core::Cultures::load(&assets).expect("catalogue");
    for id in provinces_of_countries(&hierarchy, CENTRAL_AMERICA_AND_CARIBBEAN) {
        let mix = languages.of(id, 2016, &cultures, &catalogue);
        let unknown: f32 = mix
            .iter()
            .filter(|share| share.culture == "other")
            .map(|share| share.share)
            .sum();
        assert!(unknown < 0.01, "{}", hierarchy.province(id).unwrap().name);
    }
}

const LATIN_AMERICA: &[&str] = &[
    "MEX", "BRA", "ARG", "URY", "CHL", "BOL", "PER", "ECU", "COL", "VEN", "GUY", "SUR", "PRY",
    "FLK",
];

#[test]
fn every_latin_american_province_has_2016_peoples() {
    let hierarchy = hierarchy();
    let table = moc_map::CultureTable::load(&map_directory(), &hierarchy);
    let provinces = provinces_of_countries(&hierarchy, LATIN_AMERICA);
    assert!(provinces.len() > 2500, "{} provinces", provinces.len());
    for id in provinces {
        let province = hierarchy.province(id).unwrap();
        let shares = table.of(id, 2016);
        assert!(
            shares.iter().all(|share| share.culture != "other"),
            "{} is still the placeholder in 2016",
            province.name
        );
        let total: f32 = shares.iter().map(|share| share.share).sum();
        assert!((total - 1.0).abs() < 0.01, "shares sum to {total}");
    }
}

#[test]
fn latin_american_regions_read_as_their_own_peoples() {
    let hierarchy = hierarchy();
    let table = moc_map::CultureTable::load(&map_directory(), &hierarchy);
    let mean = |state: &str, culture: &str| mean_share(&hierarchy, &table, state, 2016, culture);
    for (state, culture, at_least) in [
        ("mex_nuevo_leon", "norteno", 0.8),
        ("mex_distrito_federal", "mestizo_mexico", 0.85),
        ("mex_yucatan", "yucatec_maya", 0.35),
        ("mex_veracruz", "jarocho", 0.35),
        ("mex_oaxaca", "zapotec", 0.1),
        ("mex_chiapas", "tzotzil", 0.05),
        ("bra_sao_paulo", "paulista", 0.5),
        ("bra_rio_grande_do_sul", "gaucho", 0.4),
        ("bra_santa_catarina", "teuto_brazilian", 0.25),
        ("bra_bahia", "baiano", 0.45),
        ("bra_ceara", "nordestino", 0.85),
        ("bra_amazonas", "caboclo", 0.5),
        ("bra_minas_gerais", "mineiro", 0.6),
        ("bra_parana", "polish_brazilian", 0.05),
        ("arg_buenos_aires", "argentine", 0.65),
        ("arg_mendoza", "cuyano", 0.5),
        ("arg_chubut", "patagonian", 0.3),
        ("arg_jujuy", "kolla", 0.15),
        ("ury_canelones", "uruguayan", 0.8),
        ("chl_region_metropolitana_de_santiago", "mestizo_chile", 0.8),
        ("chl_la_araucania", "mapuche", 0.25),
        ("chl_los_lagos", "chilote", 0.15),
        ("bol_la_paz", "aymara", 0.4),
        ("bol_cochabamba", "quechua_and_kichwa", 0.4),
        ("bol_santa_cruz", "camba", 0.35),
        ("per_puno", "aymara", 0.2),
        ("per_cusco", "quechua_and_kichwa", 0.3),
        ("per_loreto", "ribereno", 0.3),
        ("ecu_chimborazo", "quechua_and_kichwa", 0.3),
        ("ecu_esmeraldas", "afro_ecuadorian", 0.3),
        ("col_antioquia", "paisa", 0.65),
        ("col_atlantico", "costeno", 0.75),
        ("col_choco", "afro_colombian", 0.6),
        ("col_la_guajira", "wayuu", 0.3),
        ("col_casanare", "llanero", 0.4),
        ("ven_apure", "llanero", 0.4),
        ("pry_central", "mestizo_paraguay", 0.9),
        ("pry_boqueron", "mennonite", 0.1),
        ("guy_east_berbice_corentyne", "indo_caribbean", 0.5),
        ("sur_nickerie", "hindustani_surinamese", 0.45),
        ("sur_brokopondo", "maroon", 0.6),
    ] {
        let found = mean(state, culture);
        assert!(found > at_least, "{culture} in {state}: {found}");
    }
    // A national border is a border: the national peoples do not blur across it.
    assert!(mean("ury_canelones", "mestizo_argentina") < 0.01);
    assert!(mean("pry_central", "mestizo_argentina") < 0.02);
    assert!(mean("ecu_carchi", "mestizo_colombia") < 0.01);
}

#[test]
fn latin_american_cities_hold_the_peoples_they_are_known_for() {
    let hierarchy = hierarchy();
    let table = moc_map::CultureTable::load(&map_directory(), &hierarchy);
    let share_in = |name: &str, culture: &str| {
        table
            .of(province_named(&hierarchy, name).id, 2016)
            .iter()
            .find(|share| share.culture == culture)
            .map_or(0.0, |share| share.share)
    };
    for (name, culture, at_least) in [
        ("Mexico City", "mestizo_mexico", 0.85),
        ("Monterrey", "norteno", 0.85),
        ("São Paulo", "paulista", 0.45),
        ("São Paulo", "nordestino", 0.15),
        ("São Paulo", "japanese_brazilian", 0.03),
        ("Salvador", "baiano", 0.4),
        ("Salvador", "afro_brazilian", 0.25),
        ("Caxias do Sul", "italo_brazilian", 0.55),
        ("Porto Alegre", "gaucho", 0.35),
        ("Manaus", "caboclo", 0.5),
        ("Buenos Aires", "argentine", 0.65),
        ("Bogota", "mestizo_colombia", 0.85),
        ("Medellín", "paisa", 0.8),
        ("Cali", "afro_colombian", 0.25),
        ("Cochabamba", "quechua_and_kichwa", 0.4),
        ("Quito", "mestizo_ecuador", 0.8),
        ("Guayaquil", "montubio", 0.1),
        ("Caracas", "mestizo_venezuela", 0.75),
        ("Maracaibo", "wayuu", 0.1),
        ("Asunción", "mestizo_paraguay", 0.9),
        ("Montevideo", "uruguayan", 0.8),
        ("Temuco", "mapuche", 0.25),
    ] {
        let found = share_in(name, culture);
        assert!(found > at_least, "{culture} in {name}: {found}");
    }
}

#[test]
fn latin_america_speaks_what_it_should() {
    let hierarchy = hierarchy();
    let speaks = |name: &str, language: &str| -> f32 {
        language_share(
            &language_mix(&hierarchy, province_named(&hierarchy, name).id),
            language,
        )
    };
    let leader = |name: &str| -> String {
        language_mix(&hierarchy, province_named(&hierarchy, name).id)[0]
            .0
            .clone()
    };
    assert_eq!(leader("São Paulo"), "portuguese");
    assert_eq!(leader("Buenos Aires"), "spanish");
    assert_eq!(leader("Mexico City"), "spanish");
    // The whole of Paraguay speaks Guaraní, and about half speak it at home.
    assert!(speaks("Asunción", "guarani") > 0.4);
    assert!(speaks("Asunción", "spanish") > 0.4);
    assert!(speaks("Cusco", "quechua") > 0.25);
    assert!(speaks("Cochabamba", "quechua") > 0.25);
    assert!(speaks("Caxias do Sul", "talian") > 0.1);
    assert!(speaks("Joinville", "hunsrik") > 0.1);
    assert!(speaks("Maracaibo", "wayuu") > 0.05);
    assert!(speaks("Mérida (Yucatán)", "yucatec") > 0.1);
    assert_eq!(leader("Paramaribo"), "sranan_tongo");
    // No written province is left unknown on the language map.
    let cultures = moc_map::CultureTable::load(&map_directory(), &hierarchy);
    let languages = moc_map::LanguageTable::load(&map_directory(), &hierarchy);
    let assets = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
    let catalogue = moc_core::Cultures::load(&assets).expect("catalogue");
    for id in provinces_of_countries(&hierarchy, LATIN_AMERICA) {
        let mix = languages.of(id, 2016, &cultures, &catalogue);
        let unknown: f32 = mix
            .iter()
            .filter(|share| share.culture == "other")
            .map(|share| share.share)
            .sum();
        assert!(unknown < 0.01, "{}", hierarchy.province(id).unwrap().name);
    }
}

/// The indigenous peoples of the Amazon basin and its edges, each written as a people of its own.
const AMAZONIAN_PEOPLES: &[&str] = &[
    "waimiri_atroari",
    "palikur",
    "wayana",
    "aparai",
    "akuriyo",
    "zoe",
    "hixkaryana",
    "kaxuyana",
    "juruna",
    "arara_para",
    "asurini_xingu",
    "asurini_tocantins",
    "parakana",
    "tembe",
    "kaapor",
    "guaja",
    "xikrin",
    "apinaje",
    "canela",
    "krikati",
    "gaviao_parkateje",
    "tapirape",
    "kuikuro",
    "kalapalo",
    "kamayura",
    "waura",
    "yawalapiti",
    "mehinako",
    "ikpeng",
    "kisedje",
    "trumai",
    "kayabi",
    "bakairi",
    "rikbaktsa",
    "enawene_nawe",
    "surui_paiter",
    "cinta_larga",
    "zoro",
    "wari",
    "karipuna_rondonia",
    "uru_eu_wau_wau",
    "tenharim",
    "piraha",
    "jarawara",
    "paumari",
    "deni",
    "katukina",
    "yawanawa",
    "shanenawa",
    "nukini",
    "marubo",
    "korubo",
    "manchineri",
    "zuruaha",
    "tariana",
    "tuyuca",
    "desana",
    "wanano",
    "barasana",
    "makuna",
    "nukak",
    "guayabero",
    "andoke",
    "mirana",
    "carijona",
    "tanimuka",
    "urarina",
    "arabela",
    "lamista",
    "napo_runa",
    "harakbut",
    "nanti",
    "amahuaca",
    "sharanahua",
    "yaminawa",
    "yora",
    "mashco_piro",
    "iquito",
    "maijuna",
    "ocaina",
    "shiwilu",
    "zapara",
    "tsimane",
    "araona",
    "cavinena",
    "ese_ejja",
    "chacobo",
    "siriono",
    "more_itene",
    "canichana",
    "hoti",
    "karina",
    "a_uwe",
    "akwe",
    "wayampi",
    "apurina",
    "bare",
    "baure",
    "boe",
    "e_nepa",
    "guarayo",
    "haliti",
    "iny",
    "itonama",
    "kambeba",
    "kanamari",
    "kapon",
    "kukama",
    "leco",
    "madija",
    "mura",
    "nambikwara",
    "yuracare",
    "nomatsigenga",
    "yanomami",
    "makushi",
    "wapishana",
    "tikuna",
    "munduruku",
    "mebengokre",
    "tenetehara",
    "kraho",
    "huni_kuin",
    "baniwa_curripaco",
    "tukano",
    "satere_mawe",
    "matses",
    "cubeo",
    "yukuna",
    "murui_muinane",
    "puinave",
    "sikuani",
    "piapoco",
    "bora",
    "yagua",
    "achuar",
    "shuar",
    "awajun",
    "wampis",
    "shawi",
    "kandozi",
    "shipibo_konibo",
    "ashaninka",
    "matsigenka",
    "yine",
    "yanesha",
    "kakataibo",
    "a_i_cofan",
    "siona_and_secoya",
    "waorani",
    "kali_na",
    "lokono",
    "tiriyo",
    "wai_wai",
    "pemon",
    "warao",
    "ye_kwana",
    "uwottuja",
    "mojeno",
    "movima",
    "moseten",
    "tacana",
    "korebaju",
    "kamentsa",
    "pume",
];

#[test]
fn every_amazonian_people_is_on_the_map_and_the_big_territories_lead() {
    let hierarchy = hierarchy();
    let table = moc_map::CultureTable::load(&map_directory(), &hierarchy);
    let provinces = provinces_of_countries(&hierarchy, LATIN_AMERICA);
    let mut best = std::collections::HashMap::<&str, f32>::new();
    let mut led = std::collections::HashMap::<String, usize>::new();
    for &id in &provinces {
        let shares = table.of(id, 2016);
        for people in AMAZONIAN_PEOPLES {
            let share = shares
                .iter()
                .find(|share| share.culture == *people)
                .map_or(0.0, |share| share.share);
            let slot = best.entry(*people).or_insert(0.0);
            *slot = slot.max(share);
        }
        if let Some(leader) = shares
            .iter()
            .max_by(|a, b| a.share.partial_cmp(&b.share).unwrap())
        {
            if AMAZONIAN_PEOPLES.contains(&leader.culture.as_str()) {
                *led.entry(leader.culture.clone()).or_default() += 1;
            }
        }
    }
    for people in AMAZONIAN_PEOPLES {
        assert!(
            best[people] > 0.01,
            "{people} is nowhere on the map: {}",
            best[people]
        );
    }
    // Their homelands are not just stripes: dozens of provinces are led by an Amazonian people,
    // and the great territories of the Yanomami, Tikuna, Tukano, Sikuani and Makushi are theirs.
    let provinces_led: usize = led.values().sum();
    assert!(provinces_led > 150, "{provinces_led} provinces led");
    for people in [
        "yanomami",
        "tikuna",
        "tukano",
        "sikuani",
        "makushi",
        "munduruku",
        "pemon",
    ] {
        assert!(
            led.get(people).copied().unwrap_or(0) >= 3,
            "{people} leads too few provinces"
        );
    }
    // Every one has a language of its own, spoken somewhere.
    let cultures = moc_map::CultureTable::load(&map_directory(), &hierarchy);
    let languages = moc_map::LanguageTable::load(&map_directory(), &hierarchy);
    let assets = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
    let catalogue = moc_core::Cultures::load(&assets).expect("catalogue");
    for people in [
        "waimiri_atroari",
        "kuikuro",
        "piraha",
        "urarina",
        "tsimane",
        "nukak",
        "wari",
    ] {
        assert!(catalogue.culture_by_key(people).is_some(), "{people}");
        assert!(catalogue.language_by_key(people).is_some(), "{people}");
        let spoken = provinces.iter().any(|&id| {
            languages
                .of(id, 2016, &cultures, &catalogue)
                .iter()
                .any(|share| share.culture == people && share.share > 0.005)
        });
        assert!(spoken, "{people}'s language is not spoken anywhere");
    }
}

#[test]
fn every_atlantic_island_and_french_guiana_has_2016_peoples() {
    let hierarchy = hierarchy();
    let table = moc_map::CultureTable::load(&map_directory(), &hierarchy);
    let mut provinces = provinces_of_countries(
        &hierarchy,
        &["ISL", "FRO", "GRL", "CPV", "STP", "BMU", "SHN"],
    );
    provinces.extend(provinces_of_countries(&hierarchy, &["SGS", "SPM"]));
    for state in [
        "prt_azores",
        "prt_madeira",
        "esp_las_palmas",
        "esp_santa_cruz_de_tenerife",
        "fra_guadeloupe",
        "fra_martinique",
        "fra_guyane_francaise",
    ] {
        provinces.extend(provinces_of(&hierarchy, state));
    }
    assert!(provinces.len() > 900, "{} provinces", provinces.len());
    for id in provinces {
        let shares = table.of(id, 2016);
        assert!(
            shares.iter().all(|share| share.culture != "other"),
            "{} is still the placeholder in 2016",
            hierarchy.province(id).unwrap().name
        );
        let total: f32 = shares.iter().map(|share| share.share).sum();
        assert!((total - 1.0).abs() < 0.01, "shares sum to {total}");
    }
}

#[test]
fn the_atlantic_islands_hold_the_peoples_they_are_known_for() {
    let hierarchy = hierarchy();
    let table = moc_map::CultureTable::load(&map_directory(), &hierarchy);
    let share_in = |name: &str, culture: &str| {
        table
            .of(province_named(&hierarchy, name).id, 2016)
            .iter()
            .find(|share| share.culture == culture)
            .map_or(0.0, |share| share.share)
    };
    for (name, culture, at_least) in [
        ("Reykjavík", "icelandic", 0.8),
        ("Reykjavík", "polish", 0.05),
        ("Tórshavn", "faroese", 0.8),
        ("Nuuk", "kalaallit", 0.7),
        ("Nuuk", "danish", 0.15),
        ("Tasiilaq", "tunumiit", 0.8),
        ("Qaanaaq", "inughuit", 0.7),
        ("Funchal", "madeiran", 0.8),
        ("Ponta Delgada", "azorean", 0.8),
        ("Praia", "badiu", 0.8),
        ("Mindelo", "sampadjudu", 0.8),
        ("São Tomé", "forro", 0.4),
        ("Bermuda", "black_bermudian", 0.45),
        ("Bermuda", "white_bermudian", 0.25),
        ("Fort-de-France", "martinican", 0.75),
        ("Pointe-à-Pitre", "guadeloupean", 0.7),
        ("Cayenne", "french_guianese_creole", 0.25),
        ("Saint-Laurent-du-Maroni", "maroon", 0.4),
        ("Kourou", "french", 0.25),
        ("Saint-Pierre 1", "saint_pierrais", 0.8),
    ] {
        let found = share_in(name, culture);
        assert!(found > at_least, "{culture} in {name}: {found}");
    }
    // Every island group is its own people: the Canaries are Canarian, the Azores Azorean.
    let mean = |state: &str, culture: &str| mean_share(&hierarchy, &table, state, 2016, culture);
    assert!(mean("esp_las_palmas", "canarian") > 0.6);
    assert!(mean("prt_azores", "azorean") > 0.85);
    assert!(mean("prt_madeira", "madeiran") > 0.8);
    assert!(mean("prt_azores", "madeiran") < 0.01);
    assert!(mean("fra_guyane_francaise", "wayampi") > 0.01);
}

#[test]
fn the_atlantic_islands_speak_what_they_should() {
    let hierarchy = hierarchy();
    let speaks = |name: &str, language: &str| -> f32 {
        language_share(
            &language_mix(&hierarchy, province_named(&hierarchy, name).id),
            language,
        )
    };
    let leader = |name: &str| -> String {
        language_mix(&hierarchy, province_named(&hierarchy, name).id)[0]
            .0
            .clone()
    };
    assert_eq!(leader("Reykjavík"), "icelandic");
    assert_eq!(leader("Tórshavn"), "faroese");
    assert_eq!(leader("Nuuk"), "kalaallisut");
    assert!(speaks("Nuuk", "danish") > 0.15);
    assert_eq!(leader("Tasiilaq"), "tunumiisut");
    assert_eq!(leader("Qaanaaq"), "inuktun");
    assert_eq!(leader("Praia"), "kabuverdianu");
    assert_eq!(leader("São Tomé"), "portuguese");
    assert!(speaks("São Tomé", "forro") > 0.1);
    assert_eq!(leader("Funchal"), "portuguese");
    assert!(speaks("Fort-de-France", "martinican_creole") > 0.35);
    assert!(speaks("Fort-de-France", "french") > 0.4);
    assert_eq!(leader("Cayenne"), "french");
    assert!(speaks("Cayenne", "guianese_creole") > 0.1);
    assert!(speaks("Saint-Laurent-du-Maroni", "maroon_creole_languages") > 0.2);
    // No written province is left unknown on the language map.
    let cultures = moc_map::CultureTable::load(&map_directory(), &hierarchy);
    let languages = moc_map::LanguageTable::load(&map_directory(), &hierarchy);
    let assets = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
    let catalogue = moc_core::Cultures::load(&assets).expect("catalogue");
    for id in provinces_of_countries(&hierarchy, &["ISL", "FRO", "GRL", "CPV", "STP", "BMU"]) {
        let mix = languages.of(id, 2016, &cultures, &catalogue);
        let unknown: f32 = mix
            .iter()
            .filter(|share| share.culture == "other")
            .map(|share| share.share)
            .sum();
        assert!(unknown < 0.01, "{}", hierarchy.province(id).unwrap().name);
    }
}

const NORTH_AFRICA: &[&str] = &["MAR", "DZA", "TUN", "LBY", "EGY", "SAH", "MRT", "SDN"];

#[test]
fn every_north_african_province_has_2016_peoples() {
    let hierarchy = hierarchy();
    let table = moc_map::CultureTable::load(&map_directory(), &hierarchy);
    let provinces = provinces_of_countries(&hierarchy, NORTH_AFRICA);
    assert!(provinces.len() > 1000, "{} provinces", provinces.len());
    for id in provinces {
        let shares = table.of(id, 2016);
        assert!(
            shares.iter().all(|share| share.culture != "other"),
            "{} is still the placeholder in 2016",
            hierarchy.province(id).unwrap().name
        );
        let total: f32 = shares.iter().map(|share| share.share).sum();
        assert!((total - 1.0).abs() < 0.01, "shares sum to {total}");
    }
}

#[test]
fn north_africa_reads_as_its_own_peoples() {
    let hierarchy = hierarchy();
    let table = moc_map::CultureTable::load(&map_directory(), &hierarchy);
    let mean = |state: &str, culture: &str| mean_share(&hierarchy, &table, state, 2016, culture);
    for (state, culture, at_least) in [
        ("mar_souss_massa_draa", "shilha", 0.55),
        ("mar_taza_al_hoceima_taounate", "riffian", 0.35),
        ("mar_tadla_azilal", "central_atlas_amazigh", 0.4),
        ("mar_grand_casablanca", "moroccan_arab", 0.75),
        ("mar_laayoune_boujdour_sakia_el_hamra", "sahrawi", 0.4),
        ("dza_tizi_ouzou", "kabyle", 0.7),
        ("dza_batna", "chaoui", 0.4),
        ("dza_ghardaia", "mozabite", 0.35),
        ("dza_tamanghasset", "tuareg", 0.45),
        ("dza_oran", "algerian_arab", 0.8),
        ("tun_tataouine", "nafusi", 0.08),
        ("lby_ghat", "tuareg", 0.4),
        ("lby_al_kufrah", "toubou", 0.35),
        ("lby_benghazi", "libyan_arab", 0.6),
        ("lby_mizdah", "nafusi", 0.15),
        ("egy_al_minya", "copt", 0.25),
        ("egy_al_qahirah", "egyptian", 0.6),
        ("egy_qina", "saidi", 0.6),
        ("egy_aswan", "nubian", 0.15),
        ("egy_matruh", "siwi", 0.01),
        ("mrt_brakna", "fula_and_toucouleur", 0.12),
        ("mrt_guidimaka", "soninke", 0.4),
        ("mrt_adrar", "moor", 0.4),
        ("sdn_central_darfur", "fur", 0.4),
        ("sdn_western_darfur", "masalit", 0.25),
        ("sdn_north_darfur", "zaghawa", 0.3),
        ("sdn_south_kordufan", "nuba", 0.25),
        ("sdn_red_sea", "beja", 0.4),
        ("sdn_northern", "nubian", 0.35),
        ("sdn_eastern_darfur", "baggara", 0.3),
        ("sdn_river_nile", "jaaliyin", 0.35),
    ] {
        let found = mean(state, culture);
        assert!(found > at_least, "{culture} in {state}: {found}");
    }
    // Peoples are not walled in by borders: the Tuareg are Algerian, Libyan, Malian and Nigerien
    // at once, and the Toubou Libyan and Chadian.
    assert!(mean("dza_tamanghasset", "tuareg") > 0.4 && mean("lby_ghat", "tuareg") > 0.4);
    assert!(mean("mli_kidal", "tuareg") > 0.2 && mean("ner_agadez", "tuareg") > 0.15);
    assert!(mean("lby_al_kufrah", "toubou") > 0.3 && mean("tcd_tibesti", "toubou") > 0.6);
}

#[test]
fn north_african_cities_hold_the_peoples_they_are_known_for() {
    let hierarchy = hierarchy();
    let table = moc_map::CultureTable::load(&map_directory(), &hierarchy);
    let share_in = |name: &str, culture: &str| {
        table
            .of(province_named(&hierarchy, name).id, 2016)
            .iter()
            .find(|share| share.culture == culture)
            .map_or(0.0, |share| share.share)
    };
    for (name, culture, at_least) in [
        ("Algiers", "algerian_arab", 0.65),
        ("Algiers", "kabyle", 0.12),
        ("Cairo", "egyptian", 0.65),
        ("Cairo", "copt", 0.07),
        ("Khartoum", "sudanese_arab", 0.3),
        ("Khartoum", "jaaliyin", 0.15),
        ("Tripoli", "libyan_arab", 0.65),
        ("Marrakesh", "shilha", 0.2),
        ("Nouakchott", "haratin", 0.3),
        ("Casablanca", "moroccan_arab", 0.75),
    ] {
        let found = share_in(name, culture);
        assert!(found > at_least, "{culture} in {name}: {found}");
    }
}

#[test]
fn north_africa_speaks_what_it_should() {
    let hierarchy = hierarchy();
    let speaks = |name: &str, language: &str| -> f32 {
        language_share(
            &language_mix(&hierarchy, province_named(&hierarchy, name).id),
            language,
        )
    };
    let leader = |name: &str| -> String {
        language_mix(&hierarchy, province_named(&hierarchy, name).id)[0]
            .0
            .clone()
    };
    assert_eq!(leader("Cairo"), "arabic");
    assert_eq!(leader("Algiers"), "arabic");
    assert!(speaks("Algiers", "french") > 0.1);
    assert!(speaks("Algiers", "kabyle") > 0.1);
    assert!(speaks("Marrakesh", "tashelhit") > 0.15);
    assert_eq!(leader("Nouakchott"), "hassaniya");
    // No written province is left unknown on the language map.
    let cultures = moc_map::CultureTable::load(&map_directory(), &hierarchy);
    let languages = moc_map::LanguageTable::load(&map_directory(), &hierarchy);
    let assets = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
    let catalogue = moc_core::Cultures::load(&assets).expect("catalogue");
    for id in provinces_of_countries(&hierarchy, NORTH_AFRICA) {
        let mix = languages.of(id, 2016, &cultures, &catalogue);
        let unknown: f32 = mix
            .iter()
            .filter(|share| share.culture == "other")
            .map(|share| share.share)
            .sum();
        assert!(unknown < 0.01, "{}", hierarchy.province(id).unwrap().name);
    }
}

const CENTRAL_AFRICA: &[&str] = &[
    "CMR", "CAF", "TCD", "COG", "COD", "GAB", "GNQ", "AGO", "BDI", "RWA",
];

#[test]
fn every_central_african_province_has_2016_peoples() {
    let hierarchy = hierarchy();
    let table = moc_map::CultureTable::load(&map_directory(), &hierarchy);
    let provinces = provinces_of_countries(&hierarchy, CENTRAL_AFRICA);
    assert!(provinces.len() > 800, "{} provinces", provinces.len());
    for id in provinces {
        let shares = table.of(id, 2016);
        assert!(
            shares.iter().all(|share| share.culture != "other"),
            "{} is still the placeholder in 2016",
            hierarchy.province(id).unwrap().name
        );
        let total: f32 = shares.iter().map(|share| share.share).sum();
        assert!((total - 1.0).abs() < 0.01, "shares sum to {total}");
    }
}

#[test]
fn central_africa_reads_as_its_own_peoples() {
    let hierarchy = hierarchy();
    let table = moc_map::CultureTable::load(&map_directory(), &hierarchy);
    let mean = |state: &str, culture: &str| mean_share(&hierarchy, &table, state, 2016, culture);
    for (state, culture, at_least) in [
        ("cmr_ouest", "bamileke", 0.6),
        ("cmr_sud", "beti_pahuin", 0.6),
        ("cmr_littoral", "duala", 0.07),
        ("cmr_adamaoua", "fula_and_toucouleur", 0.25),
        ("cmr_extreme_nord", "mafa", 0.08),
        ("caf_nana_mambere", "gbaya", 0.5),
        ("caf_ouaka", "banda", 0.35),
        ("caf_mbomou", "zande", 0.25),
        ("tcd_logone_oriental", "sara", 0.5),
        ("tcd_tibesti", "toubou", 0.6),
        ("tcd_kanem", "kanembu", 0.3),
        ("tcd_ouaddai", "maba", 0.25),
        ("cog_pool", "kongo", 0.75),
        ("cog_plateaux", "teke", 0.5),
        ("cog_cuvette", "mbochi", 0.45),
        ("cod_bas_congo", "kongo", 0.65),
        ("cod_kasai_oriental", "luba", 0.35),
        ("cod_quateur", "mongo", 0.3),
        ("cod_nord_kivu", "nande_and_konzo", 0.2),
        ("cod_sud_kivu", "shi", 0.2),
        ("cod_katanga", "luba", 0.18),
        ("gab_wouleu_ntem", "beti_pahuin", 0.6),
        ("gab_nyanga", "punu", 0.4),
        ("gnq_centro_sur", "beti_pahuin", 0.8),
        ("ago_huambo", "ovimbundu", 0.75),
        ("ago_zaire", "kongo", 0.6),
        ("ago_lunda_norte", "chokwe", 0.4),
        ("ago_cunene", "ovambo", 0.25),
        ("bdi_gitega", "barundi", 0.75),
        ("rwa_northern", "banyarwanda", 0.65),
    ] {
        let found = mean(state, culture);
        assert!(found > at_least, "{culture} in {state}: {found}");
    }
    // The Kongo of Angola, the Congo and the Republic are one people on three sides of the border,
    // and the Fang live in Cameroon, Gabon and Equatorial Guinea.
    assert!(mean("ago_zaire", "kongo") > 0.5 && mean("cog_pool", "kongo") > 0.7);
    assert!(
        mean("gab_wouleu_ntem", "beti_pahuin") > 0.6 && mean("gnq_centro_sur", "beti_pahuin") > 0.8
    );
}

#[test]
fn central_african_cities_hold_the_peoples_they_are_known_for() {
    let hierarchy = hierarchy();
    let table = moc_map::CultureTable::load(&map_directory(), &hierarchy);
    let share_in = |name: &str, culture: &str| {
        table
            .of(province_named(&hierarchy, name).id, 2016)
            .iter()
            .find(|share| share.culture == culture)
            .map_or(0.0, |share| share.share)
    };
    for (name, culture, at_least) in [
        ("Yaoundé", "beti_pahuin", 0.45),
        ("Douala", "bamileke", 0.25),
        ("Bangui", "banda", 0.2),
        ("N'Djamena", "sara", 0.15),
        ("N'Djamena", "shuwa_arab", 0.15),
        ("Brazzaville", "kongo", 0.45),
        ("Kinshasa", "kongo", 0.3),
        ("Kinshasa", "luba", 0.12),
        ("Lubumbashi", "swahili", 0.08),
        ("Luanda", "mbundu", 0.35),
        ("Libreville", "beti_pahuin", 0.35),
        ("Kigali", "banyarwanda", 0.9),
    ] {
        let found = share_in(name, culture);
        assert!(found > at_least, "{culture} in {name}: {found}");
    }
}

#[test]
fn central_africa_speaks_what_it_should() {
    let hierarchy = hierarchy();
    let speaks = |name: &str, language: &str| -> f32 {
        language_share(
            &language_mix(&hierarchy, province_named(&hierarchy, name).id),
            language,
        )
    };
    let leader = |name: &str| -> String {
        language_mix(&hierarchy, province_named(&hierarchy, name).id)[0]
            .0
            .clone()
    };
    assert_eq!(leader("Luanda"), "portuguese");
    assert!(speaks("Luanda", "mbundu") > 0.1);
    assert_eq!(leader("Kigali"), "kinyarwanda");
    assert_eq!(leader("Bujumbura"), "kirundi");
    assert!(speaks("Douala", "french") > 0.05);
    assert!(speaks("Kinshasa", "french") > 0.05);
    assert!(speaks("N'Djamena", "arabic") > 0.1);
    // No written province is left unknown on the language map.
    let cultures = moc_map::CultureTable::load(&map_directory(), &hierarchy);
    let languages = moc_map::LanguageTable::load(&map_directory(), &hierarchy);
    let assets = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
    let catalogue = moc_core::Cultures::load(&assets).expect("catalogue");
    for id in provinces_of_countries(&hierarchy, CENTRAL_AFRICA) {
        let mix = languages.of(id, 2016, &cultures, &catalogue);
        let unknown: f32 = mix
            .iter()
            .filter(|share| share.culture == "other")
            .map(|share| share.share)
            .sum();
        assert!(unknown < 0.01, "{}", hierarchy.province(id).unwrap().name);
    }
}

const SOUTHERN_AFRICA: &[&str] = &[
    "ZAF", "NAM", "BWA", "LSO", "SWZ", "ZWE", "ZMB", "MWI", "MOZ", "MDG", "COM",
];

#[test]
fn every_southern_african_province_has_2016_peoples() {
    let hierarchy = hierarchy();
    let table = moc_map::CultureTable::load(&map_directory(), &hierarchy);
    let provinces = provinces_of_countries(&hierarchy, SOUTHERN_AFRICA);
    assert!(provinces.len() > 750, "{} provinces", provinces.len());
    for id in provinces {
        let shares = table.of(id, 2016);
        assert!(
            shares.iter().all(|share| share.culture != "other"),
            "{} is still the placeholder in 2016",
            hierarchy.province(id).unwrap().name
        );
        let total: f32 = shares.iter().map(|share| share.share).sum();
        assert!((total - 1.0).abs() < 0.01, "shares sum to {total}");
    }
}

#[test]
fn southern_africa_reads_as_its_own_peoples() {
    let hierarchy = hierarchy();
    let table = moc_map::CultureTable::load(&map_directory(), &hierarchy);
    let mean = |state: &str, culture: &str| mean_share(&hierarchy, &table, state, 2016, culture);
    for (state, culture, at_least) in [
        ("zaf_kwazulu_natal", "zulu", 0.6),
        ("zaf_eastern_cape", "xhosa", 0.55),
        ("zaf_western_cape", "coloured", 0.35),
        ("zaf_free_state", "sotho", 0.5),
        ("zaf_limpopo", "pedi", 0.4),
        ("zaf_north_west", "tswana", 0.5),
        ("nam_oshana", "ovambo", 0.65),
        ("nam_omaheke", "herero", 0.25),
        ("nam_karas", "nama", 0.25),
        ("bwa_central", "tswana", 0.5),
        ("bwa_north_east", "kalanga", 0.4),
        ("lso_maseru", "sotho", 0.8),
        ("swz_manzini", "swazi", 0.7),
        ("zwe_matabeleland_north", "ndebele_zimbabwe", 0.4),
        ("zwe_manicaland", "shona", 0.7),
        ("zmb_western", "lozi", 0.4),
        ("zmb_southern", "tonga_zambia_and_zimbabwe", 0.5),
        ("zmb_northern", "bemba", 0.4),
        ("mwi_blantyre", "lomwe", 0.3),
        ("mwi_lilongwe", "chewa_and_nyanja", 0.65),
        ("moz_nampula", "makhuwa", 0.5),
        ("moz_gaza", "tsonga", 0.6),
        ("moz_cabo_delgado", "makonde", 0.3),
        ("mdg_analamanga", "merina", 0.68),
        ("mdg_androy", "antandroy", 0.65),
        ("mdg_sofia", "tsimihety", 0.4),
        ("mdg_atsinanana", "betsimisaraka", 0.55),
        ("com_andjazidja", "comorian", 0.9),
    ] {
        let found = mean(state, culture);
        assert!(found > at_least, "{culture} in {state}: {found}");
    }
    // The Tswana, Sotho and Tonga are one people on both sides of a border.
    assert!(mean("zaf_north_west", "tswana") > 0.5 && mean("bwa_central", "tswana") > 0.5);
    assert!(mean("lso_maseru", "sotho") > 0.8 && mean("zaf_free_state", "sotho") > 0.5);
}

#[test]
fn southern_african_cities_hold_the_peoples_they_are_known_for() {
    let hierarchy = hierarchy();
    let table = moc_map::CultureTable::load(&map_directory(), &hierarchy);
    let share_in = |name: &str, culture: &str| {
        table
            .of(province_named(&hierarchy, name).id, 2016)
            .iter()
            .find(|share| share.culture == culture)
            .map_or(0.0, |share| share.share)
    };
    for (name, culture, at_least) in [
        ("Johannesburg", "zulu", 0.12),
        ("Johannesburg", "afrikaner", 0.05),
        ("Durban", "south_african_indian", 0.15),
        ("Cape Town", "coloured", 0.35),
        ("Cape Town", "cape_malay", 0.05),
        ("Port Elizabeth", "xhosa", 0.4),
        ("Harare", "shona", 0.7),
        ("Lusaka", "chewa_and_nyanja", 0.3),
        ("Lilongwe", "chewa_and_nyanja", 0.6),
        ("Blantyre", "lomwe", 0.3),
        ("Maputo", "ronga", 0.4),
        ("Antananarivo", "merina", 0.68),
    ] {
        let found = share_in(name, culture);
        assert!(found > at_least, "{culture} in {name}: {found}");
    }
}

#[test]
fn southern_africa_speaks_what_it_should() {
    let hierarchy = hierarchy();
    let speaks = |name: &str, language: &str| -> f32 {
        language_share(
            &language_mix(&hierarchy, province_named(&hierarchy, name).id),
            language,
        )
    };
    let leader = |name: &str| -> String {
        language_mix(&hierarchy, province_named(&hierarchy, name).id)[0]
            .0
            .clone()
    };
    assert_eq!(leader("Cape Town"), "afrikaans");
    assert!(speaks("Cape Town", "english") > 0.1);
    assert!(speaks("Cape Town", "xhosa") > 0.2);
    assert_eq!(leader("Antananarivo"), "malagasy");
    assert!(speaks("Durban", "english") > 0.2);
    assert!(speaks("Maputo", "portuguese") > 0.1);
    assert_eq!(leader("Harare"), "shona");
    // No written province is left unknown on the language map.
    let cultures = moc_map::CultureTable::load(&map_directory(), &hierarchy);
    let languages = moc_map::LanguageTable::load(&map_directory(), &hierarchy);
    let assets = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
    let catalogue = moc_core::Cultures::load(&assets).expect("catalogue");
    for id in provinces_of_countries(&hierarchy, SOUTHERN_AFRICA) {
        let mix = languages.of(id, 2016, &cultures, &catalogue);
        let unknown: f32 = mix
            .iter()
            .filter(|share| share.culture == "other")
            .map(|share| share.share)
            .sum();
        assert!(unknown < 0.01, "{}", hierarchy.province(id).unwrap().name);
    }
}

#[test]
fn african_peoples_are_not_determined_by_borders() {
    // Africa's borders were drawn by Europeans and cut across its peoples, so a people is a
    // homeland and not a country: each of these lives on both sides of a frontier or more.
    let hierarchy = hierarchy();
    let table = moc_map::CultureTable::load(&map_directory(), &hierarchy);
    let mean = |state: &str, culture: &str| mean_share(&hierarchy, &table, state, 2016, culture);
    for (culture, states, at_least) in [
        (
            "hausa",
            &["ner_maradi", "ner_zinder", "nga_kano", "nga_sokoto"][..],
            0.4,
        ),
        ("yoruba", &["nga_oyo", "ben_plateau"][..], 0.4),
        (
            "gbe",
            &["gha_volta", "tgo_maritime", "ben_atlantique"][..],
            0.2,
        ),
        ("akan", &["gha_ashanti", "civ_n_zi_comoe"][..], 0.5),
        (
            "malinke",
            &["gin_kankan", "civ_denguele", "gmb_upper_river"][..],
            0.2,
        ),
        ("senufo", &["civ_savanes", "bfa_kenedougou"][..], 0.3),
        (
            "fula_and_toucouleur",
            &["gin_labe", "sen_matam", "mli_mopti"][..],
            0.2,
        ),
        ("kanuri", &["nga_borno", "ner_diffa", "tcd_lac"][..], 0.1),
        (
            "somali",
            &[
                "som_bay",
                "eth_somali",
                "ken_north_eastern",
                "dji_arta",
                "sol_somaliland",
            ][..],
            0.3,
        ),
        ("afar", &["eth_afar", "eri_debubawi_keyih_bahri"][..], 0.15),
        (
            "kongo",
            &["cod_bas_congo", "cog_pool", "ago_zaire"][..],
            0.7,
        ),
        (
            "beti_pahuin",
            &["cmr_sud", "gab_wouleu_ntem", "gnq_centro_sur"][..],
            0.7,
        ),
        ("tswana", &["zaf_north_west", "bwa_central"][..], 0.5),
        ("sotho", &["lso_maseru", "zaf_free_state"][..], 0.5),
        ("ovambo", &["nam_oshana", "ago_cunene"][..], 0.3),
        ("zaghawa", &["tcd_ennedi", "sdn_north_darfur"][..], 0.3),
        ("masalit", &["sdn_western_darfur", "tcd_ouaddai"][..], 0.1),
        ("tsonga", &["zaf_limpopo", "moz_gaza"][..], 0.2),
        ("lozi", &["zmb_western", "nam_caprivi"][..], 0.2),
        ("nuer", &["sds_upper_nile", "eth_gambela_peoples"][..], 0.15),
    ] {
        for state in states {
            let found = mean(state, culture);
            assert!(found > at_least, "{culture} in {state}: {found}");
        }
    }
}

const WEST_AFRICA: &[&str] = &[
    "SEN", "GMB", "GNB", "GIN", "SLE", "LBR", "CIV", "GHA", "TGO", "BEN", "BFA", "MLI", "NER",
    "NGA",
];
const EAST_AFRICA: &[&str] = &[
    "ETH", "ERI", "DJI", "SOM", "SOL", "SDS", "KEN", "UGA", "TZA",
];

#[test]
fn every_west_and_east_african_province_has_2016_peoples() {
    let hierarchy = hierarchy();
    let table = moc_map::CultureTable::load(&map_directory(), &hierarchy);
    for (countries, at_least) in [(WEST_AFRICA, 600), (EAST_AFRICA, 600)] {
        let provinces = provinces_of_countries(&hierarchy, countries);
        assert!(provinces.len() > at_least, "{} provinces", provinces.len());
        for id in provinces {
            let shares = table.of(id, 2016);
            assert!(
                shares.iter().all(|share| share.culture != "other"),
                "{} is still the placeholder in 2016",
                hierarchy.province(id).unwrap().name
            );
            let total: f32 = shares.iter().map(|share| share.share).sum();
            assert!((total - 1.0).abs() < 0.01, "shares sum to {total}");
        }
    }
}

#[test]
fn west_and_east_africa_read_as_their_own_peoples() {
    let hierarchy = hierarchy();
    let table = moc_map::CultureTable::load(&map_directory(), &hierarchy);
    let mean = |state: &str, culture: &str| mean_share(&hierarchy, &table, state, 2016, culture);
    for (state, culture, at_least) in [
        ("sen_louga", "wolof", 0.5),
        ("sen_ziguinchor", "jola", 0.3),
        ("gin_mamou", "fula_and_toucouleur", 0.3),
        ("sle_southern", "mende", 0.4),
        ("lbr_nimba", "dan", 0.3),
        ("gha_ashanti", "akan", 0.7),
        ("gha_northern", "dagomba", 0.15),
        ("tgo_kara", "kabye", 0.35),
        ("ben_atakora", "betammaribe", 0.2),
        ("bfa_kadiogo", "mossi", 0.6),
        ("mli_mopti", "dogon", 0.1),
        ("mli_segou", "bamanan", 0.39),
        ("ner_dosso", "zarma", 0.4),
        ("nga_enugu", "igbo", 0.7),
        ("nga_lagos", "yoruba", 0.5),
        ("nga_rivers", "ijaw", 0.1),
        ("nga_benue", "tiv", 0.4),
        ("eth_amhara", "amhara", 0.55),
        ("eth_tigray", "tigrayan_and_tigrinya", 0.55),
        ("eth_afar", "afar", 0.3),
        ("som_bari", "somali", 0.8),
        ("sds_jonglei", "dinka", 0.25),
        ("ken_central", "kikuyu", 0.3),
        ("ken_nyanza", "luo", 0.35),
        ("ken_western", "luhya", 0.3),
        ("tza_mwanza", "sukuma", 0.5),
        ("tza_kilimanjaro", "chaga", 0.6),
        ("tza_dar_es_salaam", "zaramo", 0.1),
    ] {
        if hierarchy.states().iter().any(|s| s.key == state) {
            let found = mean(state, culture);
            assert!(found > at_least, "{culture} in {state}: {found}");
        }
    }
}

#[test]
fn west_and_east_african_cities_hold_the_peoples_they_are_known_for() {
    let hierarchy = hierarchy();
    let table = moc_map::CultureTable::load(&map_directory(), &hierarchy);
    let share_in = |name: &str, culture: &str| {
        table
            .of(province_named(&hierarchy, name).id, 2016)
            .iter()
            .find(|share| share.culture == culture)
            .map_or(0.0, |share| share.share)
    };
    for (name, culture, at_least) in [
        ("Lagos", "yoruba", 0.45),
        ("Lagos", "igbo", 0.08),
        ("Kano", "hausa", 0.6),
        ("Port Harcourt", "ikwerre", 0.12),
        ("Accra", "ga_dangme", 0.15),
        ("Abidjan", "akan", 0.12),
        ("Dakar", "wolof", 0.3),
        ("Bamako", "bamanan", 0.25),
        ("Ouagadougou", "mossi", 0.5),
        ("Freetown", "krio", 0.1),
        ("Monrovia", "kpelle", 0.1),
        ("Addis Ababa", "amhara", 0.3),
        ("Nairobi", "kikuyu", 0.25),
        ("Nairobi", "luo", 0.08),
        ("Dar es Salaam", "swahili", 0.08),
        ("Mogadishu", "somali", 0.8),
    ] {
        let found = share_in(name, culture);
        assert!(found > at_least, "{culture} in {name}: {found}");
    }
}

#[test]
fn west_and_east_africa_speak_what_they_should() {
    let hierarchy = hierarchy();
    let speaks = |name: &str, language: &str| -> f32 {
        language_share(
            &language_mix(&hierarchy, province_named(&hierarchy, name).id),
            language,
        )
    };
    let leader = |name: &str| -> String {
        language_mix(&hierarchy, province_named(&hierarchy, name).id)[0]
            .0
            .clone()
    };
    assert_eq!(leader("Kano"), "hausa");
    assert_eq!(leader("Mogadishu"), "somali");
    assert_eq!(leader("Dakar"), "wolof");
    assert!(speaks("Lagos", "english") > 0.03);
    assert!(speaks("Abidjan", "french") > 0.03);
    assert!(speaks("Nairobi", "swahili") > 0.03);
    // No written province is left unknown on the language map.
    let cultures = moc_map::CultureTable::load(&map_directory(), &hierarchy);
    let languages = moc_map::LanguageTable::load(&map_directory(), &hierarchy);
    let assets = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
    let catalogue = moc_core::Cultures::load(&assets).expect("catalogue");
    for countries in [WEST_AFRICA, EAST_AFRICA] {
        for id in provinces_of_countries(&hierarchy, countries) {
            let mix = languages.of(id, 2016, &cultures, &catalogue);
            let unknown: f32 = mix
                .iter()
                .filter(|share| share.culture == "other")
                .map(|share| share.share)
                .sum();
            assert!(unknown < 0.01, "{}", hierarchy.province(id).unwrap().name);
        }
    }
}

#[test]
fn every_people_the_catalogue_had_named_and_not_placed_is_now_on_the_map() {
    // `placement_gaps_2016.txt` lists, as `people KEY: Name`, the 217 peoples of Africa and the
    // Americas that were catalogue-only until every region was written. Each is somewhere on the
    // 2016 map, and none lives in more than a few percent of the world's provinces: they are small.
    let assets = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
    let spec = std::fs::read_to_string(assets.join("culture/placement_gaps_2016.txt")).unwrap();
    let keys: Vec<&str> = spec
        .lines()
        .filter_map(|line| line.strip_prefix("people "))
        .filter_map(|rest| rest.split(':').next())
        .collect();
    assert_eq!(keys.len(), 217);

    let hierarchy = hierarchy();
    let table = moc_map::CultureTable::load(&map_directory(), &hierarchy);
    let mut best = std::collections::HashMap::<&str, f32>::new();
    let mut present = std::collections::HashMap::<&str, usize>::new();
    for province in hierarchy.provinces().iter().filter(|p| !p.is_water) {
        for share in table.of(province.id, 2016) {
            if let Some(key) = keys.iter().find(|key| **key == share.culture) {
                let slot = best.entry(*key).or_insert(0.0);
                *slot = slot.max(share.share);
                if share.share > 0.005 {
                    *present.entry(*key).or_default() += 1;
                }
            }
        }
    }
    let total = hierarchy.provinces().iter().filter(|p| !p.is_water).count();
    for key in &keys {
        let found = best.get(key).copied().unwrap_or(0.0);
        assert!(found > 0.01, "{key} is nowhere on the map: {found}");
        assert!(
            present.get(key).copied().unwrap_or(0) * 20 < total,
            "{key} covers too much of the world"
        );
    }

    // The homelands that run beside peoples already written are counted with them, not instead of
    // them: the Diné stand beside the Navajo, and the Tlingit and Haida beside Tlingit and Haida.
    for key in ["dine", "tlingit", "haida", "anishinaabe", "haudenosaunee"] {
        assert!(
            best[key] > 0.03,
            "{key} is a real share somewhere: {}",
            best[key]
        );
    }
}

const MIDDLE_EAST: &[&str] = &[
    "TUR", "GEO", "ARM", "AZE", "IRN", "IRQ", "SYR", "LBN", "ISR", "PSX", "JOR", "CYP", "CYN",
    "SAU", "YEM", "OMN", "ARE", "QAT", "BHR", "KWT", "AFG",
];
const MIDDLE_EAST_NEW_PEOPLES: &[&str] = &[
    "alevi_turk",
    "alawite",
    "maronite",
    "lebanese_shia",
    "iraqi_shia_arab",
    "marsh_arab",
    "kakai",
    "bakhtiari",
    "samaritan",
    "turkish_cypriot",
    "najdi",
    "hijazi",
    "asiri",
    "saudi_shia",
    "hadrami",
    "tihami",
    "adeni",
    "shihuh",
    "jibbali",
    "zanzibari_omani",
    "lawatiya",
    "baharna",
    "gulf_ajam",
    "mingrelian",
    "svan",
];
const MIDDLE_EAST_PEOPLES: &[&str] = &[
    "turkish",
    "kurd",
    "zaza",
    "laz",
    "hemshin",
    "arab_turkey",
    "circassian",
    "georgian",
    "armenian",
    "azerbaijani",
    "lezgin",
    "talysh",
    "tat",
    "persian",
    "lur",
    "gilaki",
    "mazandarani",
    "baloch",
    "qashqai",
    "khorasani_turk",
    "iraqi_and_syrian_turkmen",
    "turkmen",
    "assyrian",
    "yazidi",
    "shabak",
    "mandaean",
    "afro_iraqi",
    "arab_iran",
    "iraqi_arab",
    "syrian",
    "lebanese",
    "palestinian",
    "jordanian",
    "druze",
    "bedouin",
    "ashkenazi_jewish",
    "mizrahi_jewish",
    "sephardi_jewish",
    "beta_israel",
    "bukharan_jewish",
    "georgian_jewish",
    "mountain_jewish",
    "greek_cypriot",
    "saudi",
    "yemeni",
    "omani",
    "emirati",
    "qatari",
    "bahraini",
    "kuwaiti",
    "mahri",
    "soqotri",
    "muhamasheen",
    "pashtun",
    "tajik",
    "hazara",
    "uzbek",
    "aimaq",
    "nuristani",
    "pashai",
    "pamiri",
    "qizilbash",
    "brahui",
    "central_asian_arab",
    "kyrgyz",
    "chechen",
    "abkhaz",
    "ossetian",
    "avar",
    "tsakhur",
    "udi",
];

#[test]
fn every_province_of_the_middle_east_is_written_and_its_peoples_are_on_the_map() {
    let hierarchy = hierarchy();
    let table = moc_map::CultureTable::load(&map_directory(), &hierarchy);
    let provinces = provinces_of_countries(&hierarchy, MIDDLE_EAST);
    assert!(provinces.len() > 1_000, "{} provinces", provinces.len());
    let mut best = std::collections::HashMap::<&str, f32>::new();
    for &id in &provinces {
        let shares = table.of(id, 2016);
        assert!(
            !shares.is_empty(),
            "{} is unwritten",
            hierarchy.province(id).unwrap().name
        );
        let total: f32 = shares.iter().map(|share| share.share).sum();
        assert!(
            (total - 1.0).abs() < 0.01,
            "{}: {total}",
            hierarchy.province(id).unwrap().name
        );
        for people in MIDDLE_EAST_NEW_PEOPLES.iter().chain(MIDDLE_EAST_PEOPLES) {
            let share = shares
                .iter()
                .find(|share| share.culture == *people)
                .map_or(0.0, |share| share.share);
            let slot = best.entry(*people).or_insert(0.0);
            *slot = slot.max(share);
        }
    }
    for people in MIDDLE_EAST_NEW_PEOPLES.iter().chain(MIDDLE_EAST_PEOPLES) {
        assert!(
            best[people] > 0.005,
            "{people} is nowhere on the map: {}",
            best[people]
        );
    }
}

#[test]
fn the_middle_easts_peoples_are_homelands_and_not_borders() {
    let hierarchy = hierarchy();
    let table = moc_map::CultureTable::load(&map_directory(), &hierarchy);
    let mean = |state: &str, culture: &str| mean_share(&hierarchy, &table, state, 2016, culture);
    for (state, culture, at_least) in [
        ("tur_diyarbakir", "kurd", 0.49),
        ("tur_hakkari", "kurd", 0.63),
        ("tur_konya", "turkish", 0.61),
        ("tur_rize", "laz", 0.15),
        ("tur_tunceli", "zaza", 0.28),
        ("tur_hatay", "arab_turkey", 0.11),
        ("tur_sivas", "alevi_turk", 0.23),
        ("tur_igdir", "azerbaijani", 0.24),
        ("tur_kars", "azerbaijani", 0.09),
        ("tur_artvin", "georgian", 0.08),
        ("tur_van", "kurd", 0.51),
        ("tur_mardin", "arab_turkey", 0.08),
        ("tur_sanliurfa", "syrian", 0.07),
        ("tur_gaziantep", "syrian", 0.12),
        ("tur_istanbul", "turkish", 0.44),
        ("irq_dihok", "kurd", 0.59),
        ("irq_arbil", "kurd", 0.56),
        ("irq_as_sulaymaniyah", "kurd", 0.63),
        ("irq_an_najaf", "iraqi_shia_arab", 0.56),
        ("irq_al_anbar", "iraqi_arab", 0.57),
        ("irq_maysan", "marsh_arab", 0.20),
        ("irq_ninawa", "yazidi", 0.15),
        ("irq_dihok", "assyrian", 0.06),
        ("irq_at_ta_mim", "iraqi_and_syrian_turkmen", 0.16),
        ("irq_dhi_qar", "iraqi_shia_arab", 0.51),
        ("irn_kordestan", "kurd", 0.52),
        ("irn_kermanshah", "kurd", 0.50),
        ("irn_west_azarbaijan", "kurd", 0.30),
        ("irn_west_azarbaijan", "azerbaijani", 0.36),
        ("irn_east_azarbaijan", "azerbaijani", 0.57),
        ("irn_zanjan", "azerbaijani", 0.55),
        ("irn_lorestan", "lur", 0.46),
        ("irn_chahar_mahall_and_bakhtiari", "bakhtiari", 0.47),
        ("irn_gilan", "gilaki", 0.52),
        ("irn_mazandaran", "mazandarani", 0.45),
        ("irn_golestan", "turkmen", 0.23),
        ("irn_khuzestan", "arab_iran", 0.22),
        ("irn_sistan_and_baluchestan", "baloch", 0.46),
        ("irn_fars", "qashqai", 0.08),
        ("irn_esfahan", "persian", 0.55),
        ("irn_north_khorasan", "kurd", 0.21),
        ("irn_ardebil", "talysh", 0.17),
        ("irn_kohgiluyeh_and_buyer_ahmad", "lur", 0.49),
        ("syr_hasaka_al_haksa", "kurd", 0.34),
        ("syr_lattakia", "alawite", 0.46),
        ("syr_as_suwayda", "druze", 0.61),
        ("syr_aleppo", "kurd", 0.09),
        ("syr_dayr_az_zawr", "iraqi_arab", 0.31),
        ("syr_homs_hims", "alawite", 0.13),
        ("lbn_an_nabatiyah", "lebanese_shia", 0.57),
        ("lbn_north_lebanon", "maronite", 0.18),
        ("lbn_beqaa", "lebanese_shia", 0.26),
        ("isr_hamerkaz", "ashkenazi_jewish", 0.31),
        ("isr_hadarom", "bedouin", 0.16),
        ("psx_west_bank", "palestinian", 0.65),
        ("jor_amman", "palestinian", 0.20),
        ("jor_ma_an", "bedouin", 0.25),
        ("jor_zarqa", "palestinian", 0.25),
        ("cyp_limassol", "greek_cypriot", 0.52),
        ("cyn_northern_cyprus", "turkish_cypriot", 0.37),
        ("cyn_northern_cyprus", "turkish", 0.26),
        ("geo_samegrelo_zemo_svaneti", "mingrelian", 0.40),
        ("geo_abkhazia", "abkhaz", 0.34),
        ("geo_shida_kartli", "ossetian", 0.39),
        ("geo_samtskhe_javakheti", "armenian", 0.37),
        ("arm_aragatsotn", "yazidi", 0.08),
        ("arm_lori", "armenian", 0.56),
        ("sau_ar_riyad", "najdi", 0.33),
        ("sau_makkah", "hijazi", 0.26),
        ("sau_asir", "asiri", 0.47),
        ("sau_ash_sharqiyah", "saudi_shia", 0.16),
        ("sau_jizan", "tihami", 0.26),
        ("sau_al_hudud_ash_shamaliyah", "bedouin", 0.32),
        ("yem_hadramawt", "hadrami", 0.56),
        ("yem_al_mahrah", "mahri", 0.46),
        ("yem_al_hudaydah", "tihami", 0.25),
        ("omn_dhofar", "jibbali", 0.19),
        ("omn_musandam", "shihuh", 0.29),
        ("omn_ad_dakhliyah", "omani", 0.54),
        ("qat_ar_rayyan", "nepali", 0.09),
        ("bhr_al_manamah", "baharna", 0.24),
        ("are_ras_al_khaymah", "emirati", 0.19),
        ("afg_kandahar", "pashtun", 0.44),
        ("afg_bamyan", "hazara", 0.52),
        ("afg_badakhshan", "tajik", 0.39),
        ("afg_jawzjan", "uzbek", 0.42),
        ("afg_nuristan", "nuristani", 0.52),
        ("afg_nimroz", "baloch", 0.11),
        ("afg_hirat", "tajik", 0.26),
        ("afg_badghis", "aimaq", 0.30),
        ("afg_paktya", "pashtun", 0.60),
        ("afg_badakhshan", "pamiri", 0.10),
        ("afg_ghor", "aimaq", 0.16),
        ("afg_kabul", "tajik", 0.27),
        ("afg_balkh", "uzbek", 0.17),
    ] {
        if hierarchy.states().iter().any(|s| s.key == state) {
            let found = mean(state, culture);
            assert!(found > at_least, "{culture} in {state}: {found}");
        }
    }
    // The Kurds are one people in four states, the Azerbaijanis in two, the Baloch in three,
    // the Arab tribes of the Euphrates in two, and the Armenians and Ossetians on both sides of
    // the Caucasus.
    for (state, culture) in [
        ("tur_diyarbakir", "kurd"),
        ("irq_arbil", "kurd"),
        ("irn_kordestan", "kurd"),
        ("syr_hasaka_al_haksa", "kurd"),
        ("irn_east_azarbaijan", "azerbaijani"),
        ("tur_igdir", "azerbaijani"),
        ("irn_sistan_and_baluchestan", "baloch"),
        ("afg_nimroz", "baloch"),
        ("irq_al_anbar", "iraqi_arab"),
        ("syr_dayr_az_zawr", "iraqi_arab"),
        ("afg_kandahar", "pashtun"),
        ("afg_paktya", "pashtun"),
    ] {
        assert!(mean(state, culture) > 0.1, "{culture} in {state}");
    }
    // No state is the whole of its people: the cities of the Gulf are mostly foreign.
    assert!(mean("qat_ar_rayyan", "qatari") < 0.2);
    assert!(mean("are_dubay", "emirati") < 0.2);
}

#[test]
fn the_middle_easts_cities_hold_the_peoples_they_are_known_for() {
    let hierarchy = hierarchy();
    let table = moc_map::CultureTable::load(&map_directory(), &hierarchy);
    let share_in = |name: &str, culture: &str| {
        table
            .of(province_named(&hierarchy, name).id, 2016)
            .iter()
            .find(|share| share.culture == culture)
            .map_or(0.0, |share| share.share)
    };
    for (name, culture, at_least) in [
        ("Istanbul", "turkish", 0.5),
        ("Istanbul", "kurd", 0.08),
        ("Istanbul", "alevi_turk", 0.05),
        ("Ankara", "turkish", 0.55),
        ("Tehran", "persian", 0.45),
        ("Tehran", "azerbaijani", 0.15),
        ("Tabriz", "azerbaijani", 0.8),
        ("Baghdad", "iraqi_shia_arab", 0.4),
        ("Baghdad", "iraqi_arab", 0.25),
        ("Basra", "iraqi_shia_arab", 0.6),
        ("Mosul", "iraqi_arab", 0.5),
        ("Kirkuk", "kurd", 0.25),
        ("Kirkuk", "iraqi_and_syrian_turkmen", 0.15),
        ("Damascus", "syrian", 0.6),
        ("Aleppo", "kurd", 0.08),
        ("Beirut", "maronite", 0.15),
        ("Beirut", "lebanese_shia", 0.15),
        ("Beirut", "druze", 0.04),
        ("Tel Aviv", "ashkenazi_jewish", 0.35),
        ("Tel Aviv", "mizrahi_jewish", 0.15),
        ("Haifa", "palestinian", 0.15),
        ("Nazareth", "palestinian", 0.3),
        ("Nazareth", "druze", 0.08),
        ("Beer Sheva", "bedouin", 0.15),
        ("Amman", "palestinian", 0.2),
        ("Riyadh", "najdi", 0.3),
        ("Riyadh", "bengali", 0.04),
        ("Jeddah", "hijazi", 0.2),
        ("Jeddah", "yemeni", 0.04),
        ("Makkah", "javanese", 0.01),
        ("Dammam", "saudi_shia", 0.08),
        ("Dubai", "emirati", 0.04),
        ("Dubai", "hindi", 0.08),
        ("Doha", "malayali", 0.1),
        ("Doha", "nepali", 0.1),
        ("Kuwait City", "kuwaiti", 0.2),
        ("Muscat", "omani", 0.3),
        ("Muscat", "lawatiya", 0.03),
        ("Kabul", "tajik", 0.3),
        ("Kabul", "pashtun", 0.25),
        ("Kabul", "hazara", 0.1),
        ("Mazar-i-Sharif", "uzbek", 0.18),
        ("Tbilisi", "georgian", 0.7),
        ("Tbilisi", "armenian", 0.05),
        ("Yerevan", "armenian", 0.9),
        ("Baku", "azerbaijani", 0.8),
        ("Nicosia", "greek_cypriot", 0.6),
    ] {
        let found = share_in(name, culture);
        assert!(found > at_least, "{culture} in {name}: {found}");
    }
}

#[test]
fn the_middle_east_speaks_what_it_should() {
    let hierarchy = hierarchy();
    let leader = |name: &str| -> String {
        language_mix(&hierarchy, province_named(&hierarchy, name).id)[0]
            .0
            .clone()
    };
    let speaks = |name: &str, language: &str| -> f32 {
        language_share(
            &language_mix(&hierarchy, province_named(&hierarchy, name).id),
            language,
        )
    };
    assert_eq!(leader("Istanbul"), "turkish");
    assert_eq!(leader("Tehran"), "persian");
    assert_eq!(leader("Tabriz"), "azerbaijani");
    assert_eq!(leader("Tbilisi"), "georgian");
    assert_eq!(leader("Yerevan"), "armenian");
    assert_eq!(leader("Baku"), "azerbaijani");
    assert_eq!(leader("Riyadh"), "arabic");
    assert_eq!(leader("Damascus"), "arabic");
    assert_eq!(leader("Baghdad"), "arabic");
    assert_eq!(leader("Beirut"), "arabic");
    assert_eq!(leader("Nicosia"), "greek");
    assert_eq!(leader("Kabul"), "dari");
    assert!(speaks("Tel Aviv", "hebrew") > 0.5);
    assert!(speaks("Kirkuk", "sorani") > 0.2);
    assert!(speaks("Kirkuk", "turkmen") > 0.1);
    assert!(speaks("Dubai", "arabic") > 0.05);
    assert!(speaks("Kabul", "pashto") > 0.2);
    assert!(speaks("Mosul", "assyrian") > 0.02);
}

const CENTRAL_ASIA: &[&str] = &["KAZ", "UZB", "TKM", "KGZ", "TJK", "MNG", "CHN", "RUS"];
const CENTRAL_ASIA_NEW_PEOPLES: &[&str] = &[
    "nganasan",
    "enets",
    "tofalar",
    "siberian_yupik",
    "negidal",
    "orok",
    "teleut",
    "tubalar",
    "kumandin",
    "siberian_tatar",
    "pomor",
    "meskhetian_turk",
    "dungan",
    "koryo_saram",
    "yagnobi",
    "oirat",
    "khampa",
    "amdowa",
];
const CENTRAL_ASIA_PEOPLES: &[&str] = &[
    "russian",
    "ukrainian",
    "belarusian",
    "tatar",
    "bashkir",
    "chuvash",
    "komi",
    "mari",
    "mordvin",
    "udmurt",
    "karelian",
    "veps",
    "sami",
    "buryat",
    "sakha",
    "even",
    "evenk",
    "dolgan",
    "nenets",
    "khanty",
    "mansi",
    "selkup",
    "ket",
    "chukchi",
    "koryak",
    "itelmen",
    "kamchadal",
    "yukaghir",
    "nivkh",
    "nanai",
    "ulch",
    "udege",
    "altai",
    "khakas",
    "shor",
    "soyot",
    "tuvan",
    "kazakh",
    "karakalpak",
    "uyghur",
    "mongol",
    "daur",
    "manchu",
    "xibe",
    "oroqen",
    "salar",
    "yugur",
    "bonan",
    "dongxiang",
    "tu",
    "han",
    "hui",
    "tibetan",
    "korean",
    "uzbek",
    "kyrgyz",
    "tajik",
    "turkmen",
    "pamiri",
];

#[test]
fn the_written_part_of_central_asia_has_every_people_on_the_map() {
    let hierarchy = hierarchy();
    let table = moc_map::CultureTable::load(&map_directory(), &hierarchy);
    let provinces: Vec<_> = provinces_of_countries(&hierarchy, CENTRAL_ASIA)
        .into_iter()
        .filter(|&id| !table.of(id, 2016).is_empty())
        .collect();
    // 4,982 provinces of Russia, China, Mongolia and the five republics are written.
    assert!(provinces.len() > 4_900, "{} provinces", provinces.len());
    let mut best = std::collections::HashMap::<&str, f32>::new();
    for &id in &provinces {
        let shares = table.of(id, 2016);
        let total: f32 = shares.iter().map(|share| share.share).sum();
        assert!(
            (total - 1.0).abs() < 0.01,
            "{}: {total}",
            hierarchy.province(id).unwrap().name
        );
        for people in CENTRAL_ASIA_NEW_PEOPLES.iter().chain(CENTRAL_ASIA_PEOPLES) {
            let share = shares
                .iter()
                .find(|share| share.culture == *people)
                .map_or(0.0, |share| share.share);
            let slot = best.entry(*people).or_insert(0.0);
            *slot = slot.max(share);
        }
    }
    for people in CENTRAL_ASIA_NEW_PEOPLES.iter().chain(CENTRAL_ASIA_PEOPLES) {
        assert!(
            best[people] > 0.005,
            "{people} is nowhere on the map: {}",
            best[people]
        );
    }
}

#[test]
fn the_peoples_of_inner_asia_are_homelands_and_not_borders() {
    let hierarchy = hierarchy();
    let table = moc_map::CultureTable::load(&map_directory(), &hierarchy);
    let mean = |state: &str, culture: &str| mean_share(&hierarchy, &table, state, 2016, culture);
    for (state, culture, at_least) in [
        ("rus_tatarstan", "tatar", 0.31),
        ("rus_bashkortostan", "bashkir", 0.18),
        ("rus_chuvash", "chuvash", 0.37),
        ("rus_mariy_el", "mari", 0.26),
        ("rus_udmurt", "udmurt", 0.15),
        ("rus_komi", "komi", 0.15),
        ("rus_nenets", "nenets", 0.17),
        ("rus_tuva", "tuvan", 0.49),
        ("rus_sakha_yakutia", "sakha", 0.37),
        ("rus_buryat", "buryat", 0.23),
        ("rus_khakass", "khakas", 0.22),
        ("rus_gorno_altay", "altai", 0.25),
        ("rus_chukchi_autonomous_okrug", "chukchi", 0.20),
        ("rus_kamchatka", "koryak", 0.06),
        ("rus_yamal_nenets", "nenets", 0.07),
        ("rus_khanty_mansiy", "khanty", 0.03),
        ("rus_novosibirsk", "russian", 0.66),
        ("rus_krasnoyarsk", "russian", 0.61),
        ("rus_sverdlovsk", "russian", 0.58),
        ("rus_karelia", "karelian", 0.05),
        ("rus_arkhangel_sk", "pomor", 0.04),
        ("rus_orenburg", "kazakh", 0.08),
        ("rus_sakhalin", "korean", 0.03),
        ("rus_tyumen", "siberian_tatar", 0.05),
        ("rus_chita", "buryat", 0.10),
        ("chn_xinjiang", "uyghur", 0.30),
        ("chn_xinjiang", "kazakh", 0.08),
        ("chn_xinjiang", "han", 0.20),
        ("chn_xizang", "tibetan", 0.55),
        ("chn_qinghai", "amdowa", 0.09),
        ("chn_qinghai", "khampa", 0.07),
        ("chn_qinghai", "hui", 0.07),
        ("chn_gansu", "hui", 0.06),
        ("chn_gansu", "dongxiang", 0.01),
        ("chn_ningxia", "hui", 0.21),
        ("chn_inner_mongol", "mongol", 0.18),
        ("chn_inner_mongol", "han", 0.48),
        ("chn_heilongjiang", "han", 0.60),
        ("chn_jilin", "korean", 0.06),
        ("chn_liaoning", "manchu", 0.09),
        ("mng_bayan_lgiy", "kazakh", 0.45),
        ("mng_uvs", "oirat", 0.31),
        ("mng_hovd", "oirat", 0.30),
        ("mng_ulaanbaatar", "mongol", 0.66),
        ("mng_hentiy", "mongol", 0.64),
        ("kaz_north_kazakhstan", "russian", 0.35),
        ("kaz_qostanay", "russian", 0.29),
        ("kaz_south_kazakhstan", "uzbek", 0.12),
        ("kaz_almaty", "uyghur", 0.07),
        ("kaz_mangghystau", "kazakh", 0.57),
        ("kaz_qyzylorda", "kazakh", 0.65),
        ("kaz_pavlodar", "russian", 0.28),
        ("uzb_karakalpakstan", "karakalpak", 0.25),
        ("uzb_samarkand", "tajik", 0.24),
        ("uzb_bukhoro", "tajik", 0.12),
        ("tkm_tashauz", "uzbek", 0.10),
        ("tkm_mary", "turkmen", 0.64),
        ("kgz_osh", "uzbek", 0.26),
        ("kgz_chuy", "russian", 0.14),
        ("kgz_naryn", "kyrgyz", 0.57),
        ("tjk_gorno_badakhshan", "pamiri", 0.47),
        ("tjk_leninabad", "uzbek", 0.20),
        ("tjk_khatlon", "tajik", 0.53),
    ] {
        if hierarchy.states().iter().any(|s| s.key == state) {
            let found = mean(state, culture);
            assert!(found > at_least, "{culture} in {state}: {found}");
        }
    }
    // The Kazakhs are one people in four countries, the Uyghurs in three, the Mongols in two,
    // the Kyrgyz in three, the Tajiks and Uzbeks on both sides of the Amu Darya.
    for (state, culture) in [
        ("kaz_south_kazakhstan", "kazakh"),
        ("chn_xinjiang", "kazakh"),
        ("mng_bayan_lgiy", "kazakh"),
        ("rus_orenburg", "kazakh"),
        ("chn_xinjiang", "uyghur"),
        ("kaz_almaty", "uyghur"),
        ("chn_inner_mongol", "mongol"),
        ("mng_ulaanbaatar", "mongol"),
        ("rus_buryat", "buryat"),
        ("kgz_naryn", "kyrgyz"),
        ("uzb_samarkand", "tajik"),
        ("tjk_khatlon", "tajik"),
        ("kaz_south_kazakhstan", "uzbek"),
        ("tjk_leninabad", "uzbek"),
    ] {
        assert!(mean(state, culture) > 0.04, "{culture} in {state}");
    }
    assert!(mean("chn_xinjiang", "kyrgyz") > 0.005);
    assert!(mean("tjk_gorno_badakhshan", "kyrgyz") > 0.03);
    // Russians are the majority of the whole of Siberia and the north of Kazakhstan.
    assert!(mean("rus_novosibirsk", "russian") > 0.8);
    assert!(mean("kaz_north_kazakhstan", "russian") > 0.35);
}

#[test]
fn the_cities_of_inner_asia_hold_the_peoples_they_are_known_for() {
    let hierarchy = hierarchy();
    let table = moc_map::CultureTable::load(&map_directory(), &hierarchy);
    let share_in = |name: &str, culture: &str| {
        table
            .of(province_named(&hierarchy, name).id, 2016)
            .iter()
            .find(|share| share.culture == culture)
            .map_or(0.0, |share| share.share)
    };
    for (name, culture, at_least) in [
        ("Ürümqi", "han", 0.6),
        ("Ürümqi", "uyghur", 0.08),
        ("Kashgar", "uyghur", 0.8),
        ("Lhasa", "tibetan", 0.65),
        ("Lhasa", "han", 0.12),
        ("Xining", "hui", 0.15),
        ("Lanzhou", "han", 0.8),
        ("Hohhot", "mongol", 0.06),
        ("Harbin", "han", 0.9),
        ("Changchun", "korean", 0.02),
        ("Shenyeng", "manchu", 0.05),
        ("Almaty", "kazakh", 0.5),
        ("Almaty", "russian", 0.1),
        ("Shymkent", "uzbek", 0.1),
        ("Tashkent", "uzbek", 0.55),
        ("Tashkent", "russian", 0.08),
        ("Samarkand", "tajik", 0.25),
        ("Bishkek", "russian", 0.12),
        ("Osh", "uzbek", 0.3),
        ("Dushanbe", "tajik", 0.75),
        ("Ashgabat", "russian", 0.05),
        ("Ulaanbaatar", "mongol", 0.9),
        ("Kazan", "tatar", 0.4),
        ("Ufa", "bashkir", 0.1),
        ("Ufa", "tatar", 0.15),
        ("Cheboksary", "chuvash", 0.5),
        ("Yekaterinburg", "russian", 0.85),
        ("Yakutsk", "sakha", 0.4),
        ("Ulan-Ude", "buryat", 0.25),
        ("Kyzyl", "tuvan", 0.65),
        ("Vladivostok", "russian", 0.9),
    ] {
        let found = share_in(name, culture);
        assert!(found > at_least, "{culture} in {name}: {found}");
    }
}

#[test]
fn inner_asia_speaks_what_it_should() {
    let hierarchy = hierarchy();
    let leader = |name: &str| -> String {
        language_mix(&hierarchy, province_named(&hierarchy, name).id)[0]
            .0
            .clone()
    };
    let speaks = |name: &str, language: &str| -> f32 {
        language_share(
            &language_mix(&hierarchy, province_named(&hierarchy, name).id),
            language,
        )
    };
    assert_eq!(leader("Ulaanbaatar"), "mongolian");
    assert_eq!(leader("Ürümqi"), "chinese");
    assert_eq!(leader("Kashgar"), "uyghur");
    assert_eq!(leader("Lhasa"), "tibetan");
    assert_eq!(leader("Tashkent"), "uzbek");
    assert_eq!(leader("Ashgabat"), "turkmen");
    assert_eq!(leader("Kazan"), "russian");
    assert_eq!(leader("Yekaterinburg"), "russian");
    assert_eq!(leader("Kyzyl"), "tuvan");
    assert!(speaks("Almaty", "russian") > 0.2);
    assert!(speaks("Almaty", "kazakh") > 0.3);
    assert!(speaks("Kazan", "tatar") > 0.2);
    assert!(speaks("Yakutsk", "sakha") > 0.25);
    assert!(speaks("Bishkek", "russian") > 0.2);
    assert!(speaks("Harbin", "chinese") > 0.9);
}

const PACIFIC: &[&str] = &[
    "AUS", "NZL", "PNG", "FJI", "SLB", "VUT", "NCL", "WSM", "ASM", "TON", "KIR", "NRU", "MHL",
    "FSM", "PLW", "GUM", "MNP", "PYF", "COK", "NIU", "WLF", "PCN", "NFK", "IOA",
];
const PACIFIC_NEW_PEOPLES: &[&str] = &[
    "australian",
    "new_zealander",
    "greek_australian",
    "italian_australian",
    "chinese_australian",
    "lebanese_australian",
    "vietnamese_australian",
    "indian_australian",
    "german_australian",
    "maltese_australian",
    "croatian_australian",
    "filipino_australian",
    "yolngu",
    "anangu",
    "arrernte",
    "warlpiri",
    "noongar",
    "yamatji",
    "martu",
    "kimberley_aboriginal",
    "tiwi",
    "murri",
    "koori",
    "nunga",
    "palawa",
    "wiradjuri",
    "cape_york_aboriginal",
    "chimbu",
    "melpa",
    "wahgi",
    "kewa",
    "mendi",
    "duna",
    "gimi",
    "fore",
    "kamano",
    "tolai",
    "baining",
    "nakanai",
    "manus",
    "lavongai",
    "motu",
    "toaripi",
    "kiwai",
    "gogodala",
    "orokaiva",
    "mekeo",
    "trobriander",
    "dobu",
    "iatmul",
    "abelam",
    "arapesh",
    "sawos",
    "banaban",
    "caldoche",
    "moriori",
    "norfolk_islander",
    "pitcairn_islander",
    "tuamotuan",
    "demi",
    "malaitan",
    "christmas_islander",
    "sepik_peoples",
    "highland_peoples",
    "north_coast_peoples",
    "south_coast_papuans",
    "island_melanesians",
];
const PACIFIC_PEOPLES: &[&str] = &[
    "aboriginal_australian",
    "australian_south_sea_islander",
    "bougainvillean",
    "kanak",
    "ni_vanuatu",
    "solomon_islander",
    "itaukei",
    "torres_strait_islander",
    "indo_fijian",
    "enga",
    "huli",
    "chamoru",
    "carolinian",
    "chuukese",
    "i_kiribati",
    "kosraean",
    "marshallese",
    "mortlockese",
    "nauruan",
    "palauan",
    "pohnpeian",
    "yap_outer_islander",
    "yapese",
    "cook_islands_maori",
    "futunan",
    "marquesan",
    "maori",
    "niuean",
    "polynesian_outlier_peoples",
    "rotuman",
    "samoan",
    "tahitian",
    "tokelauan",
    "tongan",
    "tuvaluan",
    "wallisian",
];

#[test]
fn australia_and_the_pacific_have_every_people_on_the_map() {
    let hierarchy = hierarchy();
    let table = moc_map::CultureTable::load(&map_directory(), &hierarchy);
    let provinces: Vec<_> = provinces_of_countries(&hierarchy, PACIFIC)
        .into_iter()
        .filter(|&id| !table.of(id, 2016).is_empty())
        .collect();
    // 1,279 provinces of Australia, New Zealand and the islands are written.
    assert!(provinces.len() > 1_200, "{} provinces", provinces.len());
    let mut best = std::collections::HashMap::<&str, f32>::new();
    for &id in &provinces {
        let shares = table.of(id, 2016);
        let total: f32 = shares.iter().map(|share| share.share).sum();
        assert!(
            (total - 1.0).abs() < 0.01,
            "{}: {total}",
            hierarchy.province(id).unwrap().name
        );
        for people in PACIFIC_NEW_PEOPLES.iter().chain(PACIFIC_PEOPLES) {
            let share = shares
                .iter()
                .find(|share| share.culture == *people)
                .map_or(0.0, |share| share.share);
            let slot = best.entry(*people).or_insert(0.0);
            *slot = slot.max(share);
        }
    }
    for people in PACIFIC_NEW_PEOPLES.iter().chain(PACIFIC_PEOPLES) {
        assert!(
            best[people] > 0.005,
            "{people} is nowhere on the map: {}",
            best[people]
        );
    }
}

#[test]
fn the_peoples_of_the_pacific_are_homelands_and_not_borders() {
    let hierarchy = hierarchy();
    let table = moc_map::CultureTable::load(&map_directory(), &hierarchy);
    let mean = |state: &str, culture: &str| mean_share(&hierarchy, &table, state, 2016, culture);
    for (state, culture, at_least) in [
        ("aus_northern_territory", "yolngu", 0.14),
        ("aus_northern_territory", "anangu", 0.03),
        ("aus_northern_territory", "warlpiri", 0.04),
        ("aus_northern_territory", "arrernte", 0.03),
        ("aus_western_australia", "martu", 0.02),
        ("aus_western_australia", "kimberley_aboriginal", 0.03),
        ("aus_western_australia", "noongar", 0.01),
        ("aus_queensland", "cape_york_aboriginal", 0.02),
        ("aus_queensland", "murri", 0.02),
        ("aus_queensland", "torres_strait_islander", 0.02),
        ("aus_tasmania", "palawa", 0.01),
        ("aus_south_australia", "anangu", 0.06),
        ("aus_new_south_wales", "australian", 0.49),
        ("aus_victoria", "greek_australian", 0.02),
        ("aus_victoria", "italian_australian", 0.02),
        ("nzl_northland", "maori", 0.23),
        ("nzl_auckland", "samoan", 0.05),
        ("nzl_canterbury", "new_zealander", 0.57),
        ("nzl_chatham_islands_territory", "moriori", 0.26),
        ("png_chimbu", "chimbu", 0.25),
        ("png_enga", "enga", 0.58),
        ("png_western_highlands", "melpa", 0.40),
        ("png_southern_highlands", "huli", 0.22),
        ("png_southern_highlands", "kewa", 0.12),
        ("png_east_new_britain", "tolai", 0.31),
        ("png_manus", "manus", 0.64),
        ("png_north_solomons", "bougainvillean", 0.67),
        ("png_milne_bay", "trobriander", 0.19),
        ("png_milne_bay", "dobu", 0.23),
        ("png_east_sepik", "iatmul", 0.14),
        ("png_east_sepik", "abelam", 0.10),
        ("png_gulf", "toaripi", 0.13),
        ("png_western", "kiwai", 0.13),
        ("png_central", "motu", 0.09),
        ("png_northern", "orokaiva", 0.40),
        ("png_sandaun", "sepik_peoples", 0.55),
        ("png_morobe", "north_coast_peoples", 0.31),
        ("png_eastern_highlands", "kamano", 0.05),
        ("png_new_ireland", "lavongai", 0.37),
        ("png_west_new_britain", "nakanai", 0.20),
        ("fji_central", "itaukei", 0.39),
        ("fji_western", "indo_fijian", 0.33),
        ("fji_rotuma", "rotuman", 0.63),
        ("slb_malaita", "malaitan", 0.59),
        (
            "slb_rennell_and_bellona",
            "polynesian_outlier_peoples",
            0.65,
        ),
        ("vut_penama", "ni_vanuatu", 0.69),
        ("ncl_nord", "kanak", 0.56),
        ("ncl_les_loyaute", "kanak", 0.67),
        ("ncl_sud", "caldoche", 0.25),
        ("wsm_atua", "samoan", 0.68),
        ("ton_tongatapu", "tongan", 0.69),
        ("fsm_pohnpei", "pohnpeian", 0.58),
        ("fsm_chuuk", "chuukese", 0.63),
        ("fsm_yap", "yapese", 0.42),
        ("fsm_kosrae", "kosraean", 0.67),
        ("mhl_ratak_chain", "marshallese", 0.68),
        ("plw_koror", "palauan", 0.53),
        ("kir_kiribati", "i_kiribati", 0.69),
        ("nru_yaren", "nauruan", 0.44),
        ("gum_guam", "chamoru", 0.25),
        ("mnp_saipan", "tagalog", 0.29),
        ("pyf_windward_islands", "tahitian", 0.41),
        ("pyf_marquesas_islands", "marquesan", 0.63),
        ("pyf_tuamotu_gambier", "tuamotuan", 0.57),
        ("cok_rarotonga", "cook_islands_maori", 0.61),
        ("niu_niue", "niuean", 0.66),
        ("wlf_uvea", "wallisian", 0.53),
        ("wlf_alo", "futunan", 0.64),
        ("asm_eastern", "samoan", 0.61),
        ("pcn_pitcairn_islands", "pitcairn_islander", 0.60),
        ("nfk_norfolk_island", "norfolk_islander", 0.27),
    ] {
        if hierarchy.states().iter().any(|s| s.key == state) {
            let found = mean(state, culture);
            assert!(found > at_least, "{culture} in {state}: {found}");
        }
    }
    // The Western Desert people are one across three states and territories, the Polynesian
    // outliers live in four countries, the Wallisians in two, the Māori in two, the Banabans in
    // Kiribati and Fiji, and the Kiribati in Nauru.
    for (state, culture) in [
        ("aus_south_australia", "anangu"),
        ("aus_northern_territory", "anangu"),
        ("aus_western_australia", "anangu"),
        ("slb_rennell_and_bellona", "polynesian_outlier_peoples"),
        ("vut_tafea", "polynesian_outlier_peoples"),
        ("fsm_pohnpei", "polynesian_outlier_peoples"),
        ("wlf_uvea", "wallisian"),
        ("ncl_sud", "wallisian"),
        ("nzl_northland", "maori"),
        ("aus_queensland", "maori"),
        ("fji_northern", "banaban"),
        ("nru_yaren", "i_kiribati"),
        ("png_north_solomons", "bougainvillean"),
        ("slb_western", "i_kiribati"),
    ] {
        assert!(mean(state, culture) > 0.003, "{culture} in {state}");
    }
    // Australia is not one people: its cities are as mixed as any.
    assert!(mean("aus_victoria", "australian") < 0.7);
    assert!(mean("nzl_auckland", "new_zealander") < 0.6);
}

#[test]
fn the_cities_of_the_pacific_hold_the_peoples_they_are_known_for() {
    let hierarchy = hierarchy();
    let table = moc_map::CultureTable::load(&map_directory(), &hierarchy);
    let share_in = |name: &str, culture: &str| {
        table
            .of(province_named(&hierarchy, name).id, 2016)
            .iter()
            .find(|share| share.culture == culture)
            .map_or(0.0, |share| share.share)
    };
    for (name, culture, at_least) in [
        ("Sydney (New South Wales)", "australian", 0.3),
        ("Sydney (New South Wales)", "chinese_australian", 0.07),
        ("Melbourne (Victoria)", "greek_australian", 0.03),
        ("Melbourne (Victoria)", "italian_australian", 0.03),
        ("Brisbane", "maori", 0.02),
        ("Perth (Western Australia)", "english", 0.08),
        ("Perth (Western Australia)", "indian_australian", 0.04),
        ("Adelaide", "german_australian", 0.01),
        ("Darwin", "filipino_australian", 0.04),
        ("Auckland", "samoan", 0.06),
        ("Auckland", "indian_australian", 0.07),
        ("Auckland", "chinese_australian", 0.08),
        ("Wellington", "new_zealander", 0.5),
        ("Port Moresby", "motu", 0.1),
        ("Port Moresby", "highland_peoples", 0.1),
        ("Lae", "north_coast_peoples", 0.25),
        ("Suva", "itaukei", 0.4),
        ("Suva", "indo_fijian", 0.25),
        ("Honiara", "malaitan", 0.3),
        ("Nouméa", "caldoche", 0.25),
        ("Nouméa", "kanak", 0.15),
        ("Nouméa", "wallisian", 0.08),
        ("Papeete", "tahitian", 0.45),
        ("Papeete", "demi", 0.12),
        ("Port Vila", "ni_vanuatu", 0.7),
        ("Nuku'alofa", "tongan", 0.9),
        ("Pago Pago", "samoan", 0.8),
        ("Agana", "chamoru", 0.28),
        ("Agana", "tagalog", 0.2),
    ] {
        let found = share_in(name, culture);
        assert!(found > at_least, "{culture} in {name}: {found}");
    }
}

#[test]
fn australia_and_the_pacific_speak_what_they_should() {
    let hierarchy = hierarchy();
    let leader = |name: &str| -> String {
        language_mix(&hierarchy, province_named(&hierarchy, name).id)[0]
            .0
            .clone()
    };
    let speaks = |name: &str, language: &str| -> f32 {
        language_share(
            &language_mix(&hierarchy, province_named(&hierarchy, name).id),
            language,
        )
    };
    assert_eq!(leader("Sydney (New South Wales)"), "english");
    assert_eq!(leader("Auckland"), "english");
    assert_eq!(leader("Port Moresby"), "tok_pisin");
    assert_eq!(leader("Nouméa"), "french");
    assert_eq!(leader("Nuku'alofa"), "tongan");
    assert!(speaks("Sydney (New South Wales)", "chinese") > 0.02);
    assert!(speaks("Auckland", "samoan") > 0.02);
    assert!(speaks("Suva", "fiji_hindi") > 0.1);
    assert!(speaks("Suva", "fijian") > 0.2);
    assert!(speaks("Papeete", "french") > 0.05);
}

const ISLAND_SOUTHEAST_ASIA: &[&str] = &["IDN", "PHL", "MYS", "SGP", "BRN", "TLS"];
const SEA_NEW_PEOPLES: &[&str] = &[
    "chinese_indonesian",
    "chinese_malaysian",
    "chinese_singaporean",
    "chinese_filipino",
    "indian_malaysian",
    "peranakan",
    "kristang",
    "arab_indonesian",
    "cebuano",
    "hiligaynon",
    "waray",
    "kinaray_a",
];
const SEA_PEOPLES: &[&str] = &[
    "acehnese",
    "aeta",
    "alas",
    "alor",
    "ambonese",
    "amungme",
    "aneuk_jamee",
    "arfak",
    "aru_islanders",
    "asmat",
    "ati",
    "atoni",
    "b_laan",
    "bago",
    "bagobo",
    "bakumpai",
    "balinese",
    "banggai",
    "banjar",
    "bantenese",
    "batak_peoples",
    "bawean",
    "benuaq",
    "betawi",
    "biak",
    "bidayuh",
    "bikol",
    "bimanese",
    "bontoc",
    "bugis",
    "bugkalot",
    "bukidnon",
    "bunak",
    "buol",
    "buru",
    "butonese",
    "cagayanen",
    "cirebonese",
    "dani",
    "daya",
    "enim",
    "fataluku",
    "gaddang",
    "galela",
    "galoli",
    "gayo",
    "gorontalo",
    "higaonon",
    "ibaloi",
    "iban",
    "ibanag",
    "idalaka",
    "ifugao",
    "ilocano",
    "iranun",
    "isnag",
    "itawes",
    "itneg",
    "ivatan",
    "kadazan_dusun",
    "kaili",
    "kalagan",
    "kalanguya",
    "kalinga",
    "kamoro",
    "kanayatn",
    "kankanaey",
    "kapampangan",
    "kayan",
    "kedayan",
    "kei",
    "kemak",
    "kenyah",
    "kerinci",
    "komering",
    "kutai",
    "lamaholot",
    "lampung",
    "lembak",
    "lio",
    "luwu",
    "ma_anyan",
    "madurese",
    "maguindanao",
    "makalero",
    "makasae",
    "makassarese",
    "makian",
    "malay",
    "mamanwa",
    "mamasa",
    "mambai",
    "mamuju",
    "mandar",
    "mandaya",
    "manggarai",
    "mangyan",
    "manobo",
    "mansaka",
    "maranao",
    "marind",
    "massenrempulu",
    "maybrat",
    "mee",
    "melanau",
    "mentawai",
    "midiki",
    "minahasa",
    "minangkabau",
    "moi",
    "mongondow",
    "moni",
    "moronene",
    "muna",
    "murut",
    "muyu",
    "naueti",
    "ngada",
    "ngaju",
    "ngalum",
    "nias",
    "ogan",
    "orang_asli",
    "ot_danum",
    "palaw_an",
    "palembang",
    "pamona",
    "panay_bukidnon",
    "pangasinan",
    "paser",
    "punan_and_penan",
    "rambang",
    "rawas",
    "rejang",
    "rotenese",
    "saluan",
    "sama_bajau",
    "sambal",
    "sangirese",
    "saparua",
    "sasak",
    "savunese",
    "selayar",
    "sentani",
    "seram_islanders",
    "simeulue",
    "singkil",
    "subanen",
    "sula",
    "sumbanese",
    "sumbawan",
    "sundanese",
    "t_boli",
    "tagalog",
    "tagbanwa",
    "talaandig",
    "talaud",
    "tanimbarese",
    "tausug",
    "teduray",
    "tehit",
    "ternatean",
    "tetum",
    "tidorese",
    "tidung",
    "tobelo",
    "tokodede",
    "tolaki",
    "tomini",
    "toraja",
    "visayan",
    "waima_a",
    "wandamen",
    "waropen",
    "yakan",
    "yali",
    "yapen",
    "zamboangueno",
];

#[test]
fn island_southeast_asia_has_every_people_on_the_map() {
    let hierarchy = hierarchy();
    let table = moc_map::CultureTable::load(&map_directory(), &hierarchy);
    let provinces: Vec<_> = provinces_of_countries(&hierarchy, ISLAND_SOUTHEAST_ASIA)
        .into_iter()
        .filter(|&id| !table.of(id, 2016).is_empty())
        .collect();
    // 777 provinces of Indonesia, the Philippines, Malaysia, Singapore, Brunei and East Timor.
    assert!(provinces.len() > 770, "{} provinces", provinces.len());
    let mut best = std::collections::HashMap::<&str, f32>::new();
    for &id in &provinces {
        let shares = table.of(id, 2016);
        let total: f32 = shares.iter().map(|share| share.share).sum();
        assert!(
            (total - 1.0).abs() < 0.01,
            "{}: {total}",
            hierarchy.province(id).unwrap().name
        );
        for people in SEA_NEW_PEOPLES.iter().chain(SEA_PEOPLES) {
            let share = shares
                .iter()
                .find(|share| share.culture == *people)
                .map_or(0.0, |share| share.share);
            let slot = best.entry(*people).or_insert(0.0);
            *slot = slot.max(share);
        }
    }
    for people in SEA_NEW_PEOPLES.iter().chain(SEA_PEOPLES) {
        assert!(
            best[people] > 0.005,
            "{people} is nowhere on the map: {}",
            best[people]
        );
    }
}

#[test]
fn the_peoples_of_island_southeast_asia_are_homelands_and_not_borders() {
    let hierarchy = hierarchy();
    let table = moc_map::CultureTable::load(&map_directory(), &hierarchy);
    let mean = |state: &str, culture: &str| mean_share(&hierarchy, &table, state, 2016, culture);
    for (state, culture, at_least) in [
        ("idn_jawa_barat", "sundanese", 0.48),
        ("idn_jawa_tengah", "javanese", 0.57),
        ("idn_jawa_timur", "madurese", 0.14),
        ("idn_banten", "bantenese", 0.30),
        ("idn_bali", "balinese", 0.56),
        ("idn_nusa_tenggara_barat", "sasak", 0.36),
        ("idn_aceh", "acehnese", 0.43),
        ("idn_sumatera_barat", "minangkabau", 0.48),
        ("idn_sumatera_utara", "batak_peoples", 0.31),
        ("idn_sumatera_selatan", "palembang", 0.17),
        ("idn_lampung", "javanese", 0.35),
        ("idn_riau", "malay", 0.31),
        ("idn_kalimantan_selatan", "banjar", 0.50),
        ("idn_kalimantan_tengah", "ngaju", 0.15),
        ("idn_kalimantan_barat", "malay", 0.22),
        ("idn_kalimantan_barat", "chinese_indonesian", 0.07),
        ("idn_sulawesi_selatan", "bugis", 0.25),
        ("idn_sulawesi_selatan", "toraja", 0.07),
        ("idn_sulawesi_utara", "minahasa", 0.25),
        ("idn_sulawesi_tengah", "kaili", 0.16),
        ("idn_gorontalo", "gorontalo", 0.54),
        ("idn_sulawesi_tenggara", "butonese", 0.20),
        ("idn_maluku_utara", "tobelo", 0.13),
        ("idn_nusa_tenggara_timur", "atoni", 0.10),
        ("idn_nusa_tenggara_timur", "sumbanese", 0.08),
        ("idn_papua", "dani", 0.12),
        ("idn_papua", "asmat", 0.04),
        ("idn_papua_barat", "arfak", 0.10),
        ("idn_papua", "mee", 0.09),
        ("phl_cebu", "cebuano", 0.43),
        ("phl_ilocos_norte", "ilocano", 0.35),
        ("phl_pampanga", "kapampangan", 0.52),
        ("phl_pangasinan", "pangasinan", 0.55),
        ("phl_iloilo", "hiligaynon", 0.55),
        ("phl_antique", "kinaray_a", 0.07),
        ("phl_albay", "bikol", 0.63),
        ("phl_leyte", "waray", 0.36),
        ("phl_samar", "waray", 0.55),
        ("phl_lanao_del_sur", "maranao", 0.29),
        ("phl_maguindanao", "maguindanao", 0.39),
        ("phl_sulu", "tausug", 0.36),
        ("phl_tawi_tawi", "sama_bajau", 0.55),
        ("phl_basilan", "yakan", 0.29),
        ("phl_ifugao", "ifugao", 0.24),
        ("phl_batanes", "ivatan", 0.61),
        ("phl_kalinga", "kalinga", 0.25),
        ("phl_batangas", "tagalog", 0.45),
        ("phl_bohol", "cebuano", 0.50),
        ("mys_kelantan", "malay", 0.64),
        ("mys_sarawak", "iban", 0.20),
        ("mys_sabah", "kadazan_dusun", 0.21),
        ("mys_pulau_pinang", "chinese_malaysian", 0.29),
        ("mys_negeri_sembilan", "minangkabau", 0.07),
        ("mys_melaka", "peranakan", 0.02),
        ("mys_johor", "chinese_malaysian", 0.21),
        ("brn_belait", "kedayan", 0.06),
        ("tls_lautem", "fataluku", 0.35),
        ("tls_baucau", "makasae", 0.34),
        ("tls_bobonaro", "kemak", 0.17),
    ] {
        if hierarchy.states().iter().any(|s| s.key == state) {
            let found = mean(state, culture);
            assert!(found > at_least, "{culture} in {state}: {found}");
        }
    }
    // The Malays live in five countries, the Iban in three, the Tausug and the Sama between the
    // Philippines and Sabah, the Tetum and Bunak on both halves of Timor, the Kenyah and Kayan on both
    // sides of Borneo's borders, and the Javanese across the whole archipelago.
    for (state, culture) in [
        ("idn_riau", "malay"),
        ("mys_johor", "malay"),
        ("brn_belait", "malay"),
        ("sgp_central_singapore", "malay"),
        ("mys_sarawak", "iban"),
        ("idn_kalimantan_barat", "iban"),
        ("phl_sulu", "tausug"),
        ("mys_sabah", "tausug"),
        ("phl_tawi_tawi", "sama_bajau"),
        ("mys_sabah", "sama_bajau"),
        ("tls_cova_lima", "tetum"),
        ("idn_nusa_tenggara_timur", "tetum"),
        ("tls_bobonaro", "bunak"),
        ("idn_nusa_tenggara_timur", "bunak"),
        ("idn_kalimantan_timur", "kenyah"),
        ("mys_sarawak", "kenyah"),
        ("idn_lampung", "javanese"),
        ("idn_kalimantan_timur", "javanese"),
        ("idn_papua", "javanese"),
        ("mys_selangor", "javanese"),
        ("mys_selangor", "minangkabau"),
        ("idn_sumatera_barat", "minangkabau"),
    ] {
        assert!(mean(state, culture) > 0.004, "{culture} in {state}");
    }
    // The Chinese of the region are the merchants of its cities.
    assert!(
        mean("mys_pulau_pinang", "chinese_malaysian") > mean("mys_kelantan", "chinese_malaysian")
    );
    assert!(
        mean("idn_kepulauan_riau", "chinese_indonesian")
            > mean("idn_jawa_tengah", "chinese_indonesian")
    );
}

#[test]
fn the_cities_of_island_southeast_asia_hold_the_peoples_they_are_known_for() {
    let hierarchy = hierarchy();
    let table = moc_map::CultureTable::load(&map_directory(), &hierarchy);
    let share_in = |name: &str, culture: &str| {
        table
            .of(province_named(&hierarchy, name).id, 2016)
            .iter()
            .find(|share| share.culture == culture)
            .map_or(0.0, |share| share.share)
    };
    for (name, culture, at_least) in [
        ("Jakarta", "betawi", 0.2),
        ("Jakarta", "javanese", 0.25),
        ("Jakarta", "sundanese", 0.1),
        ("Jakarta", "chinese_indonesian", 0.05),
        ("Surabaya", "madurese", 0.1),
        ("Medan", "batak_peoples", 0.18),
        ("Medan", "chinese_indonesian", 0.08),
        ("Makassar", "makassarese", 0.3),
        ("Manado", "minahasa", 0.3),
        ("Denpasar", "balinese", 0.6),
        ("Palembang", "palembang", 0.3),
        ("Jayapura", "sentani", 0.05),
        ("Manila", "tagalog", 0.3),
        ("Manila", "cebuano", 0.06),
        ("Manila", "ilocano", 0.04),
        ("Cebu", "cebuano", 0.7),
        ("Baguio", "kankanaey", 0.15),
        ("Baguio", "ilocano", 0.2),
        ("Iloilo", "hiligaynon", 0.6),
        ("Cotabato", "maguindanao", 0.4),
        ("Kuala Lumpur", "chinese_malaysian", 0.25),
        ("Kuala Lumpur", "indian_malaysian", 0.08),
        ("George Town (Pulau Pinang)", "chinese_malaysian", 0.35),
        ("Kuching", "iban", 0.08),
        ("Kota Kinabalu", "kadazan_dusun", 0.15),
        ("Singapore", "chinese_singaporean", 0.6),
        ("Singapore", "indian_malaysian", 0.06),
        ("Bandar Seri Begawan", "malay", 0.5),
        ("Dili", "tetum", 0.3),
        ("Dili", "mambai", 0.08),
    ] {
        let found = share_in(name, culture);
        assert!(found > at_least, "{culture} in {name}: {found}");
    }
}

#[test]
fn island_southeast_asia_speaks_what_it_should() {
    let hierarchy = hierarchy();
    let leader = |name: &str| -> String {
        language_mix(&hierarchy, province_named(&hierarchy, name).id)[0]
            .0
            .clone()
    };
    let speaks = |name: &str, language: &str| -> f32 {
        language_share(
            &language_mix(&hierarchy, province_named(&hierarchy, name).id),
            language,
        )
    };
    assert_eq!(leader("Manila"), "tagalog");
    assert_eq!(leader("Cebu"), "cebuano");
    assert_eq!(leader("Singapore"), "english");
    assert_eq!(leader("Dili"), "tetum");
    assert!(speaks("Jakarta", "indonesian") > 0.15);
    assert!(speaks("Surabaya", "javanese") > 0.3);
    assert!(speaks("Manila", "tagalog") > 0.3);
    assert!(speaks("Kuala Lumpur", "malay") > 0.3);
    assert!(speaks("Kuala Lumpur", "tamil") > 0.04);
    assert!(speaks("Medan", "indonesian") > 0.2);
}

// ---------------------------------------------------------------- South Asia

const SOUTH_ASIA: &[&str] = &["IND", "PAK", "BGD", "NPL", "BTN", "LKA", "MDV"];
const SOUTH_ASIA_NEW_PEOPLES: &[&str] = &[
    "sikh_punjabi",
    "sylheti",
    "chittagonian",
    "anglo_indian",
    "sri_lankan_tamil",
    "hill_country_tamil",
    "burgher",
    "kandyan_sinhalese",
];
const SOUTH_ASIA_PEOPLES: &[&str] = &[
    "adi",
    "agariya",
    "andamanese",
    "andh",
    "angika",
    "apatani",
    "assamese",
    "asur",
    "awadhi",
    "badaga",
    "bagata",
    "bagheli",
    "baiga",
    "bajjika",
    "balti",
    "banjara",
    "baram",
    "bathudi",
    "bedia",
    "bengali",
    "bhaina",
    "bharatha",
    "bharia",
    "bhatra",
    "bhil",
    "bhojpuri",
    "bhot",
    "bhuiyan",
    "bhujel",
    "bhumia",
    "bhumij",
    "bhutia",
    "binjhwar",
    "birhor",
    "bishnupriya_manipuri",
    "bodo",
    "bonda",
    "bote",
    "braj",
    "bru_reang",
    "buksa",
    "bumthap",
    "bundeli",
    "burusho",
    "byasi",
    "chakma",
    "chaudhri",
    "chenchu",
    "chepang",
    "chero",
    "chhantyal",
    "chhattisgarhi",
    "chik_baraik",
    "dal",
    "damor",
    "danuwar",
    "darai",
    "deori",
    "dhanka",
    "dhanwar",
    "dhimal",
    "dhivehi",
    "dhodia",
    "dimasa",
    "dogra",
    "dura",
    "gadaba",
    "gaddi",
    "galo",
    "gamit",
    "gangai",
    "gangte",
    "garhwali",
    "garo",
    "gawda",
    "gond",
    "gujarati",
    "gujjar",
    "gurung",
    "hajong",
    "halba",
    "halpati",
    "haryanvi",
    "hasalaru",
    "himachali",
    "hindi",
    "hindko",
    "hmar",
    "ho",
    "holva",
    "hyolmo",
    "irula",
    "jamatia",
    "jatapu",
    "jaunsari",
    "jirel",
    "juang",
    "kalasha",
    "kamar",
    "kammara",
    "kanikkar",
    "kannadiga",
    "karbi",
    "karmali",
    "kashmiri",
    "katkari",
    "kattunayakan",
    "kawar",
    "khandeshi",
    "kharia",
    "kharwar",
    "khasi",
    "kheng",
    "kho",
    "khortha",
    "kinnaura",
    "kisan",
    "koch",
    "koda",
    "kodava",
    "kohistani",
    "kokna",
    "kol",
    "kolam",
    "kolhi",
    "koli_dhor",
    "konda_dora",
    "konda_reddi",
    "kondh",
    "konkani",
    "korku",
    "korwa",
    "kotia",
    "kotwalia",
    "koya",
    "kuki",
    "kumal",
    "kumaoni",
    "kunbi",
    "kurichiya",
    "kurmali",
    "kurukh",
    "kurumba_nilgiris",
    "kutchi",
    "ladakhi",
    "lahauli",
    "lepcha",
    "lhoba",
    "lodha",
    "lodhi",
    "lohra",
    "magahi",
    "magar",
    "mahadev_koli",
    "mahali",
    "maithili",
    "majhi_central_india",
    "majhi_nepal_and_bihar",
    "majhwar",
    "mal_paharia",
    "malai_arayan",
    "malayali",
    "malayali_gounder",
    "malvi",
    "mara",
    "marathi",
    "matya",
    "mavilan",
    "meda",
    "meena",
    "meitei",
    "mewati",
    "mishmi",
    "mising",
    "mizo",
    "monpa",
    "mru",
    "mukha_dhora",
    "munda",
    "muthuvan",
    "naga",
    "nagpuri",
    "naikda",
    "nepali",
    "newar",
    "ngalop",
    "nicobarese",
    "nimadi",
    "nocte",
    "nyishi",
    "odia",
    "omanatya",
    "padhar",
    "pahari_pothwari",
    "paite",
    "panchpargania",
    "panika",
    "paniya",
    "pao",
    "pardhan",
    "pardhi",
    "parhaiya",
    "paroja",
    "powari",
    "punjabi",
    "purigpa",
    "rabha",
    "rai",
    "rajasthani",
    "rajbanshi",
    "raji",
    "rakhine_and_marma",
    "rathwa",
    "rohingya",
    "sahariya",
    "santal",
    "saraiki",
    "saur",
    "saurashtra",
    "sauria_paharia",
    "sharchop",
    "sherpa",
    "shina",
    "sindhi",
    "sinhalese",
    "soliga",
    "sonowal_kachari",
    "sora",
    "sounti",
    "sri_lankan_chetty",
    "sri_lankan_moor",
    "sunuwar",
    "surgujia",
    "surjapuri",
    "tagin",
    "tajpuriya",
    "tamang",
    "tamil",
    "tanchangya",
    "tangsa",
    "telugu",
    "thadou",
    "thakali",
    "thakar",
    "thami",
    "tharu",
    "tiwa",
    "toda",
    "tripuri",
    "tulu",
    "turi",
    "urdu_speaking",
    "vaiphei",
    "valmiki",
    "vedda",
    "velip",
    "wancho",
    "warli",
    "yakkha",
    "yakthung",
    "yanadi",
    "yerava",
    "yerukula",
    "zou",
];

#[test]
fn south_asia_has_every_people_on_the_map() {
    let hierarchy = hierarchy();
    let table = moc_map::CultureTable::load(&map_directory(), &hierarchy);
    let provinces: Vec<_> = provinces_of_countries(&hierarchy, SOUTH_ASIA)
        .into_iter()
        .filter(|&id| !table.of(id, 2016).is_empty())
        .collect();
    // 692 provinces of India, Pakistan, Bangladesh, Nepal, Bhutan, Sri Lanka and the Maldives.
    assert!(provinces.len() > 680, "{} provinces", provinces.len());
    let mut best = std::collections::HashMap::<&str, f32>::new();
    for &id in &provinces {
        let shares = table.of(id, 2016);
        let total: f32 = shares.iter().map(|share| share.share).sum();
        assert!(
            (total - 1.0).abs() < 0.01,
            "{}: {total}",
            hierarchy.province(id).unwrap().name
        );
        for people in SOUTH_ASIA_NEW_PEOPLES.iter().chain(SOUTH_ASIA_PEOPLES) {
            let share = shares
                .iter()
                .find(|share| share.culture == *people)
                .map_or(0.0, |share| share.share);
            let slot = best.entry(*people).or_insert(0.0);
            *slot = slot.max(share);
        }
    }
    for people in SOUTH_ASIA_NEW_PEOPLES.iter().chain(SOUTH_ASIA_PEOPLES) {
        assert!(
            best[people] > 0.005,
            "{people} is nowhere on the map: {}",
            best[people]
        );
    }
}

#[test]
fn the_peoples_of_south_asia_are_homelands_and_not_borders() {
    let hierarchy = hierarchy();
    let table = moc_map::CultureTable::load(&map_directory(), &hierarchy);
    let mean = |state: &str, culture: &str| mean_share(&hierarchy, &table, state, 2016, culture);
    for (state, culture, at_least) in [
        ("pak_punjab", "punjabi", 0.30),
        ("pak_punjab", "saraiki", 0.19),
        ("pak_sind", "sindhi", 0.39),
        ("pak_baluchistan", "baloch", 0.29),
        ("pak_baluchistan", "brahui", 0.08),
        ("pak_baluchistan", "pashtun", 0.25),
        ("pak_k_p", "pashtun", 0.35),
        ("pak_northern_areas", "shina", 0.20),
        ("pak_northern_areas", "balti", 0.21),
        ("pak_azad_kashmir", "pahari_pothwari", 0.16),
        ("ind_jammu_and_kashmir", "kashmiri", 0.36),
        ("ind_jammu_and_kashmir", "dogra", 0.13),
        ("ind_ladakh", "ladakhi", 0.27),
        ("ind_himachal_pradesh", "himachali", 0.35),
        ("ind_punjab", "sikh_punjabi", 0.34),
        ("ind_haryana", "haryanvi", 0.32),
        ("ind_uttarakhand", "garhwali", 0.19),
        ("ind_uttarakhand", "kumaoni", 0.15),
        ("ind_uttar_pradesh", "hindi", 0.12),
        ("ind_uttar_pradesh", "awadhi", 0.08),
        ("ind_uttar_pradesh", "bhojpuri", 0.11),
        ("ind_bihar", "maithili", 0.07),
        ("ind_bihar", "magahi", 0.07),
        ("ind_bihar", "bhojpuri", 0.13),
        ("ind_jharkhand", "santal", 0.07),
        ("ind_jharkhand", "ho", 0.03),
        ("ind_chhattisgarh", "chhattisgarhi", 0.33),
        ("ind_chhattisgarh", "gond", 0.07),
        ("ind_madhya_pradesh", "malvi", 0.08),
        ("ind_madhya_pradesh", "bundeli", 0.10),
        ("ind_madhya_pradesh", "bagheli", 0.06),
        ("ind_rajasthan", "rajasthani", 0.42),
        ("ind_rajasthan", "meena", 0.03),
        ("ind_rajasthan", "bhil", 0.03),
        ("ind_gujarat", "gujarati", 0.46),
        ("ind_gujarat", "kutchi", 0.06),
        ("ind_maharashtra", "marathi", 0.37),
        ("ind_maharashtra", "warli", 0.01),
        ("ind_goa", "konkani", 0.44),
        ("ind_karnataka", "kannadiga", 0.39),
        ("ind_karnataka", "tulu", 0.03),
        ("ind_kerala", "malayali", 0.51),
        ("ind_tamil_nadu", "tamil", 0.47),
        ("ind_andhra_pradesh", "telugu", 0.46),
        ("ind_telangana", "telugu", 0.49),
        ("ind_odisha", "odia", 0.43),
        ("ind_odisha", "kondh", 0.02),
        ("ind_west_bengal", "bengali", 0.38),
        ("ind_west_bengal", "santal", 0.04),
        ("ind_assam", "assamese", 0.24),
        ("ind_assam", "bodo", 0.03),
        ("ind_assam", "mising", 0.02),
        ("ind_arunachal_pradesh", "nyishi", 0.11),
        ("ind_arunachal_pradesh", "adi", 0.10),
        ("ind_nagaland", "naga", 0.57),
        ("ind_manipur", "meitei", 0.36),
        ("ind_mizoram", "mizo", 0.49),
        ("ind_meghalaya", "khasi", 0.26),
        ("ind_meghalaya", "garo", 0.04),
        ("ind_tripura", "tripuri", 0.06),
        ("ind_sikkim", "bhutia", 0.08),
        ("ind_sikkim", "lepcha", 0.05),
        ("ind_lakshadweep", "dhivehi", 0.08),
        ("ind_andaman_and_nicobar", "nicobarese", 0.15),
        ("bgd_dhaka", "bengali", 0.61),
        ("bgd_chittagong", "chittagonian", 0.33),
        ("bgd_chittagong", "chakma", 0.06),
        ("bgd_sylhet", "sylheti", 0.40),
        ("bgd_rangpur", "rajbanshi", 0.28),
        ("npl_bagmati", "newar", 0.24),
        ("npl_bagmati", "tamang", 0.09),
        ("npl_gandaki", "gurung", 0.15),
        ("npl_dhawalagiri", "magar", 0.21),
        ("npl_sagarmatha", "sherpa", 0.02),
        ("npl_sagarmatha", "rai", 0.12),
        ("npl_mechi", "yakthung", 0.13),
        ("npl_janakpur", "maithili", 0.21),
        ("npl_lumbini", "tharu", 0.10),
        ("npl_karnali", "nepali", 0.64),
        ("btn_thimphu", "ngalop", 0.47),
        ("btn_tashigang", "sharchop", 0.61),
        ("btn_bumthang", "bumthap", 0.38),
        ("btn_shemgang", "kheng", 0.25),
        ("lka_kilin_chchi", "sri_lankan_tamil", 0.54),
        ("lka_mahanuvara", "kandyan_sinhalese", 0.44),
        ("lka_nuvara_liya", "hill_country_tamil", 0.16),
        ("lka_ampara", "sri_lankan_moor", 0.20),
        ("lka_galla", "sinhalese", 0.62),
        ("mdv_male", "dhivehi", 0.68),
        ("lka_ma_akalapuva", "sri_lankan_tamil", 0.30),
    ] {
        if hierarchy.states().iter().any(|s| s.key == state) {
            let found = mean(state, culture);
            assert!(found > at_least, "{culture} in {state}: {found}");
        }
    }
    // The Punjabis live in two countries and the Sindhis in two; the Bengalis, Kashmiris, Nepalis, Maithils, Bhojpuris, Tharu,
    // Rajbanshi, Chakma, Khasi and Sylhetis are all cut by borders, and the Santal by three.
    for (state, culture) in [
        ("pak_punjab", "punjabi"),
        ("ind_punjab", "punjabi"),
        ("ind_haryana", "punjabi"),
        ("pak_sind", "sindhi"),
        ("ind_gujarat", "sindhi"),
        ("pak_azad_kashmir", "kashmiri"),
        ("ind_jammu_and_kashmir", "kashmiri"),
        ("pak_sind", "pashtun"),
        ("pak_punjab", "pashtun"),
        ("ind_sikkim", "nepali"),
        ("btn_samchi", "nepali"),
        ("npl_karnali", "nepali"),
        ("ind_west_bengal", "nepali"),
        ("ind_bihar", "maithili"),
        ("npl_janakpur", "maithili"),
        ("ind_bihar", "bhojpuri"),
        ("npl_lumbini", "bhojpuri"),
        ("ind_uttar_pradesh", "tharu"),
        ("npl_lumbini", "tharu"),
        ("ind_west_bengal", "rajbanshi"),
        ("bgd_rangpur", "rajbanshi"),
        ("npl_mechi", "rajbanshi"),
        ("ind_tripura", "chakma"),
        ("ind_mizoram", "chakma"),
        ("bgd_chittagong", "chakma"),
        ("bgd_sylhet", "khasi"),
        ("ind_meghalaya", "khasi"),
        ("ind_assam", "sylheti"),
        ("bgd_sylhet", "sylheti"),
        ("ind_west_bengal", "bengali"),
        ("bgd_khulna", "bengali"),
        ("ind_tripura", "bengali"),
        ("pak_baluchistan", "hazara"),
        ("ind_ladakh", "balti"),
        ("pak_northern_areas", "balti"),
        ("ind_uttar_pradesh", "urdu_speaking"),
        ("pak_sind", "urdu_speaking"),
        ("ind_assam", "nepali"),
        ("ind_assam", "bengali"),
        ("ind_jharkhand", "santal"),
        ("bgd_rajshahi", "santal"),
        ("ind_odisha", "santal"),
        ("ind_arunachal_pradesh", "monpa"),
        ("btn_tashi_yangtse", "monpa"),
        ("npl_sagarmatha", "tharu"),
        ("ind_uttarakhand", "tharu"),
        ("ind_bihar", "tharu"),
        ("ind_bihar", "santal"),
        ("ind_rajasthan", "sindhi"),
        ("ind_himachal_pradesh", "gaddi"),
    ] {
        if hierarchy.states().iter().any(|s| s.key == state) {
            assert!(mean(state, culture) > 0.004, "{culture} in {state}");
        }
    }
    // The Indus is Punjabi and Sindhi, the Ganges Hindi and Bengali.
    assert!(mean("pak_punjab", "punjabi") > mean("pak_sind", "punjabi"));
    assert!(mean("ind_punjab", "sikh_punjabi") > mean("pak_punjab", "sikh_punjabi"));
    assert!(mean("ind_bihar", "maithili") > mean("ind_uttar_pradesh", "maithili"));
}

#[test]
fn the_cities_of_south_asia_hold_the_peoples_they_are_known_for() {
    let hierarchy = hierarchy();
    let table = moc_map::CultureTable::load(&map_directory(), &hierarchy);
    let share_in = |name: &str, culture: &str| {
        table
            .of(province_named(&hierarchy, name).id, 2016)
            .iter()
            .find(|share| share.culture == culture)
            .map_or(0.0, |share| share.share)
    };
    for (name, culture, at_least) in [
        ("Delhi", "hindi", 0.22),
        ("Delhi", "bhojpuri", 0.08),
        ("Delhi", "punjabi", 0.07),
        ("Mumbai", "marathi", 0.24),
        ("Mumbai", "gujarati", 0.10),
        ("Mumbai", "urdu_speaking", 0.08),
        ("Kolkata", "bengali", 0.45),
        ("Kolkata", "hindi", 0.11),
        ("Chennai", "tamil", 0.48),
        ("Chennai", "telugu", 0.09),
        ("Bengaluru", "kannadiga", 0.31),
        ("Bengaluru", "tamil", 0.09),
        ("Bengaluru", "telugu", 0.08),
        ("Hyderabad (Telangana)", "urdu_speaking", 0.22),
        ("Karachi", "urdu_speaking", 0.31),
        ("Karachi", "pashtun", 0.09),
        ("Karachi", "sindhi", 0.06),
        ("Lahore", "punjabi", 0.58),
        ("Islamabad", "pahari_pothwari", 0.13),
        ("Peshawar", "hindko", 0.15),
        ("Quetta", "hazara", 0.08),
        ("Quetta", "brahui", 0.13),
        ("Dhaka", "bengali", 0.64),
        ("Chattogram", "chittagonian", 0.44),
        ("Sylhet", "sylheti", 0.57),
        ("Kathmandu", "newar", 0.24),
        ("Kathmandu", "tamang", 0.09),
        ("Pokhara", "gurung", 0.19),
        ("Colombo", "sri_lankan_tamil", 0.15),
        ("Colombo", "sinhalese", 0.38),
        ("Colombo", "sri_lankan_moor", 0.10),
        ("Kandy", "kandyan_sinhalese", 0.44),
        ("Jaffna", "sri_lankan_tamil", 0.67),
        ("Srinagar", "kashmiri", 0.62),
        ("Jammu", "dogra", 0.41),
        ("Leh", "ladakhi", 0.41),
        ("Amritsar", "sikh_punjabi", 0.49),
        ("Imphal", "meitei", 0.36),
        ("Aizawl", "mizo", 0.49),
        ("Kohima", "naga", 0.57),
        ("Shillong", "khasi", 0.30),
        ("Gangtok", "nepali", 0.42),
        ("Itanagar", "nyishi", 0.25),
        ("Thimphu", "ngalop", 0.47),
        ("Panaji", "konkani", 0.44),
        ("Lucknow", "awadhi", 0.28),
        ("Lucknow", "urdu_speaking", 0.19),
        ("Varanasi", "bhojpuri", 0.44),
        ("Patna", "magahi", 0.22),
        ("Jaipur", "rajasthani", 0.51),
        ("Ahmedabad", "gujarati", 0.57),
        ("Pune", "marathi", 0.45),
        ("Kochi", "malayali", 0.63),
        ("Madurai", "tamil", 0.57),
        ("Ludhiana", "sikh_punjabi", 0.36),
        ("Guwahati", "assamese", 0.42),
        ("Ranchi", "nagpuri", 0.23),
        ("Agartala", "bengali", 0.55),
    ] {
        let found = share_in(name, culture);
        assert!(found > at_least, "{culture} in {name}: {found}");
    }
}

#[test]
fn south_asia_speaks_what_it_should() {
    let hierarchy = hierarchy();
    let leader = |name: &str| -> String {
        language_mix(&hierarchy, province_named(&hierarchy, name).id)[0]
            .0
            .clone()
    };
    let speaks = |name: &str, language: &str| -> f32 {
        language_share(
            &language_mix(&hierarchy, province_named(&hierarchy, name).id),
            language,
        )
    };
    assert_eq!(leader("Delhi"), "hindi");
    assert_eq!(leader("Mumbai"), "marathi");
    assert_eq!(leader("Kolkata"), "bengali");
    assert_eq!(leader("Chennai"), "tamil");
    assert_eq!(leader("Karachi"), "urdu");
    assert_eq!(leader("Lahore"), "punjabi");
    assert_eq!(leader("Dhaka"), "bengali");
    assert_eq!(leader("Kathmandu"), "newar");
    assert_eq!(leader("Colombo"), "sinhala");
    assert_eq!(leader("Jaffna"), "tamil");
    assert_eq!(leader("Peshawar"), "pashto");
    assert_eq!(leader("Srinagar"), "kashmiri");
    assert!(speaks("Delhi", "punjabi") > 0.05);
    assert!(speaks("Mumbai", "gujarati") > 0.08);
    assert!(speaks("Mumbai", "urdu") > 0.03);
    assert!(speaks("Kolkata", "hindi") > 0.1);
    assert!(speaks("Karachi", "pashto") > 0.08);
    assert!(speaks("Karachi", "sindhi") > 0.05);
    assert!(speaks("Hyderabad (Telangana)", "urdu") > 0.15);
    assert!(speaks("Hyderabad (Telangana)", "telugu") > 0.3);
    assert!(speaks("Bengaluru", "kannada") > 0.3);
    assert!(speaks("Bengaluru", "tamil") > 0.08);
    assert!(speaks("Colombo", "tamil") > 0.2);
    assert!(speaks("Gangtok", "nepali") > 0.5);
    assert!(speaks("Thimphu", "dzongkha") > 0.4);
    assert!(speaks("Quetta", "pashto") > 0.25);
    assert!(speaks("Lucknow", "urdu") > 0.15);
}

// ---------------------------------------------------------------- Mainland Southeast Asia

const MAINLAND_SOUTHEAST_ASIA: &[&str] = &["VNM", "LAO", "KHM", "THA", "MMR"];
const MAINLAND_SOUTHEAST_ASIA_NEW_PEOPLES: &[&str] = &[
    "chinese_thai",
    "chinese_vietnamese",
    "chinese_cambodian",
    "chinese_burmese",
    "indian_burmese",
    "akha",
    "tai_lue",
    "kokang",
];
const MAINLAND_SOUTHEAST_ASIA_PEOPLES: &[&str] = &[
    "alak",
    "bahnar",
    "bamar",
    "brao",
    "bru",
    "cham",
    "chin",
    "cho_ro",
    "chut",
    "co",
    "co_ho",
    "cong",
    "giay",
    "gie_trieng",
    "hani",
    "hmong_and_miao",
    "hre",
    "jarai",
    "kachin",
    "karen",
    "katang",
    "katu",
    "kayah",
    "khang",
    "khmer",
    "khmu",
    "kreung",
    "kriang",
    "kuy",
    "la_chi",
    "la_ha",
    "lahu",
    "lamet",
    "lao_and_isan",
    "laven",
    "lawa",
    "lisu",
    "ma",
    "mang",
    "mnong",
    "moken",
    "mon",
    "muong",
    "northern_thai",
    "nung",
    "oy",
    "pa_o",
    "pa_then",
    "pacoh",
    "phong",
    "phu_la",
    "phu_tai",
    "prai",
    "rade",
    "raglai",
    "san_chay",
    "san_diu",
    "shan",
    "sila",
    "southern_thai",
    "stieng",
    "ta_ang",
    "ta_oi",
    "tai_dam_tai_don_and_tai_daeng",
    "tai_khamti",
    "tai_khun",
    "tampuan",
    "tay",
    "thai",
    "tho",
    "viet",
    "wa",
    "xinh_mun",
    "xo_ang",
    "yao_mien",
];

#[test]
fn mainland_southeast_asia_has_every_people_on_the_map() {
    let hierarchy = hierarchy();
    let table = moc_map::CultureTable::load(&map_directory(), &hierarchy);
    let provinces: Vec<_> = provinces_of_countries(&hierarchy, MAINLAND_SOUTHEAST_ASIA)
        .into_iter()
        .filter(|&id| !table.of(id, 2016).is_empty())
        .collect();
    // 385 provinces of Vietnam, Laos, Cambodia, Thailand and Myanmar.
    assert!(provinces.len() > 380, "{} provinces", provinces.len());
    let mut best = std::collections::HashMap::<&str, f32>::new();
    for &id in &provinces {
        let shares = table.of(id, 2016);
        let total: f32 = shares.iter().map(|share| share.share).sum();
        assert!(
            (total - 1.0).abs() < 0.01,
            "{}: {total}",
            hierarchy.province(id).unwrap().name
        );
        for people in MAINLAND_SOUTHEAST_ASIA_NEW_PEOPLES
            .iter()
            .chain(MAINLAND_SOUTHEAST_ASIA_PEOPLES)
        {
            let share = shares
                .iter()
                .find(|share| share.culture == *people)
                .map_or(0.0, |share| share.share);
            let slot = best.entry(*people).or_insert(0.0);
            *slot = slot.max(share);
        }
    }
    for people in MAINLAND_SOUTHEAST_ASIA_NEW_PEOPLES
        .iter()
        .chain(MAINLAND_SOUTHEAST_ASIA_PEOPLES)
    {
        assert!(
            best[people] > 0.005,
            "{people} is nowhere on the map: {}",
            best[people]
        );
    }
}

#[test]
fn the_peoples_of_mainland_southeast_asia_are_homelands_and_not_borders() {
    let hierarchy = hierarchy();
    let table = moc_map::CultureTable::load(&map_directory(), &hierarchy);
    let mean = |state: &str, culture: &str| mean_share(&hierarchy, &table, state, 2016, culture);
    for (state, culture, at_least) in [
        ("vnm_cao_b_ng", "tay", 0.32),
        ("vnm_l_ng_s_n", "nung", 0.15),
        ("vnm_ha_giang", "hmong_and_miao", 0.24),
        ("vnm_son_la", "tai_dam_tai_don_and_tai_daeng", 0.33),
        ("vnm_hoa_binh", "muong", 0.29),
        ("vnm_lao_cai", "yao_mien", 0.08),
        ("vnm_kon_tum", "bahnar", 0.14),
        ("vnm_gia_lai", "jarai", 0.17),
        ("vnm_k_l_k", "rade", 0.12),
        ("vnm_lam_ng", "co_ho", 0.09),
        ("vnm_ninh_thu_n", "cham", 0.16),
        ("vnm_ninh_thu_n", "raglai", 0.14),
        ("vnm_soc_trang", "khmer", 0.18),
        ("vnm_tra_vinh", "khmer", 0.18),
        ("vnm_binh_ph_c", "stieng", 0.14),
        ("vnm_quang_nam", "katu", 0.004),
        ("vnm_qu_ng_ngai", "hre", 0.19),
        ("vnm_qu_ng_tr", "bru", 0.14),
        ("lao_xiangkhoang", "hmong_and_miao", 0.22),
        ("lao_louangphrabang", "khmu", 0.20),
        ("lao_savannakhet", "phu_tai", 0.06),
        ("lao_champasak", "lao_and_isan", 0.60),
        ("lao_saravan", "katang", 0.14),
        ("lao_phongsali", "akha", 0.12),
        ("khm_siemreab", "khmer", 0.64),
        ("khm_kampong_cham", "cham", 0.05),
        ("khm_mondol_kiri", "mnong", 0.32),
        ("khm_rotanokiri", "tampuan", 0.14),
        ("khm_preah_vihear", "kuy", 0.10),
        ("tha_chiang_mai", "northern_thai", 0.48),
        ("tha_khon_kaen", "lao_and_isan", 0.66),
        ("tha_nakhon_si_thammarat", "southern_thai", 0.61),
        ("tha_pattani", "malay", 0.56),
        ("tha_surin", "khmer", 0.24),
        ("tha_mae_hong_son", "karen", 0.19),
        ("tha_mae_hong_son", "shan", 0.02),
        ("tha_bangkok_metropolis", "chinese_thai", 0.09),
        ("tha_ubon_ratchathani", "lao_and_isan", 0.60),
        ("mmr_yangon", "bamar", 0.51),
        ("mmr_mandalay", "bamar", 0.50),
        ("mmr_shan", "shan", 0.29),
        ("mmr_kayin", "karen", 0.49),
        ("mmr_mon", "mon", 0.24),
        ("mmr_kachin", "kachin", 0.29),
        ("mmr_chin", "chin", 0.49),
        ("mmr_rakhine", "rakhine_and_marma", 0.38),
        ("mmr_rakhine", "rohingya", 0.13),
        ("mmr_kayah", "kayah", 0.37),
        ("mmr_shan", "pa_o", 0.04),
        ("mmr_shan", "wa", 0.03),
        ("mmr_shan", "ta_ang", 0.02),
        ("mmr_ayeyarwady", "karen", 0.12),
        ("mmr_sagaing", "naga", 0.07),
    ] {
        if hierarchy.states().iter().any(|s| s.key == state) {
            let found = mean(state, culture);
            assert!(found > at_least, "{culture} in {state}: {found}");
        }
    }
    // The Lao of Laos are the Isan of Thailand; the Khmer of Cambodia are the Khmer Krom of the Mekong delta and the northern Khmer of
    // Surin; the Hmong, Mien, Akha, Lahu and Lisu live in five countries; the Shan, Karen, Mon and Kayah are cut by the Thai-Burmese
    // border, and the highland Jarai, Brao, Bru, Mnong and Stieng by the borders of the three Indochinese states.
    for (state, culture) in [
        ("tha_udon_thani", "lao_and_isan"),
        ("lao_vientiane", "lao_and_isan"),
        ("khm_st_ng_treng", "lao_and_isan"),
        ("vnm_soc_trang", "khmer"),
        ("tha_surin", "khmer"),
        ("khm_kandal", "khmer"),
        ("vnm_ha_giang", "hmong_and_miao"),
        ("lao_xiangkhoang", "hmong_and_miao"),
        ("tha_phetchabun", "hmong_and_miao"),
        ("vnm_son_la", "tai_dam_tai_don_and_tai_daeng"),
        ("lao_houaphan", "tai_dam_tai_don_and_tai_daeng"),
        ("mmr_shan", "shan"),
        ("tha_mae_hong_son", "shan"),
        ("mmr_kayin", "karen"),
        ("tha_tak", "karen"),
        ("tha_kanchanaburi", "karen"),
        ("mmr_mon", "mon"),
        ("tha_ratchaburi", "mon"),
        ("mmr_kayah", "kayah"),
        ("tha_mae_hong_son", "kayah"),
        ("vnm_gia_lai", "jarai"),
        ("khm_rotanokiri", "jarai"),
        ("lao_attapu", "brao"),
        ("khm_rotanokiri", "brao"),
        ("vnm_qu_ng_tr", "bru"),
        ("lao_savannakhet", "bru"),
        ("vnm_th_a_thien_hu", "ta_oi"),
        ("lao_saravan", "ta_oi"),
        ("vnm_k_nong", "mnong"),
        ("khm_mondol_kiri", "mnong"),
        ("vnm_binh_ph_c", "stieng"),
        ("khm_mondol_kiri", "stieng"),
        ("vnm_ninh_thu_n", "cham"),
        ("khm_kampong_cham", "cham"),
        ("lao_phongsali", "akha"),
        ("mmr_shan", "akha"),
        ("tha_chiang_rai", "akha"),
        ("mmr_shan", "lahu"),
        ("tha_chiang_rai", "lahu"),
        ("lao_louang_namtha", "lahu"),
        ("mmr_kachin", "lisu"),
        ("tha_chiang_mai", "lisu"),
        ("lao_louang_namtha", "tai_lue"),
        ("mmr_shan", "tai_lue"),
        ("tha_nan", "tai_lue"),
        ("tha_surin", "kuy"),
        ("khm_preah_vihear", "kuy"),
        ("lao_oudomxai", "khmu"),
        ("tha_nan", "khmu"),
        ("mmr_sagaing", "naga"),
        ("vnm_ha_giang", "yao_mien"),
        ("lao_louang_namtha", "yao_mien"),
        ("tha_chiang_rai", "yao_mien"),
        ("lao_phongsali", "hani"),
        ("vnm_lai_chau", "hani"),
        ("mmr_rakhine", "bamar"),
    ] {
        if hierarchy.states().iter().any(|s| s.key == state) {
            assert!(mean(state, culture) > 0.004, "{culture} in {state}");
        }
    }
    // The Mekong is Lao on its left bank and Isan on its right; the Red River is Vietnamese.
    assert!(mean("tha_udon_thani", "lao_and_isan") > mean("tha_chiang_mai", "lao_and_isan"));
    assert!(
        mean("vnm_son_la", "tai_dam_tai_don_and_tai_daeng")
            > mean("vnm_ha_noi", "tai_dam_tai_don_and_tai_daeng")
    );
}

#[test]
fn the_cities_of_mainland_southeast_asia_hold_the_peoples_they_are_known_for() {
    let hierarchy = hierarchy();
    let table = moc_map::CultureTable::load(&map_directory(), &hierarchy);
    let share_in = |name: &str, culture: &str| {
        table
            .of(province_named(&hierarchy, name).id, 2016)
            .iter()
            .find(|share| share.culture == culture)
            .map_or(0.0, |share| share.share)
    };
    for (name, culture, at_least) in [
        ("Hanoi", "viet", 0.68),
        ("Ho Chi Minh City", "viet", 0.63),
        ("Ho Chi Minh City", "chinese_vietnamese", 0.04),
        ("Haiphong", "viet", 0.69),
        ("Da Nang", "viet", 0.68),
        ("Hue", "viet", 0.69),
        ("Can Tho", "khmer", 0.03),
        ("Da Lat", "co_ho", 0.09),
        ("Buon Me Thuot", "rade", 0.12),
        ("Kon Tum", "bahnar", 0.14),
        ("Vientiane", "lao_and_isan", 0.60),
        ("Louangphrabang", "khmu", 0.18),
        ("Pakxe", "lao_and_isan", 0.60),
        ("Phnom Penh", "khmer", 0.58),
        ("Phnom Penh", "chinese_cambodian", 0.05),
        ("Phnom Penh", "viet", 0.03),
        ("Siem Reap", "khmer", 0.64),
        ("Bangkok", "thai", 0.44),
        ("Bangkok", "chinese_thai", 0.09),
        ("Bangkok", "lao_and_isan", 0.08),
        ("Chiang Mai", "northern_thai", 0.48),
        ("Chiang Mai", "shan", 0.04),
        ("Chiang Rai", "northern_thai", 0.41),
        ("Hat Yai", "chinese_thai", 0.15),
        ("Hat Yai", "malay", 0.11),
        ("Nakhon Ratchasima", "lao_and_isan", 0.49),
        ("Pattani", "malay", 0.56),
        ("Yangon", "bamar", 0.51),
        ("Yangon", "indian_burmese", 0.05),
        ("Yangon", "chinese_burmese", 0.02),
        ("Mandalay", "bamar", 0.57),
        ("Mandalay", "chinese_burmese", 0.04),
        ("Taunggyi", "shan", 0.34),
        ("Taunggyi", "pa_o", 0.16),
        ("Sittwe", "rakhine_and_marma", 0.39),
        ("Sittwe", "rohingya", 0.22),
        ("Hakha", "chin", 0.64),
        ("Myitkyina", "kachin", 0.25),
        ("Mawlamyine", "mon", 0.33),
        ("Pa-an", "karen", 0.49),
        ("Loikaw", "kayah", 0.37),
        ("Naypyidaw", "bamar", 0.57),
    ] {
        let found = share_in(name, culture);
        assert!(found > at_least, "{culture} in {name}: {found}");
    }
}

#[test]
fn mainland_southeast_asia_speaks_what_it_should() {
    let hierarchy = hierarchy();
    let leader = |name: &str| -> String {
        language_mix(&hierarchy, province_named(&hierarchy, name).id)[0]
            .0
            .clone()
    };
    let speaks = |name: &str, language: &str| -> f32 {
        language_share(
            &language_mix(&hierarchy, province_named(&hierarchy, name).id),
            language,
        )
    };
    assert_eq!(leader("Hanoi"), "vietnamese");
    assert_eq!(leader("Ho Chi Minh City"), "vietnamese");
    assert_eq!(leader("Phnom Penh"), "khmer");
    assert_eq!(leader("Vientiane"), "lao");
    assert_eq!(leader("Bangkok"), "thai");
    assert_eq!(leader("Yangon"), "burmese");
    assert_eq!(leader("Hakha"), "chin_languages");
    assert_eq!(leader("Pattani"), "malay");
    assert!(speaks("Ho Chi Minh City", "cantonese") > 0.01);
    assert!(speaks("Bangkok", "teochew") > 0.01);
    assert!(speaks("Bangkok", "lao") > 0.05);
    assert!(speaks("Chiang Mai", "northern_thai") > 0.3);
    assert!(speaks("Chiang Mai", "thai") > 0.2);
    assert!(speaks("Pattani", "thai") > 0.1);
    assert!(speaks("Yangon", "tamil") > 0.02);
    assert!(speaks("Taunggyi", "shan") > 0.2);
    assert!(speaks("Taunggyi", "burmese") > 0.15);
}

// ---------------------------------------------------------------- East Asia

const EAST_ASIA: &[&str] = &["CHN", "HKG", "TWN", "KOR", "PRK", "JPN"];
const EAST_ASIA_NEW_PEOPLES: &[&str] = &[
    "cantonese",
    "hakka",
    "hoklo",
    "teochew",
    "wu",
    "xiang",
    "gan",
    "jin",
    "hainanese",
    "fuzhounese",
    "hongkonger",
    "taiwanese_mainlander",
    "honam_korean",
    "yeongnam_korean",
    "hoseo_korean",
    "yeongdong_korean",
    "jeju_people",
    "seobuk_korean",
    "hamgyong_korean",
    "zainichi_korean",
    "tohoku_japanese",
    "chubu_japanese",
    "kansai_japanese",
    "chugoku_shikoku_japanese",
    "kyushu_japanese",
    "hokkaido_japanese",
    "chinese_japanese",
];
const EAST_ASIA_PEOPLES: &[&str] = &[
    "achang", "ainu", "amis", "atayal", "bai", "bouyei", "bunun", "dai", "derung", "dong", "gelao",
    "japanese", "jino", "kavalan", "li", "maonan", "mulam", "naxi", "nu", "paiwan", "phunoy",
    "pumi", "puyuma", "qiang", "rukai", "ryukyuan", "saisiyat", "sakizaya", "seediq", "sui", "tao",
    "truku", "tsou", "tujia", "yi", "zhuang",
];

#[test]
fn east_asia_has_every_people_on_the_map() {
    let hierarchy = hierarchy();
    let table = moc_map::CultureTable::load(&map_directory(), &hierarchy);
    let provinces: Vec<_> = provinces_of_countries(&hierarchy, EAST_ASIA)
        .into_iter()
        .filter(|&id| !table.of(id, 2016).is_empty())
        .collect();
    // 802 provinces of the rest of China, Hong Kong, Taiwan, Korea and Japan.
    assert!(provinces.len() > 790, "{} provinces", provinces.len());
    let mut best = std::collections::HashMap::<&str, f32>::new();
    for &id in &provinces {
        let shares = table.of(id, 2016);
        let total: f32 = shares.iter().map(|share| share.share).sum();
        assert!(
            (total - 1.0).abs() < 0.01,
            "{}: {total}",
            hierarchy.province(id).unwrap().name
        );
        for people in EAST_ASIA_NEW_PEOPLES.iter().chain(EAST_ASIA_PEOPLES) {
            let share = shares
                .iter()
                .find(|share| share.culture == *people)
                .map_or(0.0, |share| share.share);
            let slot = best.entry(*people).or_insert(0.0);
            *slot = slot.max(share);
        }
    }
    for people in EAST_ASIA_NEW_PEOPLES.iter().chain(EAST_ASIA_PEOPLES) {
        assert!(
            best[people] > 0.005,
            "{people} is nowhere on the map: {}",
            best[people]
        );
    }
}

#[test]
fn the_peoples_of_east_asia_are_homelands_and_not_borders() {
    let hierarchy = hierarchy();
    let table = moc_map::CultureTable::load(&map_directory(), &hierarchy);
    let mean = |state: &str, culture: &str| mean_share(&hierarchy, &table, state, 2016, culture);
    for (state, culture, at_least) in [
        ("chn_guangdong", "cantonese", 0.28),
        ("chn_guangdong", "hakka", 0.13),
        ("chn_guangdong", "teochew", 0.10),
        ("chn_fujian", "hoklo", 0.28),
        ("chn_fujian", "fuzhounese", 0.12),
        ("chn_fujian", "hakka", 0.12),
        ("chn_zhejiang", "wu", 0.62),
        ("chn_jiangsu", "wu", 0.24),
        ("chn_shanghai", "wu", 0.48),
        ("chn_jiangxi", "gan", 0.52),
        ("chn_hunan", "xiang", 0.48),
        ("chn_shanxi", "jin", 0.41),
        ("chn_hainan", "hainanese", 0.42),
        ("chn_hainan", "li", 0.07),
        ("chn_guangxi", "zhuang", 0.26),
        ("chn_guangxi", "cantonese", 0.10),
        ("chn_guizhou", "hmong_and_miao", 0.09),
        ("chn_guizhou", "bouyei", 0.05),
        ("chn_guizhou", "dong", 0.04),
        ("chn_yunnan", "yi", 0.07),
        ("chn_yunnan", "bai", 0.02),
        ("chn_yunnan", "dai", 0.02),
        ("chn_yunnan", "hani", 0.02),
        ("chn_sichuan", "yi", 0.03),
        ("chn_hunan", "tujia", 0.03),
        ("chn_hubei", "tujia", 0.04),
        ("chn_chongqing", "tujia", 0.04),
        ("chn_hebei", "manchu", 0.02),
        ("twn_taitung", "amis", 0.08),
        ("twn_hsinchu", "hakka", 0.36),
        ("twn_miaoli", "hakka", 0.32),
        ("twn_tainan_city", "hoklo", 0.62),
        ("twn_hualien", "amis", 0.22),
        ("twn_pingtung", "paiwan", 0.26),
        ("kor_south_jeolla", "honam_korean", 0.66),
        ("kor_south_gyeongsang", "yeongnam_korean", 0.53),
        ("kor_jeju", "jeju_people", 0.59),
        ("kor_gangwon", "yeongdong_korean", 0.53),
        ("kor_north_chungcheong", "hoseo_korean", 0.43),
        ("prk_hamgy_ng_namdo", "hamgyong_korean", 0.43),
        ("prk_p_y_ngan_namdo", "seobuk_korean", 0.63),
        ("jpn_aomori", "tohoku_japanese", 0.64),
        ("jpn_kyoto", "kansai_japanese", 0.64),
        ("jpn_aichi", "chubu_japanese", 0.62),
        ("jpn_fukuoka", "kyushu_japanese", 0.65),
        ("jpn_hiroshima", "chugoku_shikoku_japanese", 0.66),
        ("jpn_hokkaido", "hokkaido_japanese", 0.62),
        ("jpn_okinawa", "ryukyuan", 0.63),
        ("jpn_tokyo", "japanese", 0.63),
        ("hkg_kwai_tsing", "hongkonger", 0.56),
    ] {
        if hierarchy.states().iter().any(|s| s.key == state) {
            let found = mean(state, culture);
            assert!(found > at_least, "{culture} in {state}: {found}");
        }
    }
    // The Hakka live in six provinces and Taiwan; the Hoklo in Fujian, Guangdong, Hainan and Taiwan; the Cantonese in Guangdong, Guangxi and
    // Hong Kong; the Zhuang, Yi, Miao, Dong, Tujia and Yao across the borders of the provinces of the south-west.
    for (state, culture) in [
        ("chn_guangdong", "hakka"),
        ("chn_jiangxi", "hakka"),
        ("chn_fujian", "hakka"),
        ("twn_hsinchu", "hakka"),
        ("hkg_kwai_tsing", "hakka"),
        ("chn_fujian", "hoklo"),
        ("twn_tainan_city", "hoklo"),
        ("chn_guangdong", "hoklo"),
        ("chn_guangdong", "cantonese"),
        ("chn_guangxi", "cantonese"),
        ("hkg_kwai_tsing", "cantonese"),
        ("chn_guangxi", "zhuang"),
        ("chn_yunnan", "zhuang"),
        ("chn_guizhou", "zhuang"),
        ("chn_hunan", "tujia"),
        ("chn_hubei", "tujia"),
        ("chn_guizhou", "tujia"),
        ("chn_chongqing", "tujia"),
        ("chn_yunnan", "yi"),
        ("chn_sichuan", "yi"),
        ("chn_guizhou", "yi"),
        ("chn_guizhou", "hmong_and_miao"),
        ("chn_hunan", "hmong_and_miao"),
        ("chn_yunnan", "hmong_and_miao"),
        ("chn_guangxi", "hmong_and_miao"),
        ("chn_guizhou", "dong"),
        ("chn_hunan", "dong"),
        ("chn_guangxi", "dong"),
        ("chn_guangxi", "yao_mien"),
        ("chn_hunan", "yao_mien"),
        ("chn_sichuan", "khampa"),
        ("chn_yunnan", "khampa"),
        ("jpn_saka", "zainichi_korean"),
        ("chn_fujian", "she"),
        ("chn_zhejiang", "she"),
        ("chn_guangdong", "teochew"),
        ("hkg_kwai_tsing", "teochew"),
        ("chn_zhejiang", "wu"),
        ("chn_jiangsu", "wu"),
        ("chn_shanghai", "wu"),
        ("chn_hebei", "manchu"),
        ("chn_beijing", "manchu"),
        ("chn_henan", "hui"),
        ("chn_shaanxi", "hui"),
        ("chn_yunnan", "hui"),
        ("kor_gyeonggi", "korean"),
        ("prk_hwanghae_bukto", "korean"),
    ] {
        if hierarchy.states().iter().any(|s| s.key == state) {
            assert!(mean(state, culture) > 0.004, "{culture} in {state}");
        }
    }
    // The Yangtze delta is Wu and the Pearl River delta Cantonese; Taiwan's Hakka are the Hakka of Hsinchu, not of Tainan.
    assert!(mean("chn_zhejiang", "wu") > mean("chn_guangdong", "wu"));
    assert!(mean("chn_guangdong", "cantonese") > mean("chn_zhejiang", "cantonese"));
    assert!(mean("twn_hsinchu", "hakka") > mean("twn_tainan_city", "hakka"));
}

#[test]
fn the_cities_of_east_asia_hold_the_peoples_they_are_known_for() {
    let hierarchy = hierarchy();
    let table = moc_map::CultureTable::load(&map_directory(), &hierarchy);
    let share_in = |name: &str, culture: &str| {
        table
            .of(province_named(&hierarchy, name).id, 2016)
            .iter()
            .find(|share| share.culture == culture)
            .map_or(0.0, |share| share.share)
    };
    for (name, culture, at_least) in [
        ("Beijing", "han", 0.66),
        ("Shanghai", "wu", 0.42),
        ("Shanghai", "han", 0.26),
        ("Guangzhou", "cantonese", 0.42),
        ("Shenzhen", "han", 0.39),
        ("Shenzhen", "hakka", 0.10),
        ("Hangzhou", "wu", 0.55),
        ("Nanjing", "han", 0.48),
        ("Wuhan", "han", 0.69),
        ("Chengdu", "han", 0.67),
        ("Chongqing", "han", 0.67),
        ("Xian", "hui", 0.02),
        ("Taiyuan", "jin", 0.49),
        ("Changsha", "xiang", 0.59),
        ("Fuzhou", "fuzhounese", 0.47),
        ("Xiamen", "hoklo", 0.49),
        ("Nanning", "zhuang", 0.27),
        ("Kunming", "han", 0.57),
        ("Kunming", "yi", 0.04),
        ("Guiyang", "hmong_and_miao", 0.05),
        ("Haikou", "hainanese", 0.45),
        ("Sanya", "li", 0.05),
        ("Hong Kong", "hongkonger", 0.56),
        ("Taipei", "hoklo", 0.38),
        ("Taipei", "taiwanese_mainlander", 0.21),
        ("Kaohsiung", "hoklo", 0.49),
        ("Taichung", "hakka", 0.07),
        ("Seoul", "korean", 0.49),
        ("Busan", "yeongnam_korean", 0.61),
        ("Daegu", "yeongnam_korean", 0.63),
        ("Gwangju", "honam_korean", 0.64),
        ("Daejeon", "hoseo_korean", 0.44),
        ("Jeju", "jeju_people", 0.59),
        ("Pyongyang", "seobuk_korean", 0.52),
        ("Hamhung", "hamgyong_korean", 0.61),
        ("Tokyo", "japanese", 0.58),
        ("Tokyo", "chinese_japanese", 0.01),
        ("Yokohama", "japanese", 0.60),
        ("Ōsaka", "kansai_japanese", 0.60),
        ("Ōsaka", "zainichi_korean", 0.02),
        ("Kyoto", "kansai_japanese", 0.64),
        ("Nagoya", "chubu_japanese", 0.62),
        ("Fukuoka", "kyushu_japanese", 0.65),
        ("Sendai", "tohoku_japanese", 0.62),
        ("Sapporo", "hokkaido_japanese", 0.60),
        ("Naha", "ryukyuan", 0.62),
        ("Kōbe", "kansai_japanese", 0.63),
        ("Hiroshima", "chugoku_shikoku_japanese", 0.66),
    ] {
        let found = share_in(name, culture);
        assert!(found > at_least, "{culture} in {name}: {found}");
    }
}

#[test]
fn east_asia_speaks_what_it_should() {
    let hierarchy = hierarchy();
    let leader = |name: &str| -> String {
        language_mix(&hierarchy, province_named(&hierarchy, name).id)[0]
            .0
            .clone()
    };
    let speaks = |name: &str, language: &str| -> f32 {
        language_share(
            &language_mix(&hierarchy, province_named(&hierarchy, name).id),
            language,
        )
    };
    assert_eq!(leader("Beijing"), "chinese");
    assert_eq!(leader("Hong Kong"), "cantonese");
    assert_eq!(leader("Seoul"), "korean");
    assert_eq!(leader("Pyongyang"), "korean");
    assert_eq!(leader("Tokyo"), "japanese");
    assert_eq!(leader("Naha"), "japanese");
    assert!(speaks("Shanghai", "wu") > 0.3);
    assert!(speaks("Guangzhou", "cantonese") > 0.3);
    assert!(speaks("Shenzhen", "hakka") > 0.05);
    assert!(speaks("Fuzhou", "min_dong") > 0.3);
    assert!(speaks("Xiamen", "hokkien") > 0.3);
    assert!(speaks("Taipei", "hokkien") > 0.2);
    assert!(speaks("Taichung", "hakka") > 0.03);
    assert!(speaks("Nanning", "zhuang") > 0.15);
    assert!(speaks("Naha", "ryukyuan_languages") > 0.1);
    assert!(speaks("Ōsaka", "korean") > 0.002);
    assert!(speaks("Jeju", "jejueo") > 0.05);
}

// ---------------------------------------------------------------- Northern and Eastern Europe

const NORTHERN_EASTERN_EUROPE: &[&str] = &[
    "NOR", "SWE", "DNK", "FIN", "EST", "LVA", "LTU", "BLR", "UKR", "RUS",
];
const NORTHERN_EASTERN_EUROPE_NEW_PEOPLES: &[&str] = &[
    "kven",
    "tornedalian",
    "scanian",
    "norrlander",
    "gotlander",
    "north_norwegian",
    "west_norwegian",
    "jutlander",
    "savonian",
    "ostrobothnian",
    "tavastian",
    "finnish_karelian",
    "lapland_finn",
    "ingrian_finn",
    "seto",
    "voro",
    "livonian",
    "samogitian",
    "polesian",
    "galician_ukrainian",
    "hutsul",
    "boyko",
    "cossack",
    "kabardian",
    "adyghe",
    "andi",
    "tsez",
];
const NORTHERN_EASTERN_EUROPE_PEOPLES: &[&str] = &[
    "abaza",
    "agul",
    "bulgarian",
    "dargin",
    "estonian",
    "finland_swede",
    "finnish",
    "gagauz",
    "greek",
    "hungarian",
    "ingush",
    "karachay_balkar",
    "kumyk",
    "latgalian",
    "latvian",
    "lithuanian",
    "moldovan",
    "norwegian",
    "romanian",
    "rusyn_and_lemko",
    "swedish",
    "tabasaran",
];

#[test]
fn northern_eastern_europe_has_every_people_on_the_map() {
    let hierarchy = hierarchy();
    let table = moc_map::CultureTable::load(&map_directory(), &hierarchy);
    let provinces: Vec<_> = provinces_of_countries(&hierarchy, NORTHERN_EASTERN_EUROPE)
        .into_iter()
        .filter(|&id| !table.of(id, 2016).is_empty())
        .collect();
    // 1,371 provinces of Norway, Sweden, Denmark, Finland, the Baltic states, Belarus, Ukraine and the rest of Russia.
    assert!(provinces.len() > 1_300, "{} provinces", provinces.len());
    let mut best = std::collections::HashMap::<&str, f32>::new();
    for &id in &provinces {
        let shares = table.of(id, 2016);
        let total: f32 = shares.iter().map(|share| share.share).sum();
        assert!(
            (total - 1.0).abs() < 0.01,
            "{}: {total}",
            hierarchy.province(id).unwrap().name
        );
        for people in NORTHERN_EASTERN_EUROPE_NEW_PEOPLES
            .iter()
            .chain(NORTHERN_EASTERN_EUROPE_PEOPLES)
        {
            let share = shares
                .iter()
                .find(|share| share.culture == *people)
                .map_or(0.0, |share| share.share);
            let slot = best.entry(*people).or_insert(0.0);
            *slot = slot.max(share);
        }
    }
    for people in NORTHERN_EASTERN_EUROPE_NEW_PEOPLES
        .iter()
        .chain(NORTHERN_EASTERN_EUROPE_PEOPLES)
    {
        assert!(
            best[people] > 0.005,
            "{people} is nowhere on the map: {}",
            best[people]
        );
    }
}

#[test]
fn the_peoples_of_northern_eastern_europe_are_homelands_and_not_borders() {
    let hierarchy = hierarchy();
    let table = moc_map::CultureTable::load(&map_directory(), &hierarchy);
    let mean = |state: &str, culture: &str| mean_share(&hierarchy, &table, state, 2016, culture);
    for (state, culture, at_least) in [
        ("nor_finnmark", "sami", 0.16),
        ("nor_finnmark", "north_norwegian", 0.39),
        ("nor_troms", "north_norwegian", 0.57),
        ("nor_hordaland", "west_norwegian", 0.62),
        ("nor_rogaland", "west_norwegian", 0.55),
        ("nor_oslo", "norwegian", 0.58),
        ("nor_akershus", "norwegian", 0.67),
        ("swe_skane", "scanian", 0.34),
        ("swe_gotland", "gotlander", 0.47),
        ("swe_norrbotten", "norrlander", 0.35),
        ("swe_norrbotten", "tornedalian", 0.05),
        ("swe_vasterbotten", "norrlander", 0.55),
        ("swe_stockholm", "swedish", 0.64),
        ("swe_jamtland", "norrlander", 0.55),
        ("dnk_midtjylland", "jutlander", 0.51),
        ("dnk_nordjylland", "jutlander", 0.65),
        ("dnk_sja_lland", "danish", 0.53),
        ("fin_northern_savonia", "savonian", 0.58),
        ("fin_ostrobothnia", "finland_swede", 0.25),
        ("fin_southern_ostrobothnia", "ostrobothnian", 0.57),
        ("fin_north_karelia", "finnish_karelian", 0.46),
        ("fin_lapland", "lapland_finn", 0.49),
        ("fin_kainuu", "lapland_finn", 0.59),
        ("fin_pirkanmaa", "tavastian", 0.44),
        ("fin_uusimaa", "finland_swede", 0.07),
        ("est_ida_viru", "russian", 0.58),
        ("est_voru", "voro", 0.38),
        ("est_polva", "seto", 0.15),
        ("est_harju", "estonian", 0.41),
        ("lva_ludzas", "latgalian", 0.42),
        ("lva_daugavpils", "russian", 0.38),
        ("lva_riga", "latvian", 0.32),
        ("ltu_telsiai", "samogitian", 0.53),
        ("ltu_vilniaus", "polish", 0.13),
        ("ltu_kauno", "lithuanian", 0.65),
        ("blr_brest", "polesian", 0.10),
        ("blr_grodno", "polish", 0.17),
        ("blr_minsk", "belarusian", 0.57),
        ("blr_gomel", "belarusian", 0.46),
        ("ukr_l_viv", "galician_ukrainian", 0.51),
        ("ukr_ivano_frankivs_k", "hutsul", 0.16),
        ("ukr_transcarpathia", "hungarian", 0.25),
        ("ukr_transcarpathia", "rusyn_and_lemko", 0.33),
        ("ukr_chernivtsi", "romanian", 0.11),
        ("ukr_odessa", "bulgarian", 0.05),
        ("ukr_rivne", "polesian", 0.30),
        ("ukr_donets_k", "russian", 0.29),
        ("ukr_kharkiv", "russian", 0.21),
        ("ukr_poltava", "ukrainian", 0.64),
        ("rus_dagestan", "avar", 0.16),
        ("rus_dagestan", "dargin", 0.09),
        ("rus_dagestan", "kumyk", 0.08),
        ("rus_dagestan", "lezgin", 0.08),
        ("rus_chechnya", "chechen", 0.66),
        ("rus_ingush", "ingush", 0.32),
        ("rus_north_ossetia", "ossetian", 0.48),
        ("rus_kabardin_balkar", "kabardian", 0.36),
        ("rus_karachay_cherkess", "karachay_balkar", 0.25),
        ("rus_adygey", "adyghe", 0.15),
        ("rus_kalmyk", "kalmyk", 0.40),
        ("rus_mordovia", "mordvin", 0.27),
        ("rus_crimea", "crimean_tatar", 0.10),
        ("rus_krasnodar", "cossack", 0.06),
        ("rus_moskva", "russian", 0.64),
        ("rus_astrakhan", "kazakh", 0.09),
        ("rus_ul_yanovsk", "tatar", 0.08),
    ] {
        if hierarchy.states().iter().any(|s| s.key == state) {
            let found = mean(state, culture);
            assert!(found > at_least, "{culture} in {state}: {found}");
        }
    }
    // The Sámi live in four countries, the Kven and Tornedalians are Finns beyond the Arctic borders, the Setos and the Finns of Karelia were cut
    // by the war and the Iron Curtain, the Poles of Vilnius and Hrodna, the Hungarians of Transcarpathia and the Romanians of Bukovina are minorities
    // beside a mother country, and the Polesians, Cossacks and the peoples of the Caucasus cross provinces and borders.
    for (state, culture) in [
        ("nor_finnmark", "sami"),
        ("swe_norrbotten", "sami"),
        ("fin_lapland", "sami"),
        ("nor_finnmark", "kven"),
        ("nor_troms", "kven"),
        ("swe_norrbotten", "tornedalian"),
        ("fin_lapland", "lapland_finn"),
        ("fin_north_karelia", "finnish_karelian"),
        ("fin_south_karelia", "finnish_karelian"),
        ("est_polva", "seto"),
        ("rus_pskov", "seto"),
        ("est_voru", "voro"),
        ("blr_brest", "polesian"),
        ("ukr_rivne", "polesian"),
        ("ukr_zhytomyr", "polesian"),
        ("ukr_chernihiv", "polesian"),
        ("ltu_vilniaus", "polish"),
        ("blr_grodno", "polish"),
        ("lva_daugavpils", "polish"),
        ("ukr_transcarpathia", "hungarian"),
        ("ukr_chernivtsi", "romanian"),
        ("ukr_odessa", "moldovan"),
        ("ukr_odessa", "bulgarian"),
        ("ukr_odessa", "gagauz"),
        ("ukr_donets_k", "greek"),
        ("rus_krasnodar", "adyghe"),
        ("rus_adygey", "adyghe"),
        ("rus_kabardin_balkar", "karachay_balkar"),
        ("rus_karachay_cherkess", "karachay_balkar"),
        ("rus_dagestan", "chechen"),
        ("rus_dagestan", "azerbaijani"),
        ("rus_dagestan", "nogai"),
        ("rus_stavropol", "nogai"),
        ("rus_astrakhan", "nogai"),
        ("rus_krasnodar", "cossack"),
        ("rus_rostov", "cossack"),
        ("rus_stavropol", "cossack"),
        ("rus_volgograd", "cossack"),
        ("ukr_l_viv", "boyko"),
        ("ukr_ivano_frankivs_k", "boyko"),
        ("rus_tver", "karelian"),
        ("rus_crimea", "crimean_tatar"),
        ("ukr_kherson", "crimean_tatar"),
        ("fin_uusimaa", "estonian"),
        ("fin_uusimaa", "russian"),
        ("swe_stockholm", "finnish"),
        ("swe_norrbotten", "finnish"),
        ("swe_skane", "danish"),
        ("dnk_syddanmark", "german"),
        ("rus_samara", "chuvash"),
        ("rus_ul_yanovsk", "chuvash"),
        ("rus_penza", "tatar"),
        ("rus_saratov", "german"),
        ("rus_krasnodar", "armenian"),
        ("rus_stavropol", "armenian"),
        ("lva_riga", "lithuanian"),
        ("lva_dagdas", "belarusian"),
    ] {
        if hierarchy.states().iter().any(|s| s.key == state) {
            assert!(mean(state, culture) > 0.004, "{culture} in {state}");
        }
    }
    // Russians are a large share of the Baltic states and the east of Ukraine, and almost none of Galicia.
    assert!(mean("est_ida_viru", "russian") > mean("est_tartu", "russian"));
    assert!(mean("ukr_donets_k", "russian") > mean("ukr_l_viv", "russian"));
    assert!(mean("lva_ludzas", "latgalian") > mean("lva_ventspils", "latgalian"));
}

#[test]
fn the_cities_of_northern_eastern_europe_hold_the_peoples_they_are_known_for() {
    let hierarchy = hierarchy();
    let table = moc_map::CultureTable::load(&map_directory(), &hierarchy);
    let share_in = |name: &str, culture: &str| {
        table
            .of(province_named(&hierarchy, name).id, 2016)
            .iter()
            .find(|share| share.culture == culture)
            .map_or(0.0, |share| share.share)
    };
    for (name, culture, at_least) in [
        ("Stockholm", "swedish", 0.58),
        ("Stockholm", "finnish", 0.02),
        ("Göteborg", "swedish", 0.60),
        ("Malmö", "scanian", 0.42),
        ("Malmö", "iraqi_arab", 0.04),
        ("Uppsala", "swedish", 0.64),
        ("Oslo", "norwegian", 0.58),
        ("Oslo", "polish", 0.02),
        ("Bergen", "west_norwegian", 0.59),
        ("Stavanger", "west_norwegian", 0.53),
        ("Tromsø", "north_norwegian", 0.56),
        ("Trondheim", "norwegian", 0.63),
        ("København", "danish", 0.58),
        ("København", "turkish", 0.01),
        ("Århus", "jutlander", 0.50),
        ("Aalborg", "jutlander", 0.63),
        ("Helsinki", "finnish", 0.51),
        ("Helsinki", "finland_swede", 0.04),
        ("Turku", "finnish", 0.60),
        ("Tampere", "tavastian", 0.44),
        ("Oulu", "lapland_finn", 0.33),
        ("Rovaniemi", "lapland_finn", 0.59),
        ("Tallinn", "estonian", 0.41),
        ("Tallinn", "russian", 0.25),
        ("Narva", "russian", 0.65),
        ("Riga", "latvian", 0.32),
        ("Riga", "russian", 0.27),
        ("Daugavpils", "russian", 0.38),
        ("Daugavpils", "polish", 0.10),
        ("Vilnius", "lithuanian", 0.43),
        ("Vilnius", "polish", 0.13),
        ("Kaunas", "lithuanian", 0.65),
        ("Klaipėda", "russian", 0.13),
        ("Minsk", "belarusian", 0.57),
        ("Minsk", "russian", 0.09),
        ("Kyiv", "ukrainian", 0.58),
        ("Kyiv", "russian", 0.09),
        ("Lviv", "galician_ukrainian", 0.55),
        ("Odessa (Odessa)", "russian", 0.23),
        ("Kharkiv", "russian", 0.24),
        ("Donetsk", "russian", 0.34),
        ("Mariupol", "greek", 0.03),
        ("Uzhgorod", "hungarian", 0.25),
        ("Chernivtsi", "romanian", 0.11),
        ("Moscow", "russian", 0.64),
        ("Moscow", "tatar", 0.01),
        ("St.  Petersburg", "russian", 0.64),
        ("Krasnodar", "russian", 0.61),
        ("Rostov", "russian", 0.64),
        ("Makhachkala", "kumyk", 0.21),
        ("Makhachkala", "avar", 0.16),
        ("Derbent", "lezgin", 0.24),
        ("Grozny", "chechen", 0.66),
        ("Vladikavkaz", "ossetian", 0.48),
        ("Nalchik", "kabardian", 0.39),
        ("Elista", "kalmyk", 0.42),
        ("Saransk", "mordvin", 0.24),
        ("Simferopol", "crimean_tatar", 0.11),
        ("Simferopol", "russian", 0.45),
        ("Nizhny Novgorod", "russian", 0.67),
        ("Samara", "russian", 0.63),
        ("Volgograd", "russian", 0.58),
        ("Kaliningrad", "russian", 0.62),
    ] {
        let found = share_in(name, culture);
        assert!(found > at_least, "{culture} in {name}: {found}");
    }
}

#[test]
fn northern_eastern_europe_speaks_what_it_should() {
    let hierarchy = hierarchy();
    let leader = |name: &str| -> String {
        language_mix(&hierarchy, province_named(&hierarchy, name).id)[0]
            .0
            .clone()
    };
    let speaks = |name: &str, language: &str| -> f32 {
        language_share(
            &language_mix(&hierarchy, province_named(&hierarchy, name).id),
            language,
        )
    };
    assert_eq!(leader("Stockholm"), "swedish");
    assert_eq!(leader("Oslo"), "norwegian");
    assert_eq!(leader("København"), "danish");
    assert_eq!(leader("Helsinki"), "finnish");
    assert_eq!(leader("Tallinn"), "estonian");
    assert!(speaks("Riga", "latvian") > 0.3);
    assert_eq!(leader("Vilnius"), "lithuanian");
    assert_eq!(leader("Minsk"), "russian");
    assert_eq!(leader("Kyiv"), "ukrainian");
    assert_eq!(leader("Moscow"), "russian");
    assert_eq!(leader("Grozny"), "chechen");
    assert!(speaks("Narva", "russian") > 0.8);
    assert!(speaks("Riga", "russian") > 0.3);
    assert!(speaks("Donetsk", "russian") > 0.4);
    assert!(speaks("Lviv", "ukrainian") > 0.8);
    assert!(speaks("Helsinki", "swedish") > 0.05);
    assert!(speaks("Vilnius", "polish") > 0.1);
    assert!(speaks("Minsk", "belarusian") > 0.2);
    assert!(speaks("Makhachkala", "avar") > 0.1);
    assert!(speaks("Vadsø", "sami") > 0.05);
}

// ---------------------------------------------------------------- The Balkans, Italy, Romania and Moldova

const BALKANS_ITALY_ROMANIA: &[&str] = &[
    "ITA", "MLT", "SVN", "HRV", "BIH", "SRB", "KOS", "MNE", "MKD", "ALB", "BGR", "GRC", "ROU",
    "MDA",
];
const BALKANS_ITALY_ROMANIA_NEW_PEOPLES: &[&str] = &[
    "piedmontese",
    "lombard",
    "ligurian",
    "emilian",
    "tuscan",
    "central_italian",
    "roman",
    "abruzzese",
    "neapolitan",
    "apulian",
    "lucanian",
    "calabrian",
    "sicilian",
    "trentino",
    "wallachian",
    "moldavian_romanian",
    "transylvanian",
    "banatian",
    "szekler",
    "csango",
    "transylvanian_saxon",
    "lipovan",
    "bosniak",
    "dalmatian",
    "istrian",
    "slavonian",
    "gheg",
    "tosk",
    "torbesh",
    "arvanite",
    "cretan",
    "greek_macedonian",
    "epirote",
    "ionian_islander",
    "aegean_islander",
    "peloponnesian",
];
const BALKANS_ITALY_ROMANIA_PEOPLES: &[&str] = &[
    "albanian",
    "arbereshe",
    "aromanian",
    "ashkali",
    "balkan_egyptian",
    "bulgarian",
    "bunjevac",
    "croat",
    "friulian",
    "gagauz",
    "gorani",
    "greek",
    "hungarian",
    "italian",
    "ladin",
    "macedonian",
    "maltese",
    "moldovan",
    "montenegrin",
    "pomak",
    "romanian",
    "sammarinese",
    "sardinian",
    "serb",
    "slovene",
    "south_tyrolean",
    "venetian",
    "vlach",
    "yugoslav",
];

#[test]
fn balkans_italy_romania_has_every_people_on_the_map() {
    let hierarchy = hierarchy();
    let table = moc_map::CultureTable::load(&map_directory(), &hierarchy);
    let provinces: Vec<_> = provinces_of_countries(&hierarchy, BALKANS_ITALY_ROMANIA)
        .into_iter()
        .filter(|&id| !table.of(id, 2016).is_empty())
        .collect();
    // 733 provinces of Italy, Malta, Slovenia, Croatia, Bosnia, Serbia, Kosovo, Montenegro, North Macedonia, Albania, Bulgaria, Greece, Romania and Moldova.
    assert!(provinces.len() > 700, "{} provinces", provinces.len());
    let mut best = std::collections::HashMap::<&str, f32>::new();
    for &id in &provinces {
        let shares = table.of(id, 2016);
        let total: f32 = shares.iter().map(|share| share.share).sum();
        assert!(
            (total - 1.0).abs() < 0.01,
            "{}: {total}",
            hierarchy.province(id).unwrap().name
        );
        for people in BALKANS_ITALY_ROMANIA_NEW_PEOPLES
            .iter()
            .chain(BALKANS_ITALY_ROMANIA_PEOPLES)
        {
            let share = shares
                .iter()
                .find(|share| share.culture == *people)
                .map_or(0.0, |share| share.share);
            let slot = best.entry(*people).or_insert(0.0);
            *slot = slot.max(share);
        }
    }
    for people in BALKANS_ITALY_ROMANIA_NEW_PEOPLES
        .iter()
        .chain(BALKANS_ITALY_ROMANIA_PEOPLES)
    {
        assert!(
            best[people] > 0.005,
            "{people} is nowhere on the map: {}",
            best[people]
        );
    }
}

#[test]
fn the_peoples_of_balkans_italy_romania_are_homelands_and_not_borders() {
    let hierarchy = hierarchy();
    let table = moc_map::CultureTable::load(&map_directory(), &hierarchy);
    let mean = |state: &str, culture: &str| mean_share(&hierarchy, &table, state, 2016, culture);
    for (state, culture, at_least) in [
        ("ita_turin", "piedmontese", 0.36),
        ("ita_milano", "lombard", 0.26),
        ("ita_genova", "ligurian", 0.48),
        ("ita_venezia", "venetian", 0.58),
        ("ita_bologna", "emilian", 0.49),
        ("ita_firenze", "tuscan", 0.47),
        ("ita_roma", "roman", 0.35),
        ("ita_napoli", "neapolitan", 0.59),
        ("ita_bari", "apulian", 0.63),
        ("ita_cosenza", "calabrian", 0.52),
        ("ita_palermo", "sicilian", 0.62),
        ("ita_cagliari", "sardinian", 0.64),
        ("ita_bozen", "south_tyrolean", 0.20),
        ("ita_trento", "trentino", 0.50),
        ("ita_udine", "friulian", 0.58),
        ("ita_aoste", "valdotain", 0.37),
        ("ita_perugia", "central_italian", 0.55),
        ("ita_potenza", "lucanian", 0.57),
        ("ita_pescara", "abruzzese", 0.57),
        ("svn_ljubljana", "slovene", 0.59),
        ("hrv_istarska", "istrian", 0.44),
        ("hrv_splitsko_dalmatinska", "dalmatian", 0.58),
        ("hrv_osjecko_baranjska", "slavonian", 0.48),
        ("hrv_grad_zagreb", "croat", 0.65),
        ("bih_sarajevo_romanija", "bosniak", 0.39),
        ("bih_banja_luka", "serb", 0.57),
        ("bih_west_herzegovina", "croat", 0.61),
        ("srb_grad_beograd", "serb", 0.64),
        ("srb_severno_backi", "hungarian", 0.38),
        ("srb_raski", "bosniak", 0.42),
        ("kos_suva_reka", "albanian", 0.46),
        ("kos_trpce", "serb", 0.38),
        ("mne_cetinje", "montenegrin", 0.50),
        ("mne_podgorica", "montenegrin", 0.42),
        ("mkd_tetovo", "albanian", 0.41),
        ("mkd_prilep", "macedonian", 0.44),
        ("alb_shkoder", "gheg", 0.58),
        ("alb_korce", "tosk", 0.61),
        ("alb_gjirokaster", "greek", 0.17),
        ("bgr_kardzhali", "turkish", 0.36),
        ("bgr_smolyan", "pomak", 0.24),
        ("bgr_plovdiv", "bulgarian", 0.60),
        ("grc_attiki", "greek", 0.48),
        ("grc_kriti", "cretan", 0.62),
        ("grc_kentriki_makedonia", "greek_macedonian", 0.46),
        ("grc_ipeiros", "epirote", 0.46),
        ("grc_notio_aigaio", "aegean_islander", 0.62),
        ("grc_ionioi_nisoi", "ionian_islander", 0.58),
        ("grc_peloponnisos", "peloponnesian", 0.55),
        ("grc_anatoliki_makedonia_kai_thraki", "turkish", 0.13),
        ("rou_dolj", "wallachian", 0.62),
        ("rou_iasi", "moldavian_romanian", 0.62),
        ("rou_cluj", "transylvanian", 0.48),
        ("rou_timis", "banatian", 0.50),
        ("rou_harghita", "szekler", 0.50),
        ("rou_covasna", "szekler", 0.47),
        ("rou_satu_mare", "hungarian", 0.21),
        ("rou_bihor", "hungarian", 0.17),
        ("rou_tulcea", "lipovan", 0.04),
        ("rou_constanta", "turkish", 0.02),
        ("rou_bacau", "csango", 0.02),
        ("mda_comrat", "gagauz", 0.53),
        ("mda_taraclia", "bulgarian", 0.33),
        ("mda_bender", "russian", 0.24),
        ("mda_edinet", "moldovan", 0.54),
        ("malta", "maltese", 0.66),
    ] {
        if hierarchy.states().iter().any(|s| s.key == state) {
            let found = mean(state, culture);
            assert!(found > at_least, "{culture} in {state}: {found}");
        }
    }
    // The Albanians live in five countries, the Serbs and Croats in Bosnia, Croatia and Serbia, the Hungarians in Transylvania and the Banat, the
    // Romanians in Romania and Moldova, the Aromanians in four countries, the Slovenes in Trieste and the Italians in Istria and Slovenia.
    for (state, culture) in [
        ("kos_trpce", "albanian"),
        ("srb_pcinjski", "albanian"),
        ("mkd_tetovo", "albanian"),
        ("mne_podgorica", "albanian"),
        ("alb_korce", "albanian"),
        ("bih_trebinje", "serb"),
        ("hrv_zadarska", "serb"),
        ("srb_grad_beograd", "serb"),
        ("mne_podgorica", "serb"),
        ("kos_kosovska_mitrovica", "serb"),
        ("bih_west_herzegovina", "croat"),
        ("srb_severno_backi", "croat"),
        ("svn_ljubljana", "croat"),
        ("hrv_zadarska", "croat"),
        ("svn_ljubljana", "bosniak"),
        ("hrv_primorsko_goranska", "bosniak"),
        ("srb_raski", "bosniak"),
        ("kos_suva_reka", "bosniak"),
        ("mne_bijelo_polje", "bosniak"),
        ("rou_satu_mare", "hungarian"),
        ("rou_harghita", "hungarian"),
        ("srb_severno_backi", "hungarian"),
        ("rou_timis", "serb"),
        ("alb_gjirokaster", "greek"),
        ("grc_ipeiros", "albanian"),
        ("grc_attiki", "albanian"),
        ("alb_korce", "aromanian"),
        ("grc_thessalia", "aromanian"),
        ("srb_borski", "vlach"),
        ("ita_trieste", "slovene"),
        ("hrv_istarska", "italian"),
        ("ita_trieste", "serb"),
        ("ita_trieste", "croat"),
        ("ita_roma", "romanian"),
        ("grc_attiki", "arvanite"),
        ("grc_peloponnisos", "arvanite"),
        ("bgr_smolyan", "pomak"),
        ("grc_anatoliki_makedonia_kai_thraki", "pomak"),
        ("bgr_kardzhali", "turkish"),
        ("grc_anatoliki_makedonia_kai_thraki", "turkish"),
        ("mkd_tetovo", "turkish"),
        ("rou_constanta", "turkish"),
        ("mda_comrat", "gagauz"),
        ("mda_straseni", "gagauz"),
        ("mda_taraclia", "bulgarian"),
        ("rou_timis", "bulgarian"),
        ("mda_edinet", "ukrainian"),
        ("mda_bender", "ukrainian"),
        ("mda_straseni", "russian"),
        ("alb_korce", "macedonian"),
        ("rou_tulcea", "lipovan"),
        ("rou_tulcea", "ukrainian"),
        ("rou_maramures", "ukrainian"),
        ("rou_suceava", "ukrainian"),
        ("bgr_plovdiv", "armenian"),
        ("bgr_plovdiv", "romani"),
        ("rou_dolj", "romani"),
        ("mkd_prilep", "romani"),
        ("srb_grad_beograd", "romani"),
        ("kos_klina", "balkan_egyptian"),
        ("kos_obilic", "ashkali"),
        ("bih_sarajevo", "yugoslav"),
        ("hrv_grad_zagreb", "yugoslav"),
        ("mne_podgorica", "yugoslav"),
    ] {
        if hierarchy.states().iter().any(|s| s.key == state) {
            assert!(mean(state, culture) > 0.004, "{culture} in {state}");
        }
    }
    // Italy is its regions: the Lombards are not the Sicilians, the Transylvanians not the Wallachians.
    assert!(mean("ita_milano", "lombard") > mean("ita_palermo", "lombard"));
    assert!(mean("ita_palermo", "sicilian") > mean("ita_milano", "sicilian"));
    assert!(mean("rou_cluj", "transylvanian") > mean("rou_dolj", "transylvanian"));
}

#[test]
fn the_cities_of_balkans_italy_romania_hold_the_peoples_they_are_known_for() {
    let hierarchy = hierarchy();
    let table = moc_map::CultureTable::load(&map_directory(), &hierarchy);
    let share_in = |name: &str, culture: &str| {
        table
            .of(province_named(&hierarchy, name).id, 2016)
            .iter()
            .find(|share| share.culture == culture)
            .map_or(0.0, |share| share.share)
    };
    for (name, culture, at_least) in [
        ("Rome", "roman", 0.35),
        ("Rome", "italian", 0.20),
        ("Milan", "lombard", 0.26),
        ("Milan", "italian", 0.21),
        ("Naples (Napoli)", "neapolitan", 0.60),
        ("Turin", "piedmontese", 0.36),
        ("Genoa", "ligurian", 0.48),
        ("Florence (Firenze)", "tuscan", 0.47),
        ("Venice", "venetian", 0.59),
        ("Bologna", "emilian", 0.45),
        ("Palermo", "sicilian", 0.65),
        ("Bari", "apulian", 0.63),
        ("Trieste", "italian", 0.49),
        ("Trieste", "slovene", 0.05),
        ("Bolzano", "south_tyrolean", 0.20),
        ("Bolzano", "italian", 0.45),
        ("Cagliari", "sardinian", 0.64),
        ("San Marino", "sammarinese", 0.53),
        ("Aosta", "valdotain", 0.37),
        ("Athens", "greek", 0.50),
        ("Thessaloniki", "greek_macedonian", 0.49),
        ("Iraklio", "cretan", 0.66),
        ("Bucharest", "romanian", 0.42),
        ("Bucharest", "wallachian", 0.19),
        ("Cluj-Napoca", "transylvanian", 0.48),
        ("Cluj-Napoca", "hungarian", 0.12),
        ("Timișoara", "banatian", 0.50),
        ("Iași", "moldavian_romanian", 0.64),
        ("Tirgu Mures", "hungarian", 0.19),
        ("Sfintu-Gheorghe", "szekler", 0.47),
        ("Constanța", "wallachian", 0.53),
        ("Sofia", "bulgarian", 0.66),
        ("Belgrade", "serb", 0.67),
        ("Novi Sad", "hungarian", 0.03),
        ("Sarajevo", "bosniak", 0.54),
        ("Mostar", "croat", 0.35),
        ("Mostar", "bosniak", 0.31),
        ("Banja Luka", "serb", 0.61),
        ("Zagreb", "croat", 0.65),
        ("Split", "dalmatian", 0.59),
        ("Rijeka", "croat", 0.59),
        ("Pula", "istrian", 0.44),
        ("Podgorica", "montenegrin", 0.42),
        ("Skopje", "macedonian", 0.48),
        ("Skopje", "albanian", 0.15),
        ("Tetovo", "albanian", 0.41),
        ("Tirana", "gheg", 0.49),
        ("Pristina", "albanian", 0.63),
        ("Prizren", "bosniak", 0.08),
        ("Chișinău", "moldovan", 0.48),
        ("Chișinău", "russian", 0.10),
        ("Bălți", "russian", 0.20),
        ("Tiraspol", "russian", 0.24),
        ("Valletta", "maltese", 0.66),
        ("Ljubljana", "slovene", 0.59),
        ("Maribor", "slovene", 0.60),
    ] {
        let found = share_in(name, culture);
        assert!(found > at_least, "{culture} in {name}: {found}");
    }
}

#[test]
fn balkans_italy_romania_speaks_what_it_should() {
    let hierarchy = hierarchy();
    let leader = |name: &str| -> String {
        language_mix(&hierarchy, province_named(&hierarchy, name).id)[0]
            .0
            .clone()
    };
    let speaks = |name: &str, language: &str| -> f32 {
        language_share(
            &language_mix(&hierarchy, province_named(&hierarchy, name).id),
            language,
        )
    };
    assert_eq!(leader("Rome"), "italian");
    assert_eq!(leader("Milan"), "italian");
    assert_eq!(leader("Athens"), "greek");
    assert_eq!(leader("Bucharest"), "romanian");
    assert_eq!(leader("Chișinău"), "romanian");
    assert_eq!(leader("Tiraspol"), "russian");
    assert_eq!(leader("Belgrade"), "serbian");
    assert_eq!(leader("Zagreb"), "croatian");
    assert_eq!(leader("Sarajevo"), "bosnian");
    assert_eq!(leader("Sofia"), "bulgarian");
    assert_eq!(leader("Skopje"), "macedonian");
    assert_eq!(leader("Pristina"), "albanian");
    assert_eq!(leader("Valletta"), "maltese");
    assert_eq!(leader("Ljubljana"), "slovene");
    assert!(speaks("Naples (Napoli)", "neapolitan") > 0.3);
    assert!(speaks("Venice", "venetian") > 0.25);
    assert!(speaks("Cagliari", "sardinian") > 0.25);
    assert!(speaks("Bolzano", "german") > 0.2);
    assert!(speaks("Cluj-Napoca", "hungarian") > 0.1);
    assert!(speaks("Sfintu-Gheorghe", "hungarian") > 0.5);
    assert!(speaks("Tetovo", "albanian") > 0.15);
    assert!(speaks("Chișinău", "russian") > 0.1);
    assert!(speaks("Tirana", "gheg") > 0.3);
}

// ---------------------------------------------------------------- France, Spain and Portugal

const FRANCE_SPAIN_PORTUGAL: &[&str] = &["FRA", "ESP", "PRT", "AND", "ALD"];
const FRANCE_SPAIN_PORTUGAL_NEW_PEOPLES: &[&str] = &[
    "occitan",
    "provencal",
    "gascon",
    "norman",
    "picard",
    "lorrainer",
    "burgundian",
    "reunionnais",
    "mahorais",
    "leonese",
    "extremaduran",
    "murcian",
    "manchegan",
    "cantabrian",
    "minhoto",
    "transmontano",
    "beirao",
    "estremenho",
    "alentejano",
    "algarvian",
    "mirandese",
    "alander",
];
const FRANCE_SPAIN_PORTUGAL_PEOPLES: &[&str] = &[
    "alsatian",
    "andalusian",
    "andorran",
    "aragonese",
    "asturian",
    "balearic",
    "basque",
    "breton",
    "catalan",
    "corsican",
    "galician",
    "navarrese",
    "savoyard",
    "valencian",
];

#[test]
fn france_spain_portugal_has_every_people_on_the_map() {
    let hierarchy = hierarchy();
    let table = moc_map::CultureTable::load(&map_directory(), &hierarchy);
    let provinces: Vec<_> = provinces_of_countries(&hierarchy, FRANCE_SPAIN_PORTUGAL)
        .into_iter()
        .filter(|&id| !table.of(id, 2016).is_empty())
        .collect();
    // 228 provinces of metropolitan France, La Réunion and Mayotte, Spain, Portugal, Andorra and Åland.
    assert!(provinces.len() > 220, "{} provinces", provinces.len());
    let mut best = std::collections::HashMap::<&str, f32>::new();
    for &id in &provinces {
        let shares = table.of(id, 2016);
        let total: f32 = shares.iter().map(|share| share.share).sum();
        assert!(
            (total - 1.0).abs() < 0.01,
            "{}: {total}",
            hierarchy.province(id).unwrap().name
        );
        for people in FRANCE_SPAIN_PORTUGAL_NEW_PEOPLES
            .iter()
            .chain(FRANCE_SPAIN_PORTUGAL_PEOPLES)
        {
            let share = shares
                .iter()
                .find(|share| share.culture == *people)
                .map_or(0.0, |share| share.share);
            let slot = best.entry(*people).or_insert(0.0);
            *slot = slot.max(share);
        }
    }
    for people in FRANCE_SPAIN_PORTUGAL_NEW_PEOPLES
        .iter()
        .chain(FRANCE_SPAIN_PORTUGAL_PEOPLES)
    {
        assert!(
            best[people] > 0.005,
            "{people} is nowhere on the map: {}",
            best[people]
        );
    }
}

#[test]
fn the_peoples_of_france_spain_portugal_are_homelands_and_not_borders() {
    let hierarchy = hierarchy();
    let table = moc_map::CultureTable::load(&map_directory(), &hierarchy);
    let mean = |state: &str, culture: &str| mean_share(&hierarchy, &table, state, 2016, culture);
    for (state, culture, at_least) in [
        ("fra_finistere", "breton", 0.45),
        ("fra_morbihan", "breton", 0.44),
        ("fra_manche", "norman", 0.52),
        ("fra_nord", "picard", 0.43),
        ("fra_moselle", "lorrainer", 0.41),
        ("fra_bas_rhin", "alsatian", 0.38),
        ("fra_cote_d_or", "burgundian", 0.42),
        ("fra_gironde", "gascon", 0.34),
        ("fra_haute_garonne", "occitan", 0.39),
        ("fra_cantal", "occitan", 0.42),
        ("fra_var", "provencal", 0.36),
        ("fra_savoie", "savoyard", 0.42),
        ("fra_haute_corse", "corsican", 0.49),
        ("fra_pyrenees_orientales", "catalan", 0.24),
        ("fra_la_reunion", "reunionnais", 0.39),
        ("fra_mayotte", "mahorais", 0.56),
        ("fra_paris", "french", 0.50),
        ("fra_indre_et_loire", "french", 0.62),
        ("esp_la_coruna", "galician", 0.63),
        ("esp_asturias", "asturian", 0.46),
        ("esp_cantabria", "cantabrian", 0.42),
        ("esp_bizkaia", "basque", 0.38),
        ("esp_gipuzkoa", "basque", 0.47),
        ("esp_navarra", "navarrese", 0.37),
        ("esp_zaragoza", "aragonese", 0.52),
        ("esp_barcelona", "catalan", 0.42),
        ("esp_valencia", "valencian", 0.42),
        ("esp_alicante", "valencian", 0.33),
        ("esp_baleares", "balearic", 0.48),
        ("esp_sevilla", "andalusian", 0.62),
        ("esp_murcia", "murcian", 0.54),
        ("esp_badajoz", "extremaduran", 0.48),
        ("esp_leon", "leonese", 0.39),
        ("esp_toledo", "manchegan", 0.52),
        ("esp_madrid", "spanish", 0.55),
        ("esp_burgos", "spanish", 0.43),
        ("prt_braga", "minhoto", 0.66),
        ("prt_porto", "minhoto", 0.58),
        ("prt_braganca", "transmontano", 0.60),
        ("prt_coimbra", "beirao", 0.62),
        ("prt_lisboa", "estremenho", 0.49),
        ("prt_beja", "alentejano", 0.37),
        ("prt_faro", "algarvian", 0.51),
        ("and_andorra_la_vella", "andorran", 0.42),
        ("aaland", "alander", 0.57),
    ] {
        if hierarchy.states().iter().any(|s| s.key == state) {
            let found = mean(state, culture);
            assert!(found > at_least, "{culture} in {state}: {found}");
        }
    }
    // The Basques live in two states, the Catalans in France, Spain and Andorra, the Galicians beside the Portuguese, the Occitans of the Val d'Aran in
    // Catalonia, the Alsatians beside the Germans, and the Portuguese and Moroccans of both countries are written into the cities.
    for (state, culture) in [
        ("fra_pyrenees_atlantiques", "basque"),
        ("esp_navarra", "basque"),
        ("esp_bizkaia", "basque"),
        ("fra_pyrenees_orientales", "catalan"),
        ("esp_barcelona", "catalan"),
        ("and_andorra_la_vella", "catalan"),
        ("esp_lerida", "occitan"),
        ("fra_haute_garonne", "occitan"),
        ("esp_la_coruna", "galician"),
        ("prt_viana_do_castelo", "galician"),
        ("fra_paris", "algerian_arab"),
        ("fra_bouches_du_rhone", "algerian_arab"),
        ("esp_madrid", "moroccan_arab"),
        ("fra_paris", "moroccan_arab"),
        ("esp_murcia", "moroccan_arab"),
        ("fra_paris", "portuguese"),
        ("fra_rhone", "portuguese"),
        ("prt_lisboa", "badiu"),
        ("esp_madrid", "romanian"),
        ("esp_zaragoza", "romanian"),
        ("prt_lisboa", "romanian"),
        ("esp_madrid", "mestizo_ecuador"),
        ("esp_madrid", "mestizo_colombia"),
        ("fra_paris", "han"),
        ("esp_madrid", "han"),
        ("prt_lisboa", "han"),
        ("fra_la_reunion", "tamil"),
        ("fra_la_reunion", "comorian"),
        ("fra_mayotte", "comorian"),
        ("fra_bouches_du_rhone", "comorian"),
        ("fra_paris", "ashkenazi_jewish"),
        ("fra_pyrenees_orientales", "calo"),
        ("esp_madrid", "calo"),
        ("esp_malaga", "english"),
        ("esp_alicante", "english"),
        ("prt_faro", "english"),
        ("esp_cadiz", "gibraltarian"),
        ("fra_bas_rhin", "german"),
        ("fra_moselle", "german"),
        ("fra_bouches_du_rhone", "italian"),
        ("fra_alpes_maritimes", "italian"),
        ("fra_corse_du_sud", "italian"),
        ("fra_haute_corse", "moroccan_arab"),
    ] {
        if hierarchy.states().iter().any(|s| s.key == state) {
            assert!(mean(state, culture) > 0.004, "{culture} in {state}");
        }
    }
    // France and Spain are their regions: the Bretons are not the Provençals, the Catalans not the Andalusians.
    assert!(mean("fra_finistere", "breton") > mean("fra_var", "breton"));
    assert!(mean("fra_var", "provencal") > mean("fra_finistere", "provencal"));
    assert!(mean("esp_barcelona", "catalan") > mean("esp_sevilla", "catalan"));
    assert!(mean("esp_sevilla", "andalusian") > mean("esp_barcelona", "andalusian"));
}

#[test]
fn the_cities_of_france_spain_portugal_hold_the_peoples_they_are_known_for() {
    let hierarchy = hierarchy();
    let table = moc_map::CultureTable::load(&map_directory(), &hierarchy);
    let share_in = |name: &str, culture: &str| {
        table
            .of(province_named(&hierarchy, name).id, 2016)
            .iter()
            .find(|share| share.culture == culture)
            .map_or(0.0, |share| share.share)
    };
    for (name, culture, at_least) in [
        ("Paris", "french", 0.50),
        ("Paris", "algerian_arab", 0.03),
        ("Marseille", "provencal", 0.26),
        ("Marseille", "algerian_arab", 0.06),
        ("Lyon", "french", 0.57),
        ("Toulouse", "occitan", 0.39),
        ("Nice", "provencal", 0.41),
        ("Nantes", "breton", 0.16),
        ("Strasbourg", "alsatian", 0.38),
        ("Montpellier", "occitan", 0.37),
        ("Bordeaux", "gascon", 0.34),
        ("Lille", "picard", 0.36),
        ("Rennes", "breton", 0.32),
        ("Toulon", "provencal", 0.34),
        ("Dijon", "burgundian", 0.42),
        ("Reims", "lorrainer", 0.41),
        ("Metz", "lorrainer", 0.41),
        ("Rouen", "norman", 0.49),
        ("Caen", "norman", 0.54),
        ("Amiens", "picard", 0.51),
        ("Limoges", "occitan", 0.44),
        ("Clermont-Ferrand", "occitan", 0.37),
        ("Ajaccio", "corsican", 0.50),
        ("Bastia", "corsican", 0.49),
        ("Perpignan", "catalan", 0.24),
        ("Biarritz", "basque", 0.15),
        ("Annecy", "savoyard", 0.36),
        ("St.-Denis", "reunionnais", 0.39),
        ("St.-Denis", "tamil", 0.14),
        ("Dzaoudzi", "mahorais", 0.56),
        ("Madrid", "spanish", 0.52),
        ("Madrid", "romanian", 0.02),
        ("Barcelona (Barcelona)", "catalan", 0.42),
        ("Valencia (Valencia)", "valencian", 0.42),
        ("Seville", "andalusian", 0.62),
        ("Málaga", "andalusian", 0.54),
        ("Bilbao", "basque", 0.38),
        ("San Sebastián", "basque", 0.47),
        ("Pamplona", "navarrese", 0.37),
        ("Zaragoza", "aragonese", 0.52),
        ("Murcia", "murcian", 0.54),
        ("La Coruña", "galician", 0.63),
        ("Gibraltar", "gibraltarian", 0.53),
        ("Lisbon", "estremenho", 0.49),
        ("Lisbon", "badiu", 0.02),
        ("Porto", "minhoto", 0.58),
        ("Coimbra", "beirao", 0.62),
        ("Braga", "minhoto", 0.66),
        ("Portimão", "algarvian", 0.51),
        ("Setúbal", "estremenho", 0.43),
        ("Aaland", "alander", 0.57),
        ("Andorra", "andorran", 0.42),
    ] {
        let found = share_in(name, culture);
        assert!(found > at_least, "{culture} in {name}: {found}");
    }
}

#[test]
fn france_spain_portugal_speaks_what_it_should() {
    let hierarchy = hierarchy();
    let leader = |name: &str| -> String {
        language_mix(&hierarchy, province_named(&hierarchy, name).id)[0]
            .0
            .clone()
    };
    let speaks = |name: &str, language: &str| -> f32 {
        language_share(
            &language_mix(&hierarchy, province_named(&hierarchy, name).id),
            language,
        )
    };
    assert_eq!(leader("Paris"), "french");
    assert_eq!(leader("Madrid"), "spanish");
    assert_eq!(leader("Lisbon"), "portuguese");
    assert!(speaks("Barcelona (Barcelona)", "catalan") > 0.3);
    assert_eq!(leader("Bilbao"), "spanish");
    assert_eq!(leader("La Coruña"), "galician");
    assert_eq!(leader("Seville"), "spanish");
    assert_eq!(leader("St.-Denis"), "reunion_creole");
    assert!(speaks("Strasbourg", "alsatian") > 0.2);
    assert!(speaks("Rennes", "breton") > 0.03);
    assert!(speaks("Marseille", "arabic") > 0.05);
    assert!(speaks("Bilbao", "basque") > 0.2);
    assert!(speaks("Valencia (Valencia)", "catalan") > 0.15);
    assert!(speaks("Paris", "portuguese") > 0.01);
    assert!(speaks("Bastia", "corsican") > 0.1);
    assert!(speaks("Pamplona", "basque") > 0.05);
    assert!(speaks("Andorra", "catalan") > 0.25);
    assert!(speaks("Aaland", "swedish") > 0.8);
}

// ---------------------------------------------------------------- The British Isles and the Benelux

const BRITISH_ISLES_BENELUX: &[&str] = &["GBR", "IRL", "IMN", "JEY", "GGY", "BEL", "NLD", "LUX"];
const BRITISH_ISLES_BENELUX_NEW_PEOPLES: &[&str] = &[
    "londoner",
    "east_anglian",
    "west_country",
    "west_midlander",
    "east_midlander",
    "yorkshire",
    "lancastrian",
    "scouse",
    "northumbrian",
    "cumbrian",
    "highland_scot",
    "orcadian",
    "shetlander",
    "dubliner",
    "munster_irish",
    "connacht_irish",
    "ulster_irish",
    "gaeltacht_irish",
    "hollander",
    "brabander",
    "limburger",
    "zeelander",
    "low_saxon",
    "indo_dutch",
    "brusseler",
];
const BRITISH_ISLES_BENELUX_PEOPLES: &[&str] = &[
    "cornish",
    "dutch",
    "flemish",
    "frisian",
    "guernsey_people",
    "irish_traveller",
    "jersey_people",
    "luxembourger",
    "manx",
    "ulster_scots",
    "walloon",
];

#[test]
fn british_isles_benelux_has_every_people_on_the_map() {
    let hierarchy = hierarchy();
    let table = moc_map::CultureTable::load(&map_directory(), &hierarchy);
    let provinces: Vec<_> = provinces_of_countries(&hierarchy, BRITISH_ISLES_BENELUX)
        .into_iter()
        .filter(|&id| !table.of(id, 2016).is_empty())
        .collect();
    // 271 provinces of the United Kingdom, Ireland, the Crown dependencies, Belgium, the Netherlands and Luxembourg.
    assert!(provinces.len() > 260, "{} provinces", provinces.len());
    let mut best = std::collections::HashMap::<&str, f32>::new();
    for &id in &provinces {
        let shares = table.of(id, 2016);
        let total: f32 = shares.iter().map(|share| share.share).sum();
        assert!(
            (total - 1.0).abs() < 0.01,
            "{}: {total}",
            hierarchy.province(id).unwrap().name
        );
        for people in BRITISH_ISLES_BENELUX_NEW_PEOPLES
            .iter()
            .chain(BRITISH_ISLES_BENELUX_PEOPLES)
        {
            let share = shares
                .iter()
                .find(|share| share.culture == *people)
                .map_or(0.0, |share| share.share);
            let slot = best.entry(*people).or_insert(0.0);
            *slot = slot.max(share);
        }
    }
    for people in BRITISH_ISLES_BENELUX_NEW_PEOPLES
        .iter()
        .chain(BRITISH_ISLES_BENELUX_PEOPLES)
    {
        assert!(
            best[people] > 0.005,
            "{people} is nowhere on the map: {}",
            best[people]
        );
    }
}

#[test]
fn the_peoples_of_british_isles_benelux_are_homelands_and_not_borders() {
    let hierarchy = hierarchy();
    let table = moc_map::CultureTable::load(&map_directory(), &hierarchy);
    let mean = |state: &str, culture: &str| mean_share(&hierarchy, &table, state, 2016, culture);
    for (state, culture, at_least) in [
        ("gbr_gwynedd", "welsh", 0.51),
        ("gbr_anglesey", "welsh", 0.46),
        ("gbr_ceredigion", "welsh", 0.43),
        ("gbr_cornwall", "cornish", 0.47),
        ("gbr_orkney", "orcadian", 0.54),
        ("gbr_shetland_islands", "shetlander", 0.56),
        ("gbr_eilean_siar", "highland_scot", 0.60),
        ("gbr_highland", "highland_scot", 0.37),
        ("gbr_aberdeenshire", "scottish", 0.59),
        ("gbr_north_yorkshire", "yorkshire", 0.48),
        ("gbr_lancashire", "lancastrian", 0.63),
        ("gbr_liverpool", "scouse", 0.55),
        ("gbr_northumberland", "northumbrian", 0.56),
        ("gbr_cumbria", "cumbrian", 0.60),
        ("gbr_devon", "west_country", 0.62),
        ("gbr_norfolk", "east_anglian", 0.61),
        ("gbr_worcestershire", "west_midlander", 0.32),
        ("gbr_derbyshire", "east_midlander", 0.15),
        ("gbr_kent", "english", 0.66),
        ("gbr_tower_hamlets", "sylheti", 0.17),
        ("gbr_lambeth", "londoner", 0.34),
        ("gbr_antrim", "ulster_scots", 0.34),
        ("gbr_strabane", "irish", 0.46),
        ("gbr_down", "ulster_scots", 0.41),
        ("irl_dublin", "dubliner", 0.43),
        ("irl_cork", "munster_irish", 0.55),
        ("irl_galway", "connacht_irish", 0.41),
        ("irl_donegal", "ulster_irish", 0.39),
        ("irl_wicklow", "irish", 0.61),
        ("imn_isle_of_man", "manx", 0.36),
        ("jey_jersey", "jersey_people", 0.23),
        ("ggy_sark", "guernsey_people", 0.36),
        ("nld_friesland", "frisian", 0.43),
        ("nld_groningen", "low_saxon", 0.46),
        ("nld_noord_brabant", "brabander", 0.50),
        ("nld_limburg", "limburger", 0.50),
        ("nld_zeeland", "zeelander", 0.51),
        ("nld_noord_holland", "hollander", 0.37),
        ("nld_gelderland", "dutch", 0.44),
        ("bel_west_flanders", "flemish", 0.65),
        ("bel_antwerp", "flemish", 0.52),
        ("bel_hainaut", "walloon", 0.54),
        ("bel_liege", "walloon", 0.51),
        ("bel_flemish_brabant", "brusseler", 0.21),
        ("lux_diekirch", "luxembourger", 0.52),
    ] {
        if hierarchy.states().iter().any(|s| s.key == state) {
            let found = mean(state, culture);
            assert!(found > at_least, "{culture} in {state}: {found}");
        }
    }
    // The Irish of the Republic and of Northern Ireland are one people across a border, the Limburgers and Flemings live in two countries, the
    // Low Saxons beside Germany, and the Pakistanis, Bangladeshis, Jamaicans, Poles, Moroccans and Turks of the cities are written into them.
    for (state, culture) in [
        ("gbr_strabane", "irish"),
        ("irl_donegal", "irish"),
        ("gbr_antrim", "irish"),
        ("nld_limburg", "limburger"),
        ("bel_limburg", "limburger"),
        ("nld_overijssel", "low_saxon"),
        ("nld_drenthe", "low_saxon"),
        ("nld_gelderland", "low_saxon"),
        ("bel_east_flanders", "flemish"),
        ("lux_luxembourg", "walloon"),
        ("bel_liege", "german"),
        ("gbr_cardiff", "welsh"),
        ("gbr_wrexham", "welsh"),
        ("gbr_powys", "welsh"),
        ("gbr_monmouthshire", "welsh"),
        ("gbr_cumbria", "scottish"),
        ("gbr_northumberland", "scottish"),
        ("irl_dublin", "irish_traveller"),
        ("irl_galway", "irish_traveller"),
        ("gbr_worcestershire", "polish"),
        ("irl_dublin", "polish"),
        ("nld_noord_holland", "polish"),
        ("lux_luxembourg", "portuguese"),
        ("jey_jersey", "portuguese"),
        ("ggy_sark", "portuguese"),
        ("nld_noord_holland", "indo_dutch"),
        ("nld_noord_holland", "moroccan_arab"),
        ("bel_flemish_brabant", "moroccan_arab"),
        ("nld_zuid_holland", "turkish"),
        ("bel_antwerp", "turkish"),
        ("nld_noord_holland", "riffian"),
        ("bel_antwerp", "riffian"),
        ("bel_hainaut", "italian"),
        ("lux_luxembourg", "italian"),
        ("gbr_newham", "sylheti"),
        ("gbr_tower_hamlets", "sylheti"),
        ("gbr_worcestershire", "pahari_pothwari"),
        ("gbr_cheshire_east", "pahari_pothwari"),
        ("gbr_hertfordshire", "pahari_pothwari"),
        ("gbr_leicestershire", "gujarati"),
        ("gbr_brent", "gujarati"),
        ("gbr_lambeth", "jamaican"),
        ("gbr_lewisham", "jamaican"),
        ("gbr_hackney", "ashkenazi_jewish"),
        ("gbr_south_lanarkshire", "han"),
        ("gbr_worcestershire", "han"),
        ("gbr_ealing", "sikh_punjabi"),
        ("gbr_lambeth", "yoruba"),
        ("irl_dublin", "yoruba"),
        ("gbr_somerset", "west_country"),
        ("gbr_wrexham", "english"),
        ("gbr_dungannon", "ulster_scots"),
        ("gbr_strabane", "ulster_scots"),
        ("imn_isle_of_man", "irish"),
        ("gbr_south_lanarkshire", "irish"),
        ("gbr_bristol", "somali"),
    ] {
        if hierarchy.states().iter().any(|s| s.key == state) {
            assert!(mean(state, culture) > 0.004, "{culture} in {state}");
        }
    }
    // England is its regions and the Low Countries are theirs: the Yorkshiremen are not the Cornish, the Frisians not the Zeelanders.
    assert!(mean("gbr_north_yorkshire", "yorkshire") > mean("gbr_cornwall", "yorkshire"));
    assert!(mean("gbr_cornwall", "cornish") > mean("gbr_north_yorkshire", "cornish"));
    assert!(mean("nld_friesland", "frisian") > mean("nld_zeeland", "frisian"));
    assert!(mean("bel_hainaut", "walloon") > mean("bel_antwerp", "walloon"));
}

#[test]
fn the_cities_of_british_isles_benelux_hold_the_peoples_they_are_known_for() {
    let hierarchy = hierarchy();
    let table = moc_map::CultureTable::load(&map_directory(), &hierarchy);
    let share_in = |name: &str, culture: &str| {
        table
            .of(province_named(&hierarchy, name).id, 2016)
            .iter()
            .find(|share| share.culture == culture)
            .map_or(0.0, |share| share.share)
    };
    for (name, culture, at_least) in [
        ("London (Lambeth)", "londoner", 0.34),
        ("Birmingham (Worcestershire)", "west_midlander", 0.32),
        ("Birmingham (Worcestershire)", "pahari_pothwari", 0.08),
        ("Manchester (Cheshire East)", "lancastrian", 0.38),
        ("Leeds", "yorkshire", 0.48),
        ("Sheffield", "yorkshire", 0.36),
        ("Liverpool", "scouse", 0.55),
        ("Bristol (Bristol)", "west_country", 0.50),
        ("Newcastle", "northumbrian", 0.56),
        ("Nottingham", "east_midlander", 0.45),
        ("Leicester", "gujarati", 0.15),
        ("Leicester", "east_midlander", 0.30),
        ("Coventry", "west_midlander", 0.41),
        ("Reading", "english", 0.51),
        ("Luton", "pahari_pothwari", 0.11),
        ("Peterborough (Cambridgeshire)", "east_anglian", 0.44),
        ("Kingston upon Hull", "yorkshire", 0.60),
        ("Brighton", "english", 0.61),
        ("Plymouth", "west_country", 0.62),
        ("Norwich", "east_anglian", 0.61),
        ("Penzance", "cornish", 0.47),
        ("Carlisle", "cumbrian", 0.60),
        ("Edinburgh", "scottish", 0.58),
        ("Glasgow (South Lanarkshire)", "scottish", 0.57),
        ("Aberdeen (Aberdeenshire)", "scottish", 0.59),
        ("Dundee", "scottish", 0.63),
        ("Kirkwall", "orcadian", 0.59),
        ("Lerwick", "shetlander", 0.59),
        ("Cardiff", "welsh", 0.41),
        ("Swansea", "welsh", 0.44),
        ("Belfast", "ulster_scots", 0.34),
        ("Belfast", "irish", 0.30),
        ("Londonderry/Derry", "irish", 0.46),
        ("Dublin (Dublin)", "dubliner", 0.43),
        ("Cork", "munster_irish", 0.58),
        ("Galway", "connacht_irish", 0.55),
        ("Limerick", "munster_irish", 0.57),
        ("Dundalk", "irish", 0.60),
        ("Amsterdam", "hollander", 0.33),
        ("Amsterdam", "moroccan_arab", 0.05),
        ("The Hague", "hollander", 0.34),
        ("The Hague", "turkish", 0.05),
        ("Utrecht", "hollander", 0.40),
        ("Eindhoven", "brabander", 0.50),
        ("Groningen (Groningen)", "low_saxon", 0.48),
        ("Arnhem", "dutch", 0.44),
        ("Zwolle", "low_saxon", 0.42),
        ("Maastricht", "limburger", 0.52),
        ("Leeuwarden", "frisian", 0.47),
        ("Middelburg (Zeeland)", "zeelander", 0.56),
        ("Brussels", "brusseler", 0.21),
        ("Brussels", "moroccan_arab", 0.08),
        ("Antwerpen", "flemish", 0.52),
        ("Gent", "flemish", 0.59),
        ("Brugge", "flemish", 0.65),
        ("Liège", "walloon", 0.51),
        ("Charleroi", "walloon", 0.54),
        ("Namur", "walloon", 0.63),
        ("Hasselt", "flemish", 0.59),
        ("Luxembourg", "luxembourger", 0.32),
        ("Luxembourg", "portuguese", 0.14),
    ] {
        let found = share_in(name, culture);
        assert!(found > at_least, "{culture} in {name}: {found}");
    }
}

#[test]
fn british_isles_benelux_speaks_what_it_should() {
    let hierarchy = hierarchy();
    let leader = |name: &str| -> String {
        language_mix(&hierarchy, province_named(&hierarchy, name).id)[0]
            .0
            .clone()
    };
    let speaks = |name: &str, language: &str| -> f32 {
        language_share(
            &language_mix(&hierarchy, province_named(&hierarchy, name).id),
            language,
        )
    };
    assert_eq!(leader("London (Lambeth)"), "english");
    assert_eq!(leader("Birmingham (Worcestershire)"), "english");
    assert_eq!(leader("Edinburgh"), "english");
    assert_eq!(leader("Dublin (Dublin)"), "english");
    assert_eq!(leader("Amsterdam"), "dutch");
    assert_eq!(leader("Antwerpen"), "dutch");
    assert_eq!(leader("Liège"), "french");
    assert_eq!(leader("Luxembourg"), "luxembourgish");
    assert!(speaks("Cardiff", "welsh") > 0.05);
    assert!(speaks("Birmingham (Worcestershire)", "pahari_pothwari") > 0.03);
    assert!(speaks("Leicester", "gujarati") > 0.05);
    assert!(speaks("Galway", "irish") > 0.05);
    assert!(speaks("Leeuwarden", "frisian") > 0.3);
    assert!(speaks("Maastricht", "limburgish") > 0.3);
    assert!(speaks("Brussels", "dutch") > 0.1);
    assert!(speaks("Brussels", "french") > 0.4);
    assert!(speaks("Luxembourg", "french") > 0.15);
    assert!(speaks("Amsterdam", "arabic") > 0.02);
}

// ---------------------------------------------------------------- Central Europe

const CENTRAL_EUROPE: &[&str] = &["DEU", "AUT", "CHE", "POL", "CZE", "SVK", "HUN"];
const CENTRAL_EUROPE_NEW_PEOPLES: &[&str] = &[
    "bavarian",
    "swabian",
    "badener",
    "franconian",
    "palatine",
    "rhinelander",
    "hessian",
    "westphalian",
    "north_german",
    "brandenburger",
    "berliner",
    "saxon",
    "thuringian",
    "russian_german",
    "viennese",
    "tyrolean",
    "vorarlberger",
    "carinthian",
    "styrian",
    "burgenlander",
    "zuricher",
    "bernese",
    "basler",
    "central_swiss",
    "east_swiss",
    "valaisan",
    "palocz",
    "transdanubian",
    "alfoldi",
    "budapester",
    "masovian",
    "greater_pole",
    "lesser_pole",
    "goral",
    "mazurian",
    "pomeranian",
];
const CENTRAL_EUROPE_PEOPLES: &[&str] = &[
    "austrian",
    "czech",
    "italian_swiss",
    "kashubian",
    "moravian",
    "romand",
    "romansh",
    "silesian",
    "slovak",
    "sorbian",
    "swiss_german",
];

#[test]
fn central_europe_has_every_people_on_the_map() {
    let hierarchy = hierarchy();
    let table = moc_map::CultureTable::load(&map_directory(), &hierarchy);
    let provinces: Vec<_> = provinces_of_countries(&hierarchy, CENTRAL_EUROPE)
        .into_iter()
        .filter(|&id| !table.of(id, 2016).is_empty())
        .collect();
    // 245 provinces of Germany, Austria, Switzerland, Poland, Czechia, Slovakia and Hungary.
    assert!(provinces.len() > 240, "{} provinces", provinces.len());
    let mut best = std::collections::HashMap::<&str, f32>::new();
    for &id in &provinces {
        let shares = table.of(id, 2016);
        let total: f32 = shares.iter().map(|share| share.share).sum();
        assert!(
            (total - 1.0).abs() < 0.01,
            "{}: {total}",
            hierarchy.province(id).unwrap().name
        );
        for people in CENTRAL_EUROPE_NEW_PEOPLES
            .iter()
            .chain(CENTRAL_EUROPE_PEOPLES)
        {
            let share = shares
                .iter()
                .find(|share| share.culture == *people)
                .map_or(0.0, |share| share.share);
            let slot = best.entry(*people).or_insert(0.0);
            *slot = slot.max(share);
        }
    }
    for people in CENTRAL_EUROPE_NEW_PEOPLES
        .iter()
        .chain(CENTRAL_EUROPE_PEOPLES)
    {
        assert!(
            best[people] > 0.005,
            "{people} is nowhere on the map: {}",
            best[people]
        );
    }
}

#[test]
fn the_peoples_of_central_europe_are_homelands_and_not_borders() {
    let hierarchy = hierarchy();
    let table = moc_map::CultureTable::load(&map_directory(), &hierarchy);
    let mean = |state: &str, culture: &str| mean_share(&hierarchy, &table, state, 2016, culture);
    for (state, culture, at_least) in [
        ("deu_bayern", "bavarian", 0.31),
        ("deu_bayern", "franconian", 0.21),
        ("deu_baden_wurttemberg", "swabian", 0.26),
        ("deu_baden_wurttemberg", "badener", 0.18),
        ("deu_rheinland_pfalz", "palatine", 0.28),
        ("deu_nordrhein_westfalen", "rhinelander", 0.26),
        ("deu_nordrhein_westfalen", "westphalian", 0.24),
        ("deu_hessen", "hessian", 0.38),
        ("deu_niedersachsen", "north_german", 0.52),
        ("deu_brandenburg", "brandenburger", 0.57),
        ("deu_berlin", "berliner", 0.35),
        ("deu_sachsen", "saxon", 0.53),
        ("deu_thuringen", "thuringian", 0.62),
        ("deu_brandenburg", "sorbian", 0.009),
        ("deu_sachsen", "sorbian", 0.11),
        ("deu_schleswig_holstein", "danish", 0.02),
        ("deu_schleswig_holstein", "frisian", 0.01),
        ("aut_niederosterreich", "austrian", 0.10),
        ("aut_tirol", "tyrolean", 0.44),
        ("aut_vorarlberg", "vorarlberger", 0.39),
        ("aut_karnten", "carinthian", 0.52),
        ("aut_karnten", "slovene", 0.02),
        ("aut_steiermark", "styrian", 0.48),
        ("aut_burgenland", "burgenlander", 0.40),
        ("aut_burgenland", "croat", 0.06),
        ("che_zurich", "zuricher", 0.40),
        ("che_bern", "bernese", 0.36),
        ("che_solothurn", "basler", 0.34),
        ("che_lucerne", "central_swiss", 0.44),
        ("che_sankt_gallen", "east_swiss", 0.45),
        ("che_valais", "valaisan", 0.32),
        ("che_ticino", "italian_swiss", 0.48),
        ("che_graubunden", "romansh", 0.05),
        ("che_vaud", "romand", 0.46),
        ("che_jura", "romand", 0.48),
        ("cze_stredocesky", "czech", 0.61),
        ("cze_olomoucky", "moravian", 0.55),
        ("cze_jihomoravsky", "moravian", 0.55),
        ("cze_moravskoslezsky", "silesian", 0.04),
        ("svk_presov", "rusyn_and_lemko", 0.10),
        ("svk_nitriansky", "hungarian", 0.18),
        ("svk_kosicky", "hungarian", 0.03),
        ("hun_pest", "budapester", 0.43),
        ("hun_borsod_abauj_zemplen", "palocz", 0.50),
        ("hun_baranya", "transdanubian", 0.53),
        ("hun_bekes", "alfoldi", 0.56),
        ("hun_hajdu_bihar", "alfoldi", 0.56),
        ("hun_gyor_moson_sopron", "transdanubian", 0.51),
        ("pol_masovian", "masovian", 0.56),
        ("pol_greater_poland", "greater_pole", 0.59),
        ("pol_lesser_poland", "lesser_pole", 0.50),
        ("pol_silesian", "silesian", 0.25),
        ("pol_pomeranian", "pomeranian", 0.34),
        ("pol_pomeranian", "kashubian", 0.10),
        ("pol_warmian_masurian", "mazurian", 0.35),
        ("pol_podlachian", "belarusian", 0.01),
        ("pol_odz", "masovian", 0.21),
        ("pol_opole", "silesian", 0.16),
    ] {
        if hierarchy.states().iter().any(|s| s.key == state) {
            let found = mean(state, culture);
            assert!(found > at_least, "{culture} in {state}: {found}");
        }
    }
    // The Hungarians of Slovakia, the Slovenes of Carinthia, the Germans of Opole and the Hungarian counties, the Sorbs of Lusatia, the Poles of
    // Cieszyn Silesia are peoples across a border, and the Turks, Serbs, Italians and Ukrainians of the cities are written into them.
    for (state, culture) in [
        ("svk_banskobystricky", "hungarian"),
        ("svk_kosicky", "hungarian"),
        ("cze_moravskoslezsky", "polish"),
        ("pol_opole", "german"),
        ("aut_karnten", "slovene"),
        ("aut_burgenland", "hungarian"),
        ("hun_baranya", "german"),
        ("hun_bekes", "slovak"),
        ("hun_bekes", "romanian"),
        ("deu_brandenburg", "polish"),
        ("deu_berlin", "turkish"),
        ("deu_nordrhein_westfalen", "turkish"),
        ("deu_hessen", "turkish"),
        ("aut_niederosterreich", "serb"),
        ("che_zurich", "italian"),
        ("che_vaud", "portuguese"),
        ("cze_karlovarsky", "german"),
        ("cze_stecky", "romani"),
        ("svk_presov", "ukrainian"),
        ("pol_lublin", "ukrainian"),
        ("pol_subcarpathian", "rusyn_and_lemko"),
        ("pol_subcarpathian", "ukrainian"),
        ("svk_presov", "polish"),
        ("aut_niederosterreich", "polish"),
        ("deu_sachsen", "polish"),
        ("svk_kosicky", "romani"),
        ("hun_borsod_abauj_zemplen", "romani"),
        ("svk_kosicky", "rusyn_and_lemko"),
        ("deu_hessen", "croat"),
        ("deu_baden_wurttemberg", "italian"),
        ("deu_nordrhein_westfalen", "syrian"),
        ("deu_bayern", "turkish"),
        ("deu_niedersachsen", "russian_german"),
        ("aut_tirol", "italian"),
        ("aut_vorarlberg", "turkish"),
    ] {
        if hierarchy.states().iter().any(|s| s.key == state) {
            assert!(mean(state, culture) > 0.004, "{culture} in {state}");
        }
    }
    // Germany is its regions and so is the rest of Central Europe: the Bavarians are not the Hanoverians, the Tyroleans not the Styrians.
    assert!(mean("deu_bayern", "bavarian") > mean("deu_niedersachsen", "bavarian"));
    assert!(mean("deu_niedersachsen", "north_german") > mean("deu_bayern", "north_german"));
    assert!(mean("aut_tirol", "tyrolean") > mean("aut_steiermark", "tyrolean"));
    assert!(mean("cze_olomoucky", "moravian") > mean("cze_plzensky", "moravian"));
    assert!(mean("pol_pomeranian", "kashubian") > mean("pol_lublin", "kashubian"));
    assert!(mean("svk_nitriansky", "hungarian") > mean("svk_trenciansky", "hungarian"));
}

#[test]
fn the_cities_of_central_europe_hold_the_peoples_they_are_known_for() {
    let hierarchy = hierarchy();
    let table = moc_map::CultureTable::load(&map_directory(), &hierarchy);
    let share_in = |name: &str, culture: &str| {
        table
            .of(province_named(&hierarchy, name).id, 2016)
            .iter()
            .find(|share| share.culture == culture)
            .map_or(0.0, |share| share.share)
    };
    for (name, culture, at_least) in [
        ("Munich", "bavarian", 0.44),
        ("Munich", "turkish", 0.02),
        ("Nürnberg", "franconian", 0.46),
        ("Würzburg", "franconian", 0.62),
        ("Stuttgart", "swabian", 0.46),
        ("Stuttgart", "turkish", 0.03),
        ("Mannheim", "badener", 0.29),
        ("Freiburg", "badener", 0.54),
        ("Ulm", "swabian", 0.53),
        ("Koblenz", "palatine", 0.28),
        ("Saarbrücken", "palatine", 0.45),
        ("Frankfurt", "hessian", 0.38),
        ("Frankfurt", "turkish", 0.03),
        ("Cologne", "rhinelander", 0.47),
        ("Essen", "westphalian", 0.24),
        ("Essen", "turkish", 0.06),
        ("Dortmund", "westphalian", 0.33),
        ("Bielefeld", "westphalian", 0.50),
        ("Hanover", "north_german", 0.54),
        ("Bremen", "north_german", 0.53),
        ("Kiel", "north_german", 0.62),
        ("Hamburg", "north_german", 0.48),
        ("Berlin", "berliner", 0.35),
        ("Berlin", "turkish", 0.03),
        ("Berlin", "syrian", 0.01),
        ("Potsdam", "brandenburger", 0.61),
        ("Cottbus", "sorbian", 0.03),
        ("Rostock", "north_german", 0.63),
        ("Dresden", "saxon", 0.63),
        ("Magdeburg", "saxon", 0.61),
        ("Erfurt", "thuringian", 0.62),
        ("Vienna", "viennese", 0.39),
        ("Vienna", "serb", 0.03),
        ("Linz", "austrian", 0.57),
        ("Salzburg", "austrian", 0.53),
        ("Innsbruck", "tyrolean", 0.51),
        ("Klagenfurt", "carinthian", 0.52),
        ("Klagenfurt", "slovene", 0.02),
        ("Graz", "styrian", 0.49),
        ("Bregenz", "vorarlberger", 0.49),
        ("Eisenstadt", "burgenlander", 0.40),
        ("Zürich", "zuricher", 0.40),
        ("Basel", "basler", 0.34),
        ("Geneva", "romand", 0.43),
        ("Geneva", "portuguese", 0.04),
        ("Bern", "bernese", 0.44),
        ("Chur", "romansh", 0.05),
        ("Sion", "valaisan", 0.37),
        ("Lugano", "italian_swiss", 0.48),
        ("Luzern", "central_swiss", 0.45),
        ("Saint Gallen", "east_swiss", 0.45),
        ("Prague", "czech", 0.61),
        ("Prague", "ukrainian", 0.01),
        ("Brno", "moravian", 0.55),
        ("Ostrava", "silesian", 0.04),
        ("Ostrava", "polish", 0.02),
        ("Bratislava", "slovak", 0.60),
        ("Bratislava", "hungarian", 0.03),
        ("Košice", "slovak", 0.58),
        ("Košice", "romani", 0.04),
        ("Prešov", "rusyn_and_lemko", 0.10),
        ("Budapest", "budapester", 0.43),
        ("Budapest", "ashkenazi_jewish", 0.01),
        ("Debrecen", "alfoldi", 0.57),
        ("Szeged", "alfoldi", 0.57),
        ("Miskolc", "palocz", 0.50),
        ("Győr", "transdanubian", 0.51),
        ("Pécs", "transdanubian", 0.53),
        ("Warsaw", "masovian", 0.50),
        ("Warsaw", "ukrainian", 0.02),
        ("Kraków", "lesser_pole", 0.50),
        ("Kraków", "goral", 0.04),
        ("Łódź", "masovian", 0.21),
        ("Wrocław", "polish", 0.64),
        ("Poznań", "greater_pole", 0.60),
        ("Gdańsk", "pomeranian", 0.36),
        ("Gdańsk", "kashubian", 0.06),
        ("Szczecin", "polish", 0.66),
        ("Katowice", "silesian", 0.25),
        ("Lublin", "polish", 0.67),
        ("Białystok", "belarusian", 0.09),
        ("Olsztyn", "mazurian", 0.35),
        ("Opole", "german", 0.07),
        ("Bydgoszcz", "greater_pole", 0.36),
    ] {
        let found = share_in(name, culture);
        assert!(found > at_least, "{culture} in {name}: {found}");
    }
}

#[test]
fn central_europe_speaks_what_it_should() {
    let hierarchy = hierarchy();
    let leader = |name: &str| -> String {
        language_mix(&hierarchy, province_named(&hierarchy, name).id)[0]
            .0
            .clone()
    };
    let speaks = |name: &str, language: &str| -> f32 {
        language_share(
            &language_mix(&hierarchy, province_named(&hierarchy, name).id),
            language,
        )
    };
    assert_eq!(leader("Munich"), "german");
    assert_eq!(leader("Stuttgart"), "german");
    assert_eq!(leader("Berlin"), "german");
    assert_eq!(leader("Vienna"), "german");
    assert_eq!(leader("Zürich"), "swiss_german");
    assert_eq!(leader("Bern"), "swiss_german");
    assert_eq!(leader("Geneva"), "french");
    assert_eq!(leader("Sion"), "french");
    assert_eq!(leader("Lugano"), "italian");
    assert_eq!(leader("Prague"), "czech");
    assert_eq!(leader("Bratislava"), "slovak");
    assert_eq!(leader("Prešov"), "slovak");
    assert_eq!(leader("Budapest"), "hungarian");
    assert_eq!(leader("Warsaw"), "polish");
    assert_eq!(leader("Katowice"), "polish");
    assert!(speaks("Munich", "bavarian") > 0.2);
    assert!(speaks("Stuttgart", "alemannic") > 0.2);
    assert!(speaks("Bregenz", "alemannic") > 0.4);
    assert!(speaks("Innsbruck", "bavarian") > 0.4);
    assert!(speaks("Graz", "bavarian") > 0.3);
    assert!(speaks("Chur", "romansh") > 0.02);
    assert!(speaks("Lugano", "italian") > 0.5);
    assert!(speaks("Katowice", "silesian") > 0.1);
    assert!(speaks("Gdańsk", "kashubian") > 0.02);
    assert!(speaks("Prešov", "rusyn") > 0.05);
    assert!(speaks("Cottbus", "sorbian") > 0.02);
    assert!(speaks("Białystok", "belarusian") > 0.04);
    assert!(speaks("Klagenfurt", "slovene") > 0.02);
    assert!(speaks("Hamburg", "low_saxon") > 0.05);
    assert!(speaks("Berlin", "turkish") > 0.02);
    assert!(speaks("Berlin", "arabic") > 0.02);
    assert!(speaks("Vienna", "serbian") > 0.02);
    assert!(speaks("Bratislava", "hungarian") > 0.03);
    assert!(speaks("Eisenstadt", "croatian") > 0.03);
    assert!(speaks("Opole", "german") > 0.04);
    assert!(speaks("Geneva", "portuguese") > 0.02);
}

// ---------------------------------------------------------------- The last provinces

const LAST_PEOPLES: &[&str] = &[
    "mauritian_creole",
    "mauritian_muslim",
    "indo_mauritian",
    "franco_mauritian",
    "sino_mauritian",
    "rodriguan",
    "seychellois",
    "antarctic_researcher",
    "parsi",
    "dom",
    "besermyan",
    "chu_ru",
    "anu",
    "caldoche_and_other_european",
    "czechoslovak",
    "cayuga",
    "tuscarora",
    "bonairean_statian_and_saban",
    "monegasque",
    "liechtensteiner",
];

#[test]
fn every_land_province_on_earth_has_2016_peoples_and_every_last_people_is_on_the_map() {
    let hierarchy = hierarchy();
    let table = moc_map::CultureTable::load(&map_directory(), &hierarchy);
    let mut best = std::collections::HashMap::<&str, f32>::new();
    let mut land = 0;
    for province in hierarchy.provinces().iter().filter(|p| !p.is_water) {
        land += 1;
        let shares = table.of(province.id, 2016);
        assert!(
            shares
                .iter()
                .any(|share| share.culture != moc_map::cultures::FALLBACK),
            "{} is unwritten",
            province.name
        );
        let total: f32 = shares.iter().map(|share| share.share).sum();
        assert!((total - 1.0).abs() < 0.01, "{}: {total}", province.name);
        for people in LAST_PEOPLES {
            let share = shares
                .iter()
                .find(|share| share.culture == *people)
                .map_or(0.0, |share| share.share);
            let slot = best.entry(*people).or_insert(0.0);
            *slot = slot.max(share);
        }
    }
    assert!(land > 10_000, "{land} land provinces");
    for people in LAST_PEOPLES {
        assert!(
            best[people] > 0.005,
            "{people} is nowhere on the map: {}",
            best[people]
        );
    }
}

#[test]
fn the_last_small_countries_are_their_own_peoples() {
    let hierarchy = hierarchy();
    let table = moc_map::CultureTable::load(&map_directory(), &hierarchy);
    let mean = |state: &str, culture: &str| mean_share(&hierarchy, &table, state, 2016, culture);
    for (state, culture, at_least) in [
        ("mus_flacq", "indo_mauritian", 0.60),
        ("mus_riviere_du_rempart", "indo_mauritian", 0.60),
        ("mus_riviere_noire", "mauritian_creole", 0.45),
        ("mus_grand_port", "mauritian_creole", 0.28),
        ("mus_port_louis_city", "mauritian_muslim", 0.18),
        ("mus_curepipe", "franco_mauritian", 0.07),
        ("mus_plaines_wilhems", "sino_mauritian", 0.03),
        ("mus_rodrigues", "rodriguan", 0.90),
        ("syc_port_glaud", "seychellois", 0.80),
        ("syc_la_digue_and_inner_islands", "seychellois", 0.85),
        ("socotra", "soqotri", 0.85),
        ("kas_kashmir", "ladakhi", 0.40),
        ("kab_baykonur_lease_in_qyzylorda", "russian", 0.65),
        ("atf_archipel_des_kerguelen", "french", 0.50),
        ("clp_clipperton_island", "french", 0.75),
        ("pga_spratly_islands", "viet", 0.35),
    ] {
        let found = mean(state, culture);
        assert!(found > at_least, "{culture} in {state}: {found}");
    }
    // The creoles of Mauritius are not the Indo-Mauritians of the north, and the Seychellois are not
    // the Mauritians.
    assert!(mean("mus_riviere_noire", "mauritian_creole") > mean("mus_flacq", "mauritian_creole"));
    assert!(mean("mus_flacq", "indo_mauritian") > mean("mus_riviere_noire", "indo_mauritian"));
    assert!(mean("mus_flacq", "seychellois") < 0.001);
}

#[test]
fn antarctica_is_its_stations_and_the_research_community() {
    let hierarchy = hierarchy();
    let table = moc_map::CultureTable::load(&map_directory(), &hierarchy);
    let share_in = |name: &str, culture: &str| {
        table
            .of(province_named(&hierarchy, name).id, 2016)
            .iter()
            .find(|share| share.culture == culture)
            .map_or(0.0, |share| share.share)
    };
    for (name, culture, at_least) in [
        ("McMurdo Station", "yankee", 0.2),
        ("McMurdo Station", "new_zealander", 0.05),
        ("Amundsen–Scott South Pole Station", "midwesterner", 0.2),
        ("Vostok Station", "russian", 0.8),
        ("Mirny Station", "russian", 0.8),
        ("Rothera Station", "english", 0.65),
        ("Casey Station", "australian", 0.75),
        ("Dumont d'Urville Station", "french", 0.8),
        ("Concordia Research Station", "italian", 0.35),
        ("Concordia Research Station", "french", 0.4),
        ("Zhongshan Station", "han", 0.8),
        ("Maitri Station", "hindi", 0.75),
        ("Showa Station", "japanese", 0.8),
        ("Esperanza Base", "argentine", 0.9),
        ("Base Presidente Montalva", "chilote", 0.1),
        ("Neumayer Station III", "german", 0.75),
        ("Troll Station", "norwegian", 0.75),
        ("Antarctica 1", "antarctic_researcher", 0.99),
        ("Peter I Island", "antarctic_researcher", 0.99),
        (
            "Heard Island and McDonald Islands 1",
            "antarctic_researcher",
            0.75,
        ),
    ] {
        let found = share_in(name, culture);
        assert!(found > at_least, "{culture} in {name}: {found}");
    }
}

#[test]
fn the_last_provinces_speak_what_they_should() {
    let hierarchy = hierarchy();
    let leader = |name: &str| -> String {
        language_mix(&hierarchy, province_named(&hierarchy, name).id)[0]
            .0
            .clone()
    };
    let speaks = |name: &str, language: &str| -> f32 {
        language_share(
            &language_mix(&hierarchy, province_named(&hierarchy, name).id),
            language,
        )
    };
    assert_eq!(leader("Port Louis"), "mauritian_creole");
    assert_eq!(leader("Flacq 1"), "mauritian_creole");
    assert_eq!(leader("Rodrigues 1"), "mauritian_creole");
    assert_eq!(leader("Victoria (Port Glaud)"), "seychellois_creole");
    assert_eq!(leader("Socotra"), "soqotri");
    assert_eq!(leader("Baykonur lease in Qyzylorda 1"), "russian");
    assert_eq!(leader("McMurdo Station"), "english");
    assert_eq!(leader("Vostok Station"), "russian");
    assert_eq!(leader("Mirny Station"), "russian");
    assert_eq!(leader("Zhongshan Station"), "chinese");
    assert!(speaks("Flacq 1", "bhojpuri") > 0.15);
    assert!(speaks("Port Louis", "urdu") > 0.02);
    assert!(speaks("Curepipe", "french") > 0.04);
    assert!(speaks("Victoria (Port Glaud)", "english") > 0.03);
    assert!(speaks("Baykonur lease in Qyzylorda 1", "kazakh") > 0.1);
    assert!(speaks("Antarctica 1", "english") > 0.5);
    assert!(speaks("Concordia Research Station", "italian") > 0.3);
}

// ---------------------------------------------------------------- Peoples that live in many countries

#[test]
fn the_peoples_that_live_in_many_countries_are_present_in_each_of_them() {
    let hierarchy = hierarchy();
    let table = moc_map::CultureTable::load(&map_directory(), &hierarchy);
    let best = |country: &str, culture: &str| -> f32 {
        provinces_of_countries(&hierarchy, &[country])
            .into_iter()
            .map(|id| {
                table
                    .of(id, 2016)
                    .iter()
                    .find(|share| share.culture == culture)
                    .map_or(0.0, |share| share.share)
            })
            .fold(0.0, f32::max)
    };
    for (country, culture, at_least) in [
        ("ROU", "romani", 0.0403),
        ("BGR", "romani", 0.0806),
        ("HUN", "romani", 0.0795),
        ("SVK", "romani", 0.0752),
        ("SRB", "romani", 0.0455),
        ("TUR", "romani", 0.0206),
        ("GRC", "romani", 0.0204),
        ("UKR", "romani", 0.0064),
        ("RUS", "romani", 0.0016),
        ("USA", "romani", 0.003),
        ("ARG", "romani", 0.0063),
        ("ITA", "romani", 0.0009),
        ("GBR", "romani", 0.125),
        ("DEU", "romani", 0.0003),
        ("FRA", "romani", 0.0005),
        ("ESP", "romani", 0.0021),
        ("POL", "romani", 0.0032),
        ("CZE", "romani", 0.0172),
        ("MKD", "romani", 0.1414),
        ("CAN", "romani", 0.0026),
        ("ESP", "calo", 0.0137),
        ("PRT", "calo", 0.0027),
        ("FRA", "calo", 0.0242),
        ("BRA", "calo", 0.0016),
        ("FIN", "calo", 0.0023),
        ("DEU", "sinti_manouche", 0.0018),
        ("FRA", "sinti_manouche", 0.0088),
        ("ITA", "sinti_manouche", 0.0006),
        ("NLD", "sinti_manouche", 0.0007),
        ("AUT", "sinti_manouche", 0.0003),
        ("BEL", "sinti_manouche", 0.0006),
        ("CHE", "sinti_manouche", 0.0004),
        ("GBR", "romanichal", 0.006),
        ("TUR", "kurd", 0.4604),
        ("IRN", "kurd", 0.4406),
        ("IRQ", "kurd", 0.4543),
        ("SYR", "kurd", 0.3024),
        ("DEU", "kurd", 0.0142),
        ("FRA", "kurd", 0.0058),
        ("SWE", "kurd", 0.0123),
        ("NLD", "kurd", 0.002),
        ("GBR", "kurd", 0.1247),
        ("LBN", "kurd", 0.0138),
        ("RUS", "kurd", 0.003),
        ("AUT", "kurd", 0.0047),
        ("IRQ", "yazidi", 0.2884),
        ("DEU", "yazidi", 0.0131),
        ("ARM", "yazidi", 0.0445),
        ("GEO", "yazidi", 0.0052),
        ("RUS", "yazidi", 0.0028),
        ("SWE", "yazidi", 0.0003),
        ("SYR", "yazidi", 0.0252),
        ("ISR", "ashkenazi_jewish", 0.228),
        ("FRA", "ashkenazi_jewish", 0.0056),
        ("GBR", "ashkenazi_jewish", 0.1244),
        ("RUS", "ashkenazi_jewish", 0.005),
        ("ARG", "ashkenazi_jewish", 0.0055),
        ("DEU", "ashkenazi_jewish", 0.0056),
        ("AUS", "ashkenazi_jewish", 0.0035),
        ("BRA", "ashkenazi_jewish", 0.0005),
        ("ZAF", "ashkenazi_jewish", 0.0041),
        ("UKR", "ashkenazi_jewish", 0.0052),
        ("HUN", "ashkenazi_jewish", 0.0112),
        ("MEX", "ashkenazi_jewish", 0.0005),
        ("NLD", "ashkenazi_jewish", 0.004),
        ("BEL", "ashkenazi_jewish", 0.0076),
        ("CHE", "ashkenazi_jewish", 0.0033),
        ("ISR", "sephardi_jewish", 0.0845),
        ("FRA", "sephardi_jewish", 0.0114),
        ("USA", "sephardi_jewish", 0.0013),
        ("CAN", "sephardi_jewish", 0.0031),
        ("GBR", "sephardi_jewish", 0.1245),
        ("ARG", "sephardi_jewish", 0.0009),
        ("ITA", "sephardi_jewish", 0.0012),
        ("TUR", "sephardi_jewish", 0.0005),
        ("BRA", "sephardi_jewish", 0.0002),
        ("MEX", "sephardi_jewish", 0.0001),
        ("MAR", "sephardi_jewish", 0.0002),
        ("ESP", "sephardi_jewish", 0.0002),
        ("GRC", "sephardi_jewish", 0.0006),
        ("ISR", "mizrahi_jewish", 0.1255),
        ("USA", "mizrahi_jewish", 0.0006),
        ("FRA", "mizrahi_jewish", 0.0003),
        ("GBR", "mizrahi_jewish", 0.1244),
        ("IRN", "mizrahi_jewish", 0.0003),
        ("CAN", "mizrahi_jewish", 0.0006),
        ("AUS", "mizrahi_jewish", 0.0003),
        ("CHE", "romansh", 0.0374),
        ("FRA", "occitan", 0.3185),
        ("ITA", "occitan", 0.0148),
        ("ESP", "occitan", 0.0147),
        ("ESP", "basque", 0.3403),
        ("FRA", "basque", 0.2213),
        ("ARG", "basque", 0.0014),
        ("URY", "basque", 0.0043),
        ("CHL", "basque", 0.0015),
        ("MEX", "basque", 0.0002),
        ("VEN", "basque", 0.0009),
    ] {
        let found = best(country, culture);
        assert!(found > at_least, "{culture} in {country}: {found}");
    }
    // The Romansh are Swiss, with a few in Zürich: they are not in Austria or Germany.
    assert!(best("AUT", "romansh") < 0.0005);
    assert!(best("DEU", "romansh") < 0.0005);
    // The Kurds of Armenia are a few thousand and the Yazidis of Armenia are the people who live there.
    assert!(best("ARM", "kurd") < 0.02);
    assert!(best("ARM", "yazidi") > 0.01);
    // The Yazidis are not in Turkey any more, and the Gitanos are not written as Romanians' Roma.
    assert!(best("TUR", "yazidi") < 0.003);
}

#[test]
fn the_peoples_that_live_in_many_countries_have_their_homelands() {
    let hierarchy = hierarchy();
    let table = moc_map::CultureTable::load(&map_directory(), &hierarchy);
    let mean = |state: &str, culture: &str| mean_share(&hierarchy, &table, state, 2016, culture);
    for (state, culture, at_least) in [
        ("irq_arbil", "kurd", 0.6),
        ("irq_dihok", "kurd", 0.6),
        ("irn_kermanshah", "kurd", 0.4),
        ("tur_diyarbakir", "kurd", 0.5),
        ("irq_ninawa", "yazidi", 0.03),
        ("che_graubunden", "romansh", 0.03),
        ("esp_sevilla", "calo", 0.005),
        ("fra_pyrenees_orientales", "calo", 0.01),
        ("svk_kosicky", "romani", 0.05),
        ("hun_borsod_abauj_zemplen", "romani", 0.05),
        ("fra_pyrenees_atlantiques", "basque", 0.1),
        ("ita_cuneo", "occitan", 0.01),
        ("isr_hamerkaz", "ashkenazi_jewish", 0.2),
    ] {
        if hierarchy.states().iter().any(|s| s.key == state) {
            let found = mean(state, culture);
            assert!(found > at_least, "{culture} in {state}: {found}");
        }
    }
    // The Romansh valleys are a small part of Graubünden and not a third of it.
    assert!(mean("che_graubunden", "romansh") < 0.15);
    // The Jews of France are mostly Sephardi, the Jews of Britain mostly Ashkenazi.
    assert!(mean("fra_paris", "sephardi_jewish") > mean("fra_paris", "ashkenazi_jewish"));
    assert!(mean("gbr_hackney", "ashkenazi_jewish") > mean("gbr_hackney", "sephardi_jewish"));
}

#[test]
fn the_peoples_that_live_in_many_countries_speak_what_they_should() {
    let hierarchy = hierarchy();
    let speaks = |name: &str, language: &str| -> f32 {
        language_share(
            &language_mix(&hierarchy, province_named(&hierarchy, name).id),
            language,
        )
    };
    assert!(speaks("Irbil", "sorani") > 0.5);
    assert!(speaks("Diyarbakır", "kurmanji") > 0.3);
    assert!(speaks("Kermanshah", "southern_kurdish") > 0.3);
    assert!(speaks("Duhok", "kurmanji") > 0.5);
    assert!(speaks("Sanandaj", "sorani") > 0.5);
    assert!(speaks("Hanover", "kurmanji") > 0.003);
    assert!(speaks("Paris", "hebrew") > 0.003);
    assert!(speaks("Perpignan", "calo") > 0.002);
    assert!(speaks("Košice", "romani") > 0.02);
    assert!(speaks("Bilbao", "basque") > 0.1);
}

/// Every Latino people of the United States, as the map writes them.
const LATINO_PEOPLES: [&str; 14] = [
    "mexican_american",
    "tejano",
    "hispano",
    "puerto_rican",
    "cuban_american",
    "dominican_american",
    "central_american",
    "salvadoran_american",
    "guatemalan_american",
    "honduran_american",
    "colombian_american",
    "ecuadorian_american",
    "peruvian_american",
    "venezuelan_american",
];

#[test]
fn latino_america_is_in_every_state_and_not_only_on_the_border() {
    let hierarchy = hierarchy();
    let table = moc_map::CultureTable::load(&map_directory(), &hierarchy);
    let latino = |id: moc_map::ProvinceId| -> f32 {
        table
            .of(id, 2016)
            .iter()
            .filter(|share| LATINO_PEOPLES.contains(&share.culture.as_str()))
            .map(|share| share.share)
            .sum()
    };

    // The Florida panhandle, which the first pass left with no Spanish speakers at all, and the
    // other places where the Latino peoples had been written out of the map.
    for (name, at_least) in [
        ("Panama City (Florida)", 0.035),
        ("Pensacola", 0.03),
        ("Birmingham (Alabama)", 0.03),
        ("Charlotte", 0.08),
        ("Atlanta", 0.08),
        ("Des Moines", 0.05),
        ("Columbus (Ohio)", 0.03),
        ("Seattle", 0.05),
    ] {
        let id = province_named(&hierarchy, name).id;
        assert!(
            latino(id) >= at_least,
            "{name} should be at least {:.0}% Latino, is {:.1}%",
            at_least * 100.0,
            latino(id) * 100.0
        );
    }

    // States hold a Latino population near their real size in 2016. This is the mean over provinces,
    // not over people, and Texas and California have many empty provinces and few crowded ones, so the
    // margin is wide; the people-weighted figures are the census's, which the rows were written to.
    for (state, real) in [
        ("usa_california", 0.389),
        ("usa_texas", 0.391),
        ("usa_new_mexico", 0.485),
        ("usa_new_york", 0.189),
        ("usa_alabama", 0.041),
        ("usa_ohio", 0.037),
        ("usa_virginia", 0.092),
        ("usa_washington", 0.122),
    ] {
        let provinces = provinces_of(&hierarchy, state);
        let mean = provinces.iter().map(|&id| latino(id)).sum::<f32>() / provinces.len() as f32;
        assert!(
            (mean - real).abs() < 0.16,
            "`{state}` should be about {:.0}% Latino, is {:.0}%",
            real * 100.0,
            mean * 100.0
        );
    }

    // The peoples of Central and South America are their own peoples, not one.
    let mut found = std::collections::BTreeSet::new();
    for province in hierarchy.provinces() {
        for share in table.of(province.id, 2016) {
            if share.share >= 0.015 {
                found.insert(share.culture.clone());
            }
        }
    }
    for people in [
        "salvadoran_american",
        "guatemalan_american",
        "honduran_american",
        "colombian_american",
        "ecuadorian_american",
        "peruvian_american",
        "venezuelan_american",
    ] {
        assert!(found.contains(people), "`{people}` is 1.5% of no province");
    }
}

#[test]
fn spanish_is_spoken_where_the_latino_peoples_live() {
    let hierarchy = hierarchy();
    let panama_city = province_named(&hierarchy, "Panama City (Florida)").id;
    let mix = language_mix(&hierarchy, panama_city);
    assert!(
        language_share(&mix, "spanish") > 0.008,
        "Panama City, Florida has Spanish speakers"
    );
    // A Salvadoran or Guatemalan American speaks Spanish and English, like the other Latino peoples.
    let miami = province_named(&hierarchy, "Miami").id;
    assert!(language_share(&language_mix(&hierarchy, miami), "spanish") > 0.2);
}

#[test]
fn the_shipped_sub_province_map_lies_inside_the_provinces_it_cuts_up() {
    let hierarchy = hierarchy();
    let provinces = raster(&hierarchy);
    let table = moc_map::SubprovinceTable::load(&map_directory(), &hierarchy, &provinces);
    // A starter map of the big cities, cut out of the provinces they stand in.
    assert!(table.subs().len() > 1000, "{}", table.subs().len());
    let sub_raster = table.raster().expect("the sub-province image loads");
    assert_eq!(
        (sub_raster.width(), sub_raster.height()),
        (provinces.width(), provinces.height())
    );
    // Nothing is painted outside its own province, so the two maps cannot disagree about who owns a pixel.
    assert!(
        table.stray_pixels().is_empty(),
        "{:?}",
        &table.stray_pixels()[..table.stray_pixels().len().min(5)]
    );
    // A province that has been cut up has at least two parts, which between them are all of it.
    let mut cut = 0;
    for (id, shape) in provinces.shapes().iter().enumerate() {
        let province = moc_map::ProvinceId(id as u32);
        let parts = table.in_province(province);
        if parts.is_empty() {
            assert_eq!(table.count_in(province), 1);
            continue;
        }
        cut += 1;
        assert!(
            parts.len() >= 2,
            "province {id} has {} sub-provinces",
            parts.len()
        );
        let covered: u32 = parts
            .iter()
            .filter_map(|&sub| sub_raster.shape(moc_map::ProvinceId(sub as u32)))
            .map(|part| part.pixels)
            .sum();
        assert_eq!(covered, shape.pixels, "province {id} is not all covered");
    }
    assert!(cut > 500, "{cut}");
}

#[test]
fn indiana_s_big_cities_are_big_and_its_small_ones_small() {
    // A stale population table once put 2.4 million people in Richmond and 21,000 in Indianapolis,
    // and more in Fort Wayne than in Indianapolis. Indianapolis is Indiana's metropolis, Fort Wayne
    // its second city, and Richmond a town of about 35,000.
    let hierarchy = hierarchy();
    let population = moc_map::PopulationTable::load(&map_directory(), &hierarchy)
        .expect("the shipped population table must load");
    let of = |name: &str| u64::from(population.get(2016, province_named(&hierarchy, name).id));

    let (indianapolis, fort_wayne, richmond) =
        (of("Indianapolis"), of("Fort Wayne"), of("Richmond"));
    assert!(
        (1_500_000..=2_500_000).contains(&indianapolis),
        "Indianapolis metro is about two million, not {indianapolis}"
    );
    assert!(
        (300_000..=600_000).contains(&fort_wayne),
        "Fort Wayne metro is about 430,000, not {fort_wayne}"
    );
    assert!(
        richmond < 400_000,
        "Richmond, Indiana is a small town, not {richmond}"
    );
    assert!(
        indianapolis > 3 * fort_wayne,
        "Indianapolis is far bigger than Fort Wayne"
    );
}

#[test]
fn monaco_and_liechtenstein_are_provinces_of_their_own_with_their_own_peoples() {
    let hierarchy = hierarchy();
    let table = moc_map::CultureTable::load(&map_directory(), &hierarchy);
    let population = moc_map::PopulationTable::load(&map_directory(), &hierarchy)
        .expect("the shipped population table must load");
    let share = |name: &str, culture: &str| {
        let province = province_named(&hierarchy, name);
        table
            .of(province.id, 2016)
            .iter()
            .find(|share| share.culture == culture)
            .map_or(0.0, |share| share.share)
    };
    let people = |name: &str| u64::from(population.get(2016, province_named(&hierarchy, name).id));

    assert!(
        (30_000..=50_000).contains(&people("Monaco")),
        "Monaco has about 38,000 people"
    );
    assert!(
        (30_000..=50_000).contains(&people("Liechenstein")),
        "Liechtenstein has about 37,000 people"
    );
    assert!(
        share("Monaco", "monegasque") > 0.15,
        "a fifth of Monaco is Monégasque"
    );
    assert!(
        share("Liechenstein", "liechtensteiner") > 0.6,
        "two thirds of Liechtenstein"
    );
    assert_eq!(
        share("Nice", "monegasque"),
        0.0,
        "the Monégasques are no longer written into Nice"
    );
}

#[test]
fn lower_michigan_has_its_cities_and_no_empty_provinces() {
    let hierarchy = hierarchy();
    let population = moc_map::PopulationTable::load(&map_directory(), &hierarchy)
        .expect("the shipped population table must load");
    let people = |name: &str| u64::from(population.get(2016, province_named(&hierarchy, name).id));

    for (name, at_least, at_most) in [
        ("Detroit", 3_500_000, 5_500_000),
        ("Lansing", 250_000, 600_000),
        ("Flint & Saginaw", 400_000, 800_000),
        ("Kalamazoo & Battle Creek", 200_000, 500_000),
        ("Grand Rapids", 400_000, 1_100_000),
    ] {
        let found = people(name);
        assert!(
            (at_least..=at_most).contains(&found),
            "{name} should hold {at_least} to {at_most} people, not {found}"
        );
    }
    // Every province in the table is painted: the map once kept rows for provinces drawn over.
    let raster = moc_map::ProvinceRaster::load(
        &map_directory().join(moc_map::definitions::PROVINCE_IMAGE),
        &hierarchy,
    )
    .expect("the province map must load");
    let empty: Vec<&str> = hierarchy
        .provinces()
        .iter()
        .filter(|province| {
            raster
                .shape(province.id)
                .is_none_or(|shape| shape.pixels == 0)
        })
        .map(|province| province.name.as_str())
        .collect();
    assert!(empty.is_empty(), "provinces with no pixels: {empty:?}");
}
