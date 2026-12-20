//! The pictures behind the title screen: public-domain paintings from across the centuries, one after another.
//!
//! The pictures and what to say about them live in `assets/paintings`: `paintings.tsv` lists, a line to each, the file,
//! the title, the artist, the year and the Wikipedia page, and the files are the paintings themselves. A new one is a
//! new line and a new file.
//!
//! A painting is read and decoded off the main thread, so the menu never stalls on it, and then fades in over the one
//! before. Every dozen seconds the next comes up, in an order shuffled afresh each time the game starts. In the
//! bottom right corner are its name and its painter; clicking them opens its page.

use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::time::Duration;

use egui::{Color32, Rect, pos2, vec2};
use moc_core::tr;

/// How long each painting stays up before the next begins to fade in.
const SECONDS_EACH: f64 = 12.0;
/// How long the fade between two takes.
const FADE: f64 = 2.0;
/// How long a painting stays after the menu comes back, whatever time it has been up.
const HOLD_AFTER_MENU: f64 = 8.0;
/// How far a painting slowly drifts in while it is up: it grows by this much of its size over its time on screen.
const DRIFT_ZOOM: f32 = 0.07;
/// How long the credit takes to slide off to the right when a new painting begins to come in.
const CREDIT_OUT: f64 = 0.55;
/// How long it stays away before the new name comes back.
const CREDIT_GAP: f64 = 0.35;
/// How long the new name takes to slide back on.
const CREDIT_IN: f64 = 0.7;
/// How far the credit travels off the edge of the screen, in points: its widest, and the gap to the edge.
const CREDIT_TRAVEL: f32 = 520.0;

/// A part of the world a painting is from or shows. The title screen leans a little towards the part of the world
/// the player last played in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Region {
    Europe,
    NorthAmerica,
    SouthAmerica,
    Africa,
    Asia,
    Oceania,
}

impl Region {
    pub const ALL: [Region; 6] = [
        Region::Europe,
        Region::NorthAmerica,
        Region::SouthAmerica,
        Region::Africa,
        Region::Asia,
        Region::Oceania,
    ];

    /// The name in `paintings.tsv` and in the file that remembers where the player last was.
    pub fn key(self) -> &'static str {
        match self {
            Region::Europe => "europe",
            Region::NorthAmerica => "north_america",
            Region::SouthAmerica => "south_america",
            Region::Africa => "africa",
            Region::Asia => "asia",
            Region::Oceania => "oceania",
        }
    }

    /// The name a player reads.
    pub fn label(self) -> String {
        match self {
            Region::Europe => tr!("region.europe"),
            Region::NorthAmerica => tr!("region.north_america"),
            Region::SouthAmerica => tr!("region.south_america"),
            Region::Africa => tr!("region.africa"),
            Region::Asia => tr!("region.asia"),
            Region::Oceania => tr!("region.oceania"),
        }
    }

    pub fn from_key(key: &str) -> Option<Region> {
        Region::ALL.into_iter().find(|region| region.key() == key)
    }

    /// The region a continent of the game's map belongs to. The game splits Asia into several (the Middle East, India,
    /// Central Asia, Siberia); here they are all Asia. Antarctica has no paintings.
    pub fn of_continent(continent: moc_map::hierarchy::Continent) -> Option<Region> {
        use moc_map::hierarchy::Continent;
        match continent {
            Continent::Europe => Some(Region::Europe),
            Continent::NorthAmerica => Some(Region::NorthAmerica),
            Continent::SouthAmerica => Some(Region::SouthAmerica),
            Continent::Africa => Some(Region::Africa),
            Continent::Asia
            | Continent::MiddleEast
            | Continent::India
            | Continent::CentralAsia
            | Continent::Siberia => Some(Region::Asia),
            Continent::Oceania => Some(Region::Oceania),
            Continent::Antarctica => None,
        }
    }
}

fn last_region_file() -> Option<PathBuf> {
    moc_core::data_root().map(|root| root.join("title_region.txt"))
}

/// The part of the world the player last played in, as remembered from the last time.
pub fn last_region() -> Option<Region> {
    let text = std::fs::read_to_string(last_region_file()?).ok()?;
    Region::from_key(text.trim())
}

/// Remembers the part of the world the player is playing in, for the next time the game opens. A failure to is not
/// worth interrupting the game for.
pub fn remember_region(region: Region) {
    if let Some(path) = last_region_file() {
        if let Some(directory) = path.parent() {
            let _ = std::fs::create_dir_all(directory);
        }
        let _ = std::fs::write(path, format!("{}\n", region.key()));
    }
}

/// The manner a painting is made in, for finding paintings in the Art Gallery.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Style {
    Renaissance,
    Baroque,
    Neoclassical,
    Romantic,
    HudsonRiver,
    Realist,
    Academic,
    Orientalist,
    Impressionist,
    PostImpressionist,
    PreRaphaelite,
    UkiyoE,
    Ink,
    Ancient,
    Print,
}

impl Style {
    /// In the order they came, roughly, which is the order they are listed in.
    pub const ALL: [Style; 15] = [
        Style::Ancient,
        Style::Ink,
        Style::Renaissance,
        Style::Baroque,
        Style::Neoclassical,
        Style::Romantic,
        Style::HudsonRiver,
        Style::Realist,
        Style::Academic,
        Style::Orientalist,
        Style::UkiyoE,
        Style::PreRaphaelite,
        Style::Impressionist,
        Style::PostImpressionist,
        Style::Print,
    ];

