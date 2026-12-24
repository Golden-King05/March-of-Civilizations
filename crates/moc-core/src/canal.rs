//! The canals standing in the world: where each runs, when it opened and how many run it.
//!
//! A canal is a building (subtype: ship canal or barge canal) standing in every province its route crosses, and
//! nothing about it is saved besides those buildings: the routes are data (`assets/map/canals.csv`), and which canal
//! a province's building belongs to follows from them.

/// The building one unit of which this many people work, as `buildings.csv` has it.
pub const WORKERS_PER_BUILDING: u32 = 100;

/// A province has a stretch of a canal only if at least this many points along the route fall in it (they are about
/// two kilometres apart): a route that clips a corner is not the province's canal.
const LEAST_POINTS: u32 = 3;

/// The spacing of the points a route is read at, in degrees.
const STEP: f32 = 0.02;

/// What one leg of a route runs through, which says how it looks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Leg {
    /// A dug channel between banks.
    Dug,
    /// Open water: a lake, river or bay the canal runs through.
    Open,
    /// A deep cutting through high ground.
    Cut,
    /// A small lake the canal widens into.
    Pool,
}

/// The chief locks in one place.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Lock {
    pub at: [f32; 2],
    /// How many steps the ship climbs there.
    pub chambers: u32,
}

/// One canal.
#[derive(Debug, Clone, PartialEq)]
pub struct Canal {
    pub key: String,
    pub name: String,
    /// The building subtype it is: a ship canal or a barge canal, by its key among the goods.
    pub subtype: String,
    /// The ground it is cut through, which says how its banks look.
    pub banks: String,
    pub opened: i32,
    pub workers: u32,
    /// Longitude and latitude of the way it runs, from one end to the other.
    pub route: Vec<[f32; 2]>,
    /// What each leg of the route runs through: one fewer than the points.
    pub legs: Vec<Leg>,
    pub locks: Vec<Lock>,
}

impl Canal {
    /// The provinces it crosses, in order from the first end, and how many canal buildings stand in each: its people
    /// shared by the length in each, at least one building to a province. `province_at` says what lies at a point.
    pub fn stretches(&self, province_at: impl Fn([f32; 2]) -> Option<u32>) -> Vec<(u32, u32)> {
        let mut points: Vec<(u32, u32)> = Vec::new();
        for pair in self.route.windows(2) {
            let [a, b] = [pair[0], pair[1]];
            let steps = ((b[0] - a[0]).abs().max((b[1] - a[1]).abs()) / STEP)
                .ceil()
                .max(1.0) as u32;
            for i in 0..steps {
                let t = i as f32 / steps as f32;
                let at = [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t];
                let Some(province) = province_at(at) else {
                    continue;
                };
                match points.iter_mut().find(|(known, _)| *known == province) {
                    Some((_, count)) => *count += 1,
                    None => points.push((province, 1)),
                }
            }
        }
        // A canal too short to give any province its few points still stands where most of it is.
        let most = points.iter().map(|&(_, count)| count).max().unwrap_or(0);
        points.retain(|&(_, count)| count >= LEAST_POINTS.min(most));
        let total: u32 = points.iter().map(|&(_, count)| count).sum();
        let buildings = f64::from(self.workers) / f64::from(WORKERS_PER_BUILDING);
        points
            .into_iter()
            .map(|(province, count)| {
                let share = buildings * f64::from(count) / f64::from(total);
                (province, (share.round() as u32).max(1))
            })
            .collect()
    }

    /// The point half way along the route.
    pub fn middle(&self) -> [f32; 2] {
        let length = |pair: &[[f32; 2]]| (pair[1][0] - pair[0][0]).hypot(pair[1][1] - pair[0][1]);
        let mut left = self.route.windows(2).map(length).sum::<f32>() / 2.0;
        for pair in self.route.windows(2) {
            let step = length(pair);
            if left <= step && step > 0.0 {
                let t = left / step;
                return [
                    pair[0][0] + (pair[1][0] - pair[0][0]) * t,
                    pair[0][1] + (pair[1][1] - pair[0][1]) * t,
                ];
            }
            left -= step;
        }
        self.route.first().copied().unwrap_or_default()
    }
}