    /// The name in `paintings.tsv`.
    pub fn key(self) -> &'static str {
        match self {
            Style::Renaissance => "renaissance",
            Style::Baroque => "baroque",
            Style::Neoclassical => "neoclassical",
            Style::Romantic => "romantic",
            Style::HudsonRiver => "hudson_river",
            Style::Realist => "realist",
            Style::Academic => "academic",
            Style::Orientalist => "orientalist",
            Style::Impressionist => "impressionist",
            Style::PostImpressionist => "post_impressionist",
            Style::PreRaphaelite => "pre_raphaelite",
            Style::UkiyoE => "ukiyo_e",
            Style::Ink => "ink",
            Style::Ancient => "ancient",
            Style::Print => "print",
        }
    }

    /// The name a player reads.
    pub fn label(self) -> String {
        match self {
            Style::Renaissance => tr!("style.renaissance"),
            Style::Baroque => tr!("style.baroque"),
            Style::Neoclassical => tr!("style.neoclassical"),
            Style::Romantic => tr!("style.romantic"),
            Style::HudsonRiver => tr!("style.hudson_river"),
            Style::Realist => tr!("style.realist"),
            Style::Academic => tr!("style.academic"),
            Style::Orientalist => tr!("style.orientalist"),
            Style::Impressionist => tr!("style.impressionist"),
            Style::PostImpressionist => tr!("style.post_impressionist"),
            Style::PreRaphaelite => tr!("style.pre_raphaelite"),
            Style::UkiyoE => tr!("style.ukiyo_e"),
            Style::Ink => tr!("style.ink"),
            Style::Ancient => tr!("style.ancient"),
            Style::Print => tr!("style.print"),
        }
    }

    pub fn from_key(key: &str) -> Option<Style> {
        Style::ALL.into_iter().find(|style| style.key() == key)
    }
}

/// When a painting was made, in stretches a player can pick from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Period {
    Before1400,
    Y1400To1599,
    Y1600s,
    Y1700s,
    Early1800s,
    Late1800s,
    From1900,
}

impl Period {
    pub const ALL: [Period; 7] = [
        Period::Before1400,
        Period::Y1400To1599,
        Period::Y1600s,
        Period::Y1700s,
        Period::Early1800s,
        Period::Late1800s,
        Period::From1900,
    ];

    pub fn of_year(year: i32) -> Period {
        match year {
            ..=1399 => Period::Before1400,
            1400..=1599 => Period::Y1400To1599,
            1600..=1699 => Period::Y1600s,
            1700..=1799 => Period::Y1700s,
            1800..=1849 => Period::Early1800s,
            1850..=1899 => Period::Late1800s,
            _ => Period::From1900,
        }
    }

    pub fn label(self) -> String {
        match self {
            Period::Before1400 => tr!("period.before_1400"),
            Period::Y1400To1599 => tr!("period.y1400_1599"),
            Period::Y1600s => tr!("period.y1600s"),
            Period::Y1700s => tr!("period.y1700s"),
            Period::Early1800s => tr!("period.early_1800s"),
            Period::Late1800s => tr!("period.late_1800s"),
            Period::From1900 => tr!("period.from_1900"),
        }
    }
}

/// The year a date in `paintings.tsv` begins in: the first number of three or four digits in it, negative if it
/// says BC (`c. 1275 BC` is -1275, `1884–86` is 1884).
pub fn start_year(text: &str) -> Option<i32> {
    let digits: String = text
        .chars()
        .skip_while(|c| !c.is_ascii_digit())
        .take_while(char::is_ascii_digit)
        .collect();
    let year: i32 = digits.parse().ok()?;
    let before_christ = text.to_ascii_uppercase().contains("BC"); // no-tr: a texture name or a data format
    Some(if before_christ { -year } else { year })
}

/// How much likelier a painting of the region the player last played in is to come up: a little, so that it is a
/// leaning and not a rule, and not one a player would notice.
const REGION_WEIGHT: f64 = 1.5;

/// What is known of one painting.
#[derive(Debug, Clone, PartialEq)]
pub struct Painting {
    pub file: String,
    pub title: String,
    pub artist: String,
    pub year: String,
    pub url: String,
    /// Shows nudity, so it is for those who have said they are eighteen or older.
    pub mature: bool,
    /// The part of the world it is from or shows, if it is tied to one.
    pub region: Option<Region>,
    /// The manner it is made in.
    pub style: Option<Style>,
    /// How far down the picture (0 the top, 1 the bottom) to look when it is taller than the screen, so that a
    /// portrait shows its face and not its waistcoat. The middle if not given.
    pub focus: Option<f32>,
    /// Shown whole, with bars above and below (or at the sides), not cropped to fill the screen: for a picture whose
    /// subject runs to its edges and would be cut off, like a very wide fresco.
    pub fit: bool,
}

impl Painting {
    /// When it was made, in a stretch a player can pick.
    pub fn period(&self) -> Option<Period> {
        start_year(&self.year).map(Period::of_year)
    }
}

/// Reads `paintings.tsv`: lines of file, title, artist, year and page, separated by tabs, and after them, in any order,
/// the word `mature` if the painting shows nudity, `fit` to show it whole with bars instead of cropped, `region:africa` (or another region's key) if it belongs to a
/// part of the world, `style:baroque` (or another style's key) for its manner, and `focus:0.3` to look nearer the top of a picture taller than the screen. Blank lines and lines beginning with `#` are skipped, and so is a line
/// without the first five.
pub fn parse(text: &str) -> Vec<Painting> {
    text.lines()
        .filter(|line| !line.trim().is_empty() && !line.trim_start().starts_with('#'))
        .filter_map(|line| {
            let mut fields = line.split('\t').map(str::trim);
            let mut painting = Painting {
                file: fields.next()?.to_owned(),
                title: fields.next()?.to_owned(),
                artist: fields.next()?.to_owned(),
                year: fields.next()?.to_owned(),
                url: fields.next()?.to_owned(),
                mature: false,
                region: None,
                style: None,
                focus: None,
                fit: false,
            };
            for extra in fields {
                if extra == "mature" {
                    painting.mature = true;
                } else if extra == "fit" {
                    painting.fit = true;
                } else if let Some(key) = extra.strip_prefix("region:") {
                    painting.region = Region::from_key(key);
                } else if let Some(key) = extra.strip_prefix("style:") {
                    painting.style = Style::from_key(key);
                } else if let Some(value) = extra.strip_prefix("focus:") {
                    painting.focus = value.parse::<f32>().ok().map(|y| y.clamp(0.0, 1.0));
                }
            }
            (!painting.file.is_empty() && painting.url.starts_with("https://")).then_some(painting)
        })
        .collect()
}

struct Shown {
    texture: egui::TextureHandle,
    /// The colour of the bars round a painting that is shown whole: the average of the picture, darkened.
    bars: Color32,
    painting: usize,
    /// The time it began to show.
    arrived: f64,
}

/// Which way a painting drifts as it is shown, each a number from -1 to 1 that is the same for the same painting
/// every time, and different between paintings.
fn drift_direction(painting: usize) -> (f32, f32) {
    let mut bits = (painting as u64 + 1).wrapping_mul(0x9E37_79B9_7F4A_7C15);
    bits ^= bits >> 29;
    let unit = |shift: u32| ((bits >> shift) & 0xFF) as f32 / 127.5 - 1.0;
    // Never still: at least a little push along each axis, towards one corner or another.
    let push = |value: f32| {
        if value.abs() < 0.4 {
            0.4_f32.copysign(value)
        } else {
            value
        }
    };
    (push(unit(8)), push(unit(24)))
}

/// The time before which the painting is not changed, given whether the menu is out of the way, the time it was held
/// to before and the time now: for ever while the menu is away, and for a few seconds once it is back.
fn hold_until(menu_hidden: bool, held: f64, now: f64) -> f64 {
    if menu_hidden {
        f64::INFINITY
    } else if held.is_infinite() {
        now + HOLD_AFTER_MENU
    } else {
        held
    }
}

/// Puts `items` in a random order in which an item with a larger weight tends to come earlier (each is given the key
/// `u^(1/weight)` for a random `u` between 0 and 1, and they are sorted by it, largest first). With equal weights it
/// is an ordinary shuffle.
fn weighted_shuffle(items: &[usize], weights: &[f64], mut seed: u64) -> Vec<usize> {
    seed |= 1;
    let mut keyed: Vec<(f64, usize)> = items
        .iter()
        .zip(weights)
        .map(|(&item, &weight)| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            // Never exactly 0 or 1.
            let unit = ((seed >> 11) as f64 + 0.5) / (1u64 << 53) as f64;
            (unit.powf(1.0 / weight.max(1e-6)), item)
        })
        .collect();
    keyed.sort_by(|a, b| b.0.total_cmp(&a.0));
    keyed.into_iter().map(|(_, item)| item).collect()
}

/// A smooth start and finish, from 0 to 1.
fn ease(x: f64) -> f32 {
    let x = x.clamp(0.0, 1.0) as f32;
    x * x * (3.0 - 2.0 * x)
}