/// Reads `canals.csv`. A route is `longitude latitude` points separated by semicolons; `~`, `^` or `o` before a
/// point says the leg ending there is open water, a deep cutting or a small lake. Locks are `longitude latitude
/// chambers`, separated by semicolons.
pub fn parse(text: &str) -> Result<Vec<Canal>, String> {
    let mut lines = text
        .lines()
        .enumerate()
        .filter(|(_, line)| !line.trim().is_empty() && !line.starts_with('#'));
    lines.next();
    lines
        .map(|(number, line)| {
            let bad = |what: &str| format!("canals.csv line {}: {what}", number + 1);
            let fields: Vec<&str> = line.trim().split(',').collect();
            let [key, name, subtype, banks, opened, workers, route, locks] = fields[..] else {
                return Err(bad("expected eight columns"));
            };
            let number = |text: &str, what: &str| text.parse::<f32>().map_err(|_| bad(what));
            let mut points = Vec::new();
            let mut legs = Vec::new();
            for point in route.split(';') {
                let point = point.trim();
                let (leg, point) = match point.split_at_checked(1) {
                    Some(("~", rest)) => (Leg::Open, rest),
                    Some(("^", rest)) => (Leg::Cut, rest),
                    Some(("o", rest)) => (Leg::Pool, rest),
                    _ => (Leg::Dug, point),
                };
                let (x, y) = point
                    .split_once(' ')
                    .ok_or_else(|| bad("a point needs two numbers"))?;
                if !points.is_empty() {
                    legs.push(leg);
                }
                points.push([number(x, "longitude")?, number(y, "latitude")?]);
            }
            if points.len() < 2 {
                return Err(bad("a route needs two points"));
            }
            let locks = locks
                .split(';')
                .filter(|lock| !lock.trim().is_empty())
                .map(|lock| {
                    let mut parts = lock.split_whitespace();
                    let (Some(x), Some(y), Some(n)) = (parts.next(), parts.next(), parts.next())
                    else {
                        return Err(bad("a lock needs two numbers and its chambers"));
                    };
                    Ok(Lock {
                        at: [number(x, "longitude")?, number(y, "latitude")?],
                        chambers: n.parse().map_err(|_| bad("chambers"))?,
                    })
                })
                .collect::<Result<Vec<Lock>, String>>()?;
            Ok(Canal {
                key: key.to_owned(),
                name: name.to_owned(),
                subtype: subtype.to_owned(),
                banks: banks.to_owned(),
                opened: opened.parse().map_err(|_| bad("year"))?,
                workers: workers.parse().map_err(|_| bad("workers"))?,
                route: points,
                legs,
                locks,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEXT: &str = "# note\ncanal,name,building_subtype,banks,opened,workers,route,locks\n\
                        x,X Canal,ship_canal,desert,1869,1000,0 0;3 0;~4 0,1 0 3;2 0 1\n";

    #[test]
    fn a_route_is_shared_among_the_provinces_it_crosses() {
        let canal = parse(TEXT).unwrap().remove(0);
        assert_eq!(canal.legs, [Leg::Dug, Leg::Open]);
        assert_eq!(
            canal.locks.iter().map(|l| l.chambers).collect::<Vec<_>>(),
            [3, 1]
        );
        assert_eq!(
            (canal.opened, canal.workers, canal.route.len()),
            (1869, 1000, 3)
        );
        // Three degrees in one province and one in the next: the people go with the length.
        let stretches = canal.stretches(|at| Some(u32::from(at[0] >= 3.0)));
        assert_eq!(stretches.len(), 2);
        assert_eq!(stretches[0].0, 0);
        assert!(stretches[0].1 > stretches[1].1);
        assert!((9..=11).contains(&(stretches[0].1 + stretches[1].1)));
        // A clipped corner is not the province's canal, and the middle is half way along.
        let clipped = canal.stretches(|at| Some(u32::from(at[0] < 0.03)));
        assert_eq!(clipped.len(), 1);
        assert_eq!(canal.middle(), [2.0, 0.0]);
    }

    #[test]
    fn a_bad_line_says_where() {
        let error = parse("head\nx,X,ship_canal,desert,soon,1,0 0;1 1,\n").unwrap_err();
        assert!(error.contains("line 2"), "{error}");
    }
}