/// Where the credit is, `since` seconds after a new painting began to come in: which painting's name it shows (the
/// one going, or the one coming) and how far off to the right it is, from 0 (in its place) to 1 (gone). With no
/// painting before, the name only slides in.
fn credit_at(since: f64, had_previous: bool) -> (CreditOf, f32) {
    if had_previous {
        if since < CREDIT_OUT {
            return (CreditOf::Previous, ease(since / CREDIT_OUT));
        }
        if since < CREDIT_OUT + CREDIT_GAP {
            return (CreditOf::Current, 1.0);
        }
    }
    let begun = if had_previous {
        CREDIT_OUT + CREDIT_GAP
    } else {
        0.0
    };
    (CreditOf::Current, 1.0 - ease((since - begun) / CREDIT_IN))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CreditOf {
    Previous,
    Current,
}

/// The pictures, and which one is up.
pub struct Slideshow {
    folder: PathBuf,
    paintings: Vec<Painting>,
    order: Vec<usize>,
    cursor: usize,
    current: Option<Shown>,
    previous: Option<Shown>,
    pending: Option<Receiver<Option<egui::ColorImage>>>,
    /// Which painting the pending read is for.
    pending_for: usize,
    /// Whether the player has said they are eighteen or older, which lets the paintings with nudity in.
    adult: bool,
    seed: u64,
    /// The part of the world the player last played in, which the order leans towards.
    preferred: Option<Region>,
    /// The menu is out of the way, to see the painting. Right-clicking the credit toggles it.
    menu_hidden: bool,
    /// The time before which the painting is not changed: always, while the menu is out of the way, and for a few
    /// seconds after it comes back, so that a painting being looked at is not whisked away.
    hold_until: f64,
    /// The Art Gallery, which opens over the title screen from the credit when the menu is out of the way.
    gallery: super::gallery::Gallery,
}

impl Slideshow {
    /// Reads the list from the assets. With no list, or no pictures, the slideshow is empty and draws nothing.
    pub fn load(assets: &Path) -> Self {
        let folder = assets.join("paintings");
        let paintings = std::fs::read_to_string(folder.join("paintings.tsv"))
            .map(|text| parse(&text))
            .unwrap_or_default();
        // For taking pictures of the title screen: `MOC_PAINTING=name.jpg` keeps the one painting up.
        let mut paintings = paintings;
        if let Ok(only) = std::env::var("MOC_PAINTING") {
            paintings.retain(|painting| painting.file == only);
        }
        let seed = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0x9E37_79B9_7F4A_7C15, |elapsed| elapsed.as_nanos() as u64);
        let mut slideshow = Self {
            order: Vec::new(),
            folder,
            paintings,
            cursor: 0,
            current: None,
            previous: None,
            pending: None,
            pending_for: 0,
            adult: false,
            seed,
            preferred: None,
            menu_hidden: false,
            hold_until: 0.0,
            gallery: super::gallery::Gallery::default(),
        };
        slideshow.rebuild_order();
        slideshow
    }

    /// The paintings that may be shown, in a shuffled order.
    fn rebuild_order(&mut self) {
        let allowed: Vec<usize> = (0..self.paintings.len())
            .filter(|&index| self.adult || !self.paintings[index].mature)
            .collect();
        let weights: Vec<f64> = allowed
            .iter()
            .map(|&index| {
                if self.preferred.is_some() && self.paintings[index].region == self.preferred {
                    REGION_WEIGHT
                } else {
                    1.0
                }
            })
            .collect();
        self.order = weighted_shuffle(&allowed, &weights, self.seed);
        self.cursor = 0;
    }

    /// Leans the order a little towards the paintings of a part of the world (or away from leaning, with `None`).
    /// The painting that is up is left alone; the order of those to come is drawn again.
    pub fn set_preferred(&mut self, region: Option<Region>) {
        if self.preferred != region {
            self.preferred = region;
            self.rebuild_order();
        }
    }

    fn focus_of(&self, shown: &Shown) -> f32 {
        self.paintings[shown.painting].focus.unwrap_or(0.5)
    }

    /// Whether the player has put the menu out of the way to see the painting.
    pub fn menu_hidden(&self) -> bool {
        self.menu_hidden
    }

    /// Puts the menu back (or out of the way). With the menu back, the gallery is put away too.
    pub fn set_menu_hidden(&mut self, hidden: bool) {
        self.menu_hidden = hidden;
        if !hidden {
            self.gallery.close();
        }
    }

    /// Draws the Art Gallery, if it is open.
    pub fn draw_gallery(&mut self, ctx: &egui::Context) {
        self.gallery
            .show(ctx, &self.paintings, &self.folder, self.adult);
    }

    /// Lets the paintings with nudity in, or keeps them out. A painting of that kind that is up when they are
    /// shut out gives way at once to another.
    pub fn set_adult(&mut self, adult: bool) {
        if self.adult == adult {
            return;
        }
        self.adult = adult;
        self.rebuild_order();
        let shut_out = |shown: &Shown| !adult && self.paintings[shown.painting].mature;
        if self.current.as_ref().is_some_and(shut_out)
            || self.previous.as_ref().is_some_and(shut_out)
            || (self.pending.is_some() && !adult && self.paintings[self.pending_for].mature)
        {
            self.current = None;
            self.previous = None;
            self.pending = None;
        }
    }

    fn start_reading(&mut self, painting: usize) {
        let path = self.folder.join(&self.paintings[painting].file);
        let (sender, receiver) = channel();
        std::thread::spawn(move || {
            let decoded = std::fs::read(&path)
                .ok()
                .and_then(|bytes| image::load_from_memory(&bytes).ok())
                .map(|picture| {
                    let rgba = picture.to_rgba8();
                    egui::ColorImage::from_rgba_unmultiplied(
                        [rgba.width() as usize, rgba.height() as usize],
                        rgba.as_raw(),
                    )
                });
            let _ = sender.send(decoded);
        });
        self.pending = Some(receiver);
        self.pending_for = painting;
    }

    /// Moves things along: takes in a painting that has been read, and starts reading the next when it is time.
    fn advance(&mut self, ctx: &egui::Context, now: f64) {
        if self.order.is_empty() {
            return;
        }
        if let Some(receiver) = &self.pending {
            match receiver.try_recv() {
                Ok(Some(image)) => {
                    let bars = bar_colour(&image);
                    let texture = ctx.load_texture(
                        format!("painting {}", self.pending_for), // no-tr: a texture name or a data format
                        image,
                        egui::TextureOptions::LINEAR,
                    );
                    self.previous = self.current.take();
                    self.current = Some(Shown {
                        texture,
                        bars,
                        painting: self.pending_for,
                        arrived: now,
                    });
                    self.pending = None;
                }
                // One that cannot be read is passed over.
                Ok(None) | Err(TryRecvError::Disconnected) => {
                    self.pending = None;
                    self.cursor = (self.cursor + 1) % self.order.len();
                    if self.order.len() > 1 {
                        self.start_reading(self.order[self.cursor]);
                    }
                }
                Err(TryRecvError::Empty) => {}
            }
        }
        if self.pending.is_none() {
            match &self.current {
                None => self.start_reading(self.order[self.cursor]),
                Some(shown)
                    if now - shown.arrived >= SECONDS_EACH
                        && now >= self.hold_until
                        && self.order.len() > 1 =>
                {
                    self.cursor = (self.cursor + 1) % self.order.len();
                    self.start_reading(self.order[self.cursor]);
                }
                Some(_) => {}
            }
        }
        if self
            .current
            .as_ref()
            .is_some_and(|shown| now - shown.arrived >= FADE)
        {
            self.previous = None;
        }
    }

    /// Paints one painting over `rect`: cropped to fill it and drifting, or whole with bars if it asks to be.
    fn paint(&self, painter: &egui::Painter, shown: &Shown, rect: Rect, tint: Color32, now: f64) {
        if self.paintings[shown.painting].fit {
            painter.rect_filled(
                rect,
                0.0,
                shown.bars.gamma_multiply(tint.a() as f32 / 255.0),
            );
            contain(painter, &shown.texture, rect, tint);
        } else {
            cover(
                painter,
                &shown.texture,
                rect,
                tint,
                drift(shown, now, self.focus_of(shown)),
            );
        }
    }

    /// Paints the picture over the whole of `rect`, and the credit in its corner. Returns whether anything was
    /// painted, so that the screen can fall back on its plain ground when there are no pictures.
    ///
    /// Each painting drifts slowly in while it is up, so the screen is never still. A new one fades in over the old
    /// as the credit slides off to the right, and comes back with the new name once the painting is mostly there.
    pub fn draw(&mut self, ui: &mut egui::Ui, rect: Rect) -> bool {
        let now = ui.input(|input| input.time);
        let ctx = ui.ctx().clone();
        self.advance(&ctx, now);
        let Some(current) = &self.current else {
            ctx.request_repaint_after(Duration::from_millis(100));
            return false;
        };
        let since = now - current.arrived;
        let fade = ease(since / FADE);
        let painter = ui.painter();
        if let Some(previous) = &self.previous {
            self.paint(painter, previous, rect, Color32::WHITE, now);
        }
        self.paint(
            painter,
            current,
            rect,
            Color32::WHITE.gamma_multiply(fade),
            now,
        );
        // Darkened a little, so that whatever is written over it can be read.
        painter.rect_filled(rect, 0.0, Color32::from_black_alpha(70));

        // The drift and the slide are smooth only if every frame is drawn.
        ctx.request_repaint_after(Duration::from_millis(16));

        let (whose, away) = credit_at(since, self.previous.is_some());
        let painting = match (whose, &self.previous) {
            (CreditOf::Previous, Some(previous)) => previous.painting,
            _ => current.painting,
        };
        let credit = self.paintings[painting].clone();
        let clicks = credit_corner(ui, &credit, away, self.menu_hidden, self.gallery.is_open());
        if clicks.toggled {
            self.menu_hidden = !self.menu_hidden;
            if !self.menu_hidden {
                self.gallery.close();
            }
        }
        if clicks.gallery {
            self.gallery.open();
        }
        // The painting stays while the menu is out of the way, and a while after it comes back.
        self.hold_until = hold_until(self.menu_hidden, self.hold_until, now);
        true
    }
}

/// How far into its drift a painting is at `now`: its zoom, and which way it is pushed.
fn drift(shown: &Shown, now: f64, focus: f32) -> Drift {
    let lived = ((now - shown.arrived) / (SECONDS_EACH + FADE)).clamp(0.0, 1.0) as f32;
    Drift {
        zoom: 1.0 + DRIFT_ZOOM * lived,
        direction: drift_direction(shown.painting),
        focus,
    }
}

/// How a painting is placed on the screen at one moment.
#[derive(Debug, Clone, Copy)]
struct Drift {
    zoom: f32,
    direction: (f32, f32),
    /// How far down the picture to look, when it is taller than the screen.
    focus: f32,
}

/// The colour for bars round a painting shown whole: the average colour of the picture, darkened a good deal so that
/// the bars recede and the painting stays the thing to look at.
fn bar_colour(image: &egui::ColorImage) -> Color32 {
    let step = (image.pixels.len() / 4096).max(1);
    let (mut red, mut green, mut blue, mut count) = (0u64, 0u64, 0u64, 0u64);
    for pixel in image.pixels.iter().step_by(step) {
        red += pixel.r() as u64;
        green += pixel.g() as u64;
        blue += pixel.b() as u64;
        count += 1;
    }
    let count = count.max(1);
    let average = |sum: u64| (sum / count) as f32 * 0.35;
    Color32::from_rgb(
        average(red) as u8,
        average(green) as u8,
        average(blue) as u8,
    )
}

/// Draws a texture whole inside `rect`, as large as it will go without being cut or stretched, in the middle.
pub(super) fn contain(
    painter: &egui::Painter,
    texture: &egui::TextureHandle,
    rect: Rect,
    tint: Color32,
) {
    let [width, height] = texture.size();
    let scale = (rect.width() / width.max(1) as f32).min(rect.height() / height.max(1) as f32);
    let at = Rect::from_center_size(rect.center(), vec2(width as f32, height as f32) * scale);
    painter.image(
        texture.id(),
        at,
        Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
        tint,
    );
}

/// Draws a texture so that it covers `rect` whole, cropped on the sides it overflows, and enlarged by `zoom` about a
/// point that moves towards `direction` as it grows, so the picture drifts as it swells.
fn cover(
    painter: &egui::Painter,
    texture: &egui::TextureHandle,
    rect: Rect,
    tint: Color32,
    Drift {
        zoom,
        direction,
        focus,
    }: Drift,
) {
    let [width, height] = texture.size();
    let (image, screen) = (
        width as f32 / height.max(1) as f32,
        rect.width() / rect.height().max(1.0),
    );
    // The part of the picture that fills the screen at rest, as fractions of it.
    let (shown_x, shown_y) = if image > screen {
        (screen / image, 1.0)
    } else {
        (1.0, image / screen)
    };
    // Zooming in shows less of it, and what is left over can be moved about in without leaving the picture.
    let (view_x, view_y) = (shown_x / zoom, shown_y / zoom);
    // Where the view sits at rest: in the middle across, and where the painting asks to be looked at down.
    let rest_y = focus.clamp(shown_y / 2.0, 1.0 - shown_y / 2.0);
    let centre_x =
        (0.5 + direction.0 * (shown_x - view_x) / 2.0).clamp(view_x / 2.0, 1.0 - view_x / 2.0);
    let centre_y =
        (rest_y + direction.1 * (shown_y - view_y) / 2.0).clamp(view_y / 2.0, 1.0 - view_y / 2.0);
    let uv = Rect::from_min_max(
        pos2(centre_x - view_x / 2.0, centre_y - view_y / 2.0),
        pos2(centre_x + view_x / 2.0, centre_y + view_y / 2.0),
    );
    painter.image(texture.id(), rect, uv, tint);
}

/// What was clicked in the corner.
#[derive(Debug, Default, Clone, Copy)]
struct CreditClicks {
    /// The credit was right-clicked: the menu goes away, or comes back.
    toggled: bool,
    /// The Art Gallery was asked for.
    gallery: bool,
}

/// How high the Art Gallery chip is with the gap above it, so that the credit can sit over it.
const CHIP_ROOM: f32 = 38.0;

/// The title of the painting, its painter and its year, in the bottom right corner: a link to its page. With the menu
/// out of the way there is a chip under it that opens the Art Gallery.
///
/// `away` is how far it has slid off to the right: 0 in its place, 1 gone.
fn credit_corner(
    ui: &mut egui::Ui,
    painting: &Painting,
    away: f32,
    menu_hidden: bool,
    gallery_open: bool,
) -> CreditClicks {
    let mut clicks = CreditClicks::default();
    let chip = menu_hidden && !gallery_open;
    if away < 1.0 && !gallery_open {
        let lift = if chip { CHIP_ROOM } else { 0.0 };
        egui::Area::new(egui::Id::new("painting credit"))
            .anchor(
                egui::Align2::RIGHT_BOTTOM,
                vec2(-18.0 + away * CREDIT_TRAVEL, -16.0 - lift),
            )
            .order(egui::Order::Foreground)
            .show(ui.ctx(), |ui| {
                let response = egui::Frame::new()
                    .fill(Color32::from_black_alpha(150))
                    .corner_radius(egui::CornerRadius::same(6))
                    .inner_margin(egui::Margin::symmetric(12, 8))
                    .show(ui, |ui| {
                        ui.vertical(|ui| {
                            ui.set_max_width(460.0);
                            ui.spacing_mut().item_spacing.y = 1.0;
                            ui.add(
                                egui::Label::new(
                                    egui::RichText::new(&painting.title)
                                        .font(super::theme::prose(16.0))
                                        .italics()
                                        .color(Color32::from_rgb(244, 238, 224)),
                                )
                                .extend(),
                            );
                            ui.add(
                                egui::Label::new(
                                    egui::RichText::new(format!(
                                        "{}, {}",
                                        painting.artist, painting.year
                                    ))
                                    .size(13.0)
                                    .color(Color32::from_rgb(200, 194, 180)),
                                )
                                .extend(),
                            );
                        });
                    })
                    .response
                    .interact(egui::Sense::click());
                if response.hovered() {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                    ui.painter().rect_stroke(
                        response.rect,
                        egui::CornerRadius::same(6),
                        egui::Stroke::new(1.0, Color32::from_rgb(244, 238, 224)),
                        egui::StrokeKind::Inside,
                    );
                }
                clicks.toggled = response.secondary_clicked();
                let hint = if menu_hidden {
                    tr!("title.credit_hint_hidden")
                } else {
                    tr!("title.credit_hint")
                };
                if response.on_hover_text(hint).clicked() {
                    ui.ctx().open_url(egui::OpenUrl::new_tab(&painting.url));
                }
            });
    }
    if chip {
        egui::Area::new(egui::Id::new("painting gallery chip"))
            .anchor(
                egui::Align2::RIGHT_BOTTOM,
                vec2(-18.0 + away * CREDIT_TRAVEL, -16.0),
            )
            .order(egui::Order::Foreground)
            .show(ui.ctx(), |ui| {
                let response = egui::Frame::new()
                    .fill(Color32::from_black_alpha(150))
                    .corner_radius(egui::CornerRadius::same(6))
                    .inner_margin(egui::Margin::symmetric(10, 5))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 6.0;
                            super::icons::icon(
                                ui,
                                super::icons::Icon::Gallery,
                                16.0,
                                Color32::from_rgb(244, 238, 224),
                            );
                            ui.label(
                                egui::RichText::new(tr!("gallery.title"))
                                    .font(super::theme::strong(14.0))
                                    .color(Color32::from_rgb(244, 238, 224)),
                            );
                        });
                    })
                    .response
                    .interact(egui::Sense::click());
                if response.hovered() {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                    ui.painter().rect_stroke(
                        response.rect,
                        egui::CornerRadius::same(6),
                        egui::Stroke::new(1.0, Color32::from_rgb(244, 238, 224)),
                        egui::StrokeKind::Inside,
                    );
                }
                if response.on_hover_text(tr!("gallery.chip_hint")).clicked() {
                    clicks.gallery = true;
                }
            });
    }
    clicks
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_list_is_read_a_line_to_a_painting() {
        let text = "# file\ttitle\tartist\tyear\tpage\n\
                    a.jpg\tThe Night Watch\tRembrandt\t1642\thttps://en.wikipedia.org/wiki/The_Night_Watch\n\
                    \n\
                    broken.jpg\tNo page\tNobody\t1900\n\
                    b.jpg\tImpression, Sunrise\tClaude Monet\t1872\thttps://en.wikipedia.org/wiki/Impression,_Sunrise\n";
        let paintings = parse(text);
        assert_eq!(paintings.len(), 2);
        assert_eq!(paintings[0].title, "The Night Watch");
        assert_eq!(paintings[1].title, "Impression, Sunrise");
    }

    #[test]
    fn a_painting_can_ask_to_be_shown_whole() {
        let paintings = parse(
            "a.jpg\tA\tX\t1\thttps://e.org/a\tfit\n\
             b.jpg\tB\tX\t1\thttps://e.org/b\n",
        );
        assert!(paintings[0].fit && !paintings[1].fit);
        // The bars are a darkened average of the picture.
        let image = egui::ColorImage::filled([8, 8], Color32::from_rgb(200, 100, 50));
        assert_eq!(bar_colour(&image), Color32::from_rgb(70, 35, 17));
    }

    #[test]
    fn the_creation_of_adam_is_shown_whole() {
        let text = std::fs::read_to_string(
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/paintings/paintings.tsv"),
        )
        .expect("the list of paintings");
        let adam = parse(&text)
            .into_iter()
            .find(|painting| painting.file == "creation_adam.jpg")
            .expect("the painting is in the list");
        assert!(
            adam.fit,
            "its edges hold Adam and God and must not be cropped"
        );
    }

    #[test]
    fn a_painting_with_nudity_is_marked_and_the_rest_are_not() {
        let text = "a.jpg\tVenus\tBotticelli\t1485\thttps://en.wikipedia.org/wiki/The_Birth_of_Venus\tmature\n\
                    b.jpg\tHay\tConstable\t1821\thttps://en.wikipedia.org/wiki/The_Hay_Wain\n";
        let paintings = parse(text);
        assert!(paintings[0].mature);
        assert!(!paintings[1].mature);
    }

    #[test]
    fn regions_are_read_from_the_list_and_every_continent_has_one_or_none() {
        let paintings = parse(
            "a.jpg\tA\tX\t1\thttps://e.org/a\tregion:africa\n\
             b.jpg\tB\tX\t1\thttps://e.org/b\tmature\tregion:south_america\n\
             c.jpg\tC\tX\t1\thttps://e.org/c\tregion:nowhere\n",
        );
        assert_eq!(paintings[0].region, Some(Region::Africa));
        assert!(paintings[1].mature && paintings[1].region == Some(Region::SouthAmerica));
        assert_eq!(paintings[2].region, None, "an unknown region is no region");
        for region in Region::ALL {
            assert_eq!(Region::from_key(region.key()), Some(region));
        }
        use moc_map::hierarchy::Continent;
        for continent in Continent::ALL {
            let region = Region::of_continent(continent);
            assert_eq!(
                region.is_none(),
                continent == Continent::Antarctica,
                "{continent:?}"
            );
        }
        assert_eq!(
            Region::of_continent(Continent::MiddleEast),
            Some(Region::Asia)
        );
        assert_eq!(Region::of_continent(Continent::Siberia), Some(Region::Asia));
    }

    #[test]
    fn the_last_region_played_is_leaned_towards_only_a_little() {
        // Twelve paintings, three of them African.
        let items: Vec<usize> = (0..12).collect();
        let weights: Vec<f64> = items
            .iter()
            .map(|&i| if i < 3 { REGION_WEIGHT } else { 1.0 })
            .collect();
        let (mut leaning, mut plain) = (0.0, 0.0);
        let rounds = 4000;
        let mut african_first = 0;
        for round in 0..rounds {
            let seed = 0x9E37_79B9_7F4A_7C15_u64.wrapping_mul(round + 1);
            let order = weighted_shuffle(&items, &weights, seed);
            let even = weighted_shuffle(&items, &[1.0; 12], seed);
            // A permutation either way.
            let mut sorted = order.clone();
            sorted.sort_unstable();
            assert_eq!(sorted, items);
            // How many of the first four are African.
            leaning += order.iter().take(4).filter(|&&i| i < 3).count() as f64;
            plain += even.iter().take(4).filter(|&&i| i < 3).count() as f64;
            african_first += usize::from(order[0] < 3);
        }
        let (leaning, plain) = (leaning / rounds as f64, plain / rounds as f64);
        assert!(
            leaning > plain * 1.1,
            "no leaning: {leaning} against {plain}"
        );
        assert!(
            leaning < plain * 1.5,
            "more than a leaning: {leaning} against {plain}"
        );
        // Nowhere near a guarantee: most of the time the first is not one of them.
        assert!(african_first < rounds as usize / 2);
    }

    #[test]
    fn changing_the_preferred_region_redraws_the_order_without_losing_any() {
        let mut show = Slideshow {
            folder: PathBuf::new(),
            paintings: parse(
                "a.jpg\tA\tX\t1\thttps://e.org/a\tregion:asia\n\
                 b.jpg\tB\tX\t1\thttps://e.org/b\n\
                 c.jpg\tC\tX\t1\thttps://e.org/c\tregion:africa\n",
            ),
            order: Vec::new(),
            cursor: 0,
            current: None,
            previous: None,
            pending: None,
            pending_for: 0,
            adult: false,
            seed: 11,
            preferred: None,
            menu_hidden: false,
            hold_until: 0.0,
            gallery: Default::default(),
        };
        show.rebuild_order();
        show.set_preferred(Some(Region::Africa));
        let mut order = show.order.clone();
        order.sort_unstable();
        assert_eq!(order, vec![0, 1, 2]);
        show.set_preferred(None);
        assert_eq!(show.order.len(), 3);
    }

    #[test]
    fn every_region_has_at_least_five_paintings_in_the_bundled_list() {
        let list = std::fs::read_to_string(
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/paintings/paintings.tsv"),
        )
        .expect("the list of paintings");
        let paintings = parse(&list);
        for region in Region::ALL {
            let count = paintings
                .iter()
                .filter(|painting| painting.region == Some(region))
                .count();
            assert!(count >= 5, "{region:?} has only {count} paintings");
        }
        for painting in &paintings {
            assert!(
                painting.region.is_some(),
                "{} has no region",
                painting.title
            );
            let path = Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../assets/paintings")
                .join(&painting.file);
            assert!(
                path.exists(),
                "{} is listed but is not there",
                painting.file
            );
        }
    }

    #[test]
    fn a_painting_can_ask_to_be_looked_at_nearer_the_top() {
        let paintings = parse(
            "a.jpg\tA\tX\t1\thttps://e.org/a\tfocus:0.25\tregion:europe\n\
             b.jpg\tB\tX\t1\thttps://e.org/b\tfocus:7\n\
             c.jpg\tC\tX\t1\thttps://e.org/c\n",
        );
        assert_eq!(paintings[0].focus, Some(0.25));
        assert_eq!(paintings[1].focus, Some(1.0), "brought in");
        assert_eq!(paintings[2].focus, None);
    }

    #[test]
    fn a_painting_stays_while_the_menu_is_away_and_a_while_after() {
        // Menu away: held for ever, however long it has been up.
        assert_eq!(hold_until(true, 0.0, 100.0), f64::INFINITY);
        assert_eq!(hold_until(true, f64::INFINITY, 500.0), f64::INFINITY);
        // The moment it comes back, a few seconds' grace begin, and are not restarted by later frames.
        let back = hold_until(false, f64::INFINITY, 500.0);
        assert_eq!(back, 500.0 + HOLD_AFTER_MENU);
        assert_eq!(hold_until(false, back, 503.0), back);
        // Never hidden: nothing holds it.
        assert_eq!(hold_until(false, 0.0, 12.0), 0.0);
    }

    #[test]
    fn the_menu_can_be_put_away_and_brought_back() {
        let ctx = egui::Context::default();
        super::super::theme::install(&ctx);
        let mut show = Slideshow {
            folder: PathBuf::new(),
            paintings: parse("a.jpg\tA\tX\t1\thttps://e.org/a\n"),
            order: vec![0],
            cursor: 0,
            current: None,
            previous: None,
            pending: None,
            pending_for: 0,
            adult: false,
            seed: 1,
            preferred: None,
            menu_hidden: false,
            hold_until: 0.0,
            gallery: Default::default(),
        };
        assert!(!show.menu_hidden());
        show.set_menu_hidden(true);
        assert!(show.menu_hidden());
        // With no painting yet there is no credit to click, so drawing never toggles it.
        let _ = ctx.run_ui(egui::RawInput::default(), |ui| {
            let rect = ui.max_rect();
            assert!(!show.draw(ui, rect));
        });
        assert!(show.menu_hidden());
        show.set_menu_hidden(false);
        assert!(!show.menu_hidden());
    }

    #[test]
    fn those_under_eighteen_or_unasked_never_see_a_painting_with_nudity() {
        let mut show = Slideshow {
            folder: PathBuf::new(),
            paintings: parse(
                "a.jpg\tA\tX\t1\thttps://e.org/a\tmature\nb.jpg\tB\tX\t1\thttps://e.org/b\n\
                 c.jpg\tC\tX\t1\thttps://e.org/c\tmature\nd.jpg\tD\tX\t1\thttps://e.org/d\n",
            ),
            order: Vec::new(),
            cursor: 0,
            current: None,
            previous: None,
            pending: None,
            pending_for: 0,
            adult: false,
            seed: 7,
            preferred: None,
            menu_hidden: false,
            hold_until: 0.0,
            gallery: Default::default(),
        };
        show.rebuild_order();
        let mut kept = show.order.clone();
        kept.sort_unstable();
        assert_eq!(kept, vec![1, 3]);
        show.set_adult(true);
        let mut all = show.order.clone();
        all.sort_unstable();
        assert_eq!(all, vec![0, 1, 2, 3]);
        show.set_adult(false);
        assert_eq!(show.order.len(), 2);
    }

    #[test]
    fn the_bundled_list_marks_the_paintings_that_show_nudity() {
        let list = std::fs::read_to_string(
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/paintings/paintings.tsv"),
        )
        .expect("the list of paintings");
        let paintings = parse(&list);
        assert!(paintings.iter().any(|painting| painting.mature));
        assert!(
            paintings.iter().filter(|painting| !painting.mature).count() >= 8,
            "enough remain for those who have not said they are adults"
        );
        for known in [
            "Liberty Leading the People",
            "The Birth of Venus",
            "The Creation of Adam",
            "The Garden of Earthly Delights",
        ] {
            if let Some(painting) = paintings.iter().find(|painting| painting.title == known) {
                assert!(painting.mature, "{known} shows nudity");
            }
        }
    }

    #[test]
    fn the_credit_slides_off_then_back_on_with_the_new_name() {
        // Before anything: the first painting's name slides in from the right.
        let (whose, away) = credit_at(0.0, false);
        assert_eq!(whose, CreditOf::Current);
        assert_eq!(away, 1.0);
        assert_eq!(credit_at(10.0, false).1, 0.0, "and then it stays put");

        // A new painting begins to arrive: the old name goes off to the right...
        assert_eq!(credit_at(0.0, true), (CreditOf::Previous, 0.0));
        let (whose, halfway) = credit_at(CREDIT_OUT / 2.0, true);
        assert_eq!(whose, CreditOf::Previous);
        assert!(halfway > 0.0 && halfway < 1.0);
        // ...stays away a moment...
        assert_eq!(credit_at(CREDIT_OUT + CREDIT_GAP / 2.0, true).1, 1.0);
        // ...and the new one comes back, to rest in its place.
        let (whose, coming) = credit_at(CREDIT_OUT + CREDIT_GAP + CREDIT_IN / 2.0, true);
        assert_eq!(whose, CreditOf::Current);
        assert!(coming > 0.0 && coming < 1.0);
        assert_eq!(
            credit_at(CREDIT_OUT + CREDIT_GAP + CREDIT_IN + 1.0, true).1,
            0.0
        );
        // It is never in two places at once: the name never jumps while it is on screen.
        let mut last = credit_at(0.0, true);
        for step in 1..=400 {
            let now = credit_at(f64::from(step) * 0.005, true);
            if now.0 != last.0 {
                assert!(
                    last.1 > 0.99,
                    "the name changes only while it is off screen"
                );
            }
            last = now;
        }
    }

    #[test]
    fn every_painting_drifts_somewhere_and_never_out_of_its_picture() {
        for painting in 0..60 {
            let (x, y) = drift_direction(painting);
            assert!(x.abs() >= 0.4 && x.abs() <= 1.0, "{painting}: {x}");
            assert!(y.abs() >= 0.4 && y.abs() <= 1.0, "{painting}: {y}");
            assert_eq!(drift_direction(painting), (x, y), "the same every time");
        }
        assert_ne!(drift_direction(0), drift_direction(1));
        assert_eq!(ease(0.0), 0.0);
        assert_eq!(ease(1.0), 1.0);
        assert!((ease(0.5) - 0.5).abs() < 1e-6);
    }

    #[test]
    fn a_page_that_is_not_secure_is_not_taken() {
        assert!(parse("a.jpg\tT\tA\t1\thttp://example.com\n").is_empty());
    }

    #[test]
    fn the_shuffle_visits_each_painting_once() {
        for seed in [1, 2, 99, 0xDEAD_BEEF] {
            let items: Vec<usize> = (0..13).collect();
            let mut order = weighted_shuffle(&items, &[1.0; 13], seed);
            order.sort_unstable();
            assert_eq!(order, (0..13).collect::<Vec<_>>());
        }
        assert!(weighted_shuffle(&[], &[], 5).is_empty());
        assert_eq!(weighted_shuffle(&[0], &[1.0], 5), vec![0]);
    }
}
