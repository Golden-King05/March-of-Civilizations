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

/// What is known of one painting.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Painting {
    pub file: String,
    pub title: String,
    pub artist: String,
    pub year: String,
    pub url: String,
    /// Shows nudity, so it is for those who have said they are eighteen or older.
    pub mature: bool,
}

/// Reads `paintings.tsv`: lines of file, title, artist, year and page, separated by tabs, and after them, if the
/// painting shows nudity, the word `mature`. Blank lines and lines beginning with `#` are skipped, and so is a line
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
            };
            painting.mature = fields.next() == Some("mature");
            (!painting.file.is_empty() && painting.url.starts_with("https://")).then_some(painting)
        })
        .collect()
}

/// Shuffles the given indexes with a small generator, so the order differs from one start to the next.
fn shuffle(mut order: Vec<usize>, mut seed: u64) -> Vec<usize> {
    let count = order.len();
    seed |= 1;
    for index in (1..count).rev() {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        order.swap(index, (seed % (index as u64 + 1)) as usize);
    }
    order
}

struct Shown {
    texture: egui::TextureHandle,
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
    /// The menu is out of the way, to see the painting. Right-clicking the credit toggles it.
    menu_hidden: bool,
    /// The time before which the painting is not changed: always, while the menu is out of the way, and for a few
    /// seconds after it comes back, so that a painting being looked at is not whisked away.
    hold_until: f64,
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
            menu_hidden: false,
            hold_until: 0.0,
        };
        slideshow.rebuild_order();
        slideshow
    }

    /// The paintings that may be shown, in a shuffled order.
    fn rebuild_order(&mut self) {
        let allowed: Vec<usize> = (0..self.paintings.len())
            .filter(|&index| self.adult || !self.paintings[index].mature)
            .collect();
        self.order = shuffle(allowed, self.seed);
        self.cursor = 0;
    }

    /// Whether the player has put the menu out of the way to see the painting.
    pub fn menu_hidden(&self) -> bool {
        self.menu_hidden
    }

    /// Puts the menu back (or out of the way).
    pub fn set_menu_hidden(&mut self, hidden: bool) {
        self.menu_hidden = hidden;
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
                    let texture = ctx.load_texture(
                        format!("painting {}", self.pending_for),
                        image,
                        egui::TextureOptions::LINEAR,
                    );
                    self.previous = self.current.take();
                    self.current = Some(Shown {
                        texture,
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
            cover(
                painter,
                &previous.texture,
                rect,
                Color32::WHITE,
                drift(previous, now),
            );
        }
        cover(
            painter,
            &current.texture,
            rect,
            Color32::WHITE.gamma_multiply(fade),
            drift(current, now),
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
        if credit_corner(ui, &credit, away, self.menu_hidden) {
            self.menu_hidden = !self.menu_hidden;
        }
        // The painting stays while the menu is out of the way, and a while after it comes back.
        self.hold_until = hold_until(self.menu_hidden, self.hold_until, now);
        true
    }
}

/// How far into its drift a painting is at `now`: its zoom, and which way it is pushed.
fn drift(shown: &Shown, now: f64) -> (f32, (f32, f32)) {
    let lived = ((now - shown.arrived) / (SECONDS_EACH + FADE)).clamp(0.0, 1.0) as f32;
    (1.0 + DRIFT_ZOOM * lived, drift_direction(shown.painting))
}

/// Draws a texture so that it covers `rect` whole, cropped on the sides it overflows, and enlarged by `zoom` about a
/// point that moves towards `direction` as it grows, so the picture drifts as it swells.
fn cover(
    painter: &egui::Painter,
    texture: &egui::TextureHandle,
    rect: Rect,
    tint: Color32,
    (zoom, direction): (f32, (f32, f32)),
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
    let (room_x, room_y) = ((1.0 - view_x) / 2.0, (1.0 - view_y) / 2.0);
    let (centre_x, centre_y) = (
        0.5 + direction.0 * (room_x - (1.0 - shown_x) / 2.0).max(0.0),
        0.5 + direction.1 * (room_y - (1.0 - shown_y) / 2.0).max(0.0),
    );
    let uv = Rect::from_min_max(
        pos2(centre_x - view_x / 2.0, centre_y - view_y / 2.0),
        pos2(centre_x + view_x / 2.0, centre_y + view_y / 2.0),
    );
    painter.image(texture.id(), rect, uv, tint);
}

/// The title of the painting, its painter and its year, in the bottom right corner: a link to its page.
///
/// `away` is how far it has slid off to the right: 0 in its place, 1 gone. Returns whether it was right-clicked,
/// which hides the menu, or brings it back.
fn credit_corner(ui: &mut egui::Ui, painting: &Painting, away: f32, menu_hidden: bool) -> bool {
    if away >= 1.0 {
        return false;
    }
    let mut toggled = false;
    egui::Area::new(egui::Id::new("painting credit"))
        .anchor(
            egui::Align2::RIGHT_BOTTOM,
            vec2(-18.0 + away * CREDIT_TRAVEL, -16.0),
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
            toggled = response.secondary_clicked();
            let hint = if menu_hidden {
                "Open its Wikipedia page\nRight-click to bring the menu back"
            } else {
                "Open its Wikipedia page\nRight-click to hide the menu and see the whole painting"
            };
            if response.on_hover_text(hint).clicked() {
                ui.ctx().open_url(egui::OpenUrl::new_tab(&painting.url));
            }
        });
    toggled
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
    fn a_painting_with_nudity_is_marked_and_the_rest_are_not() {
        let text = "a.jpg\tVenus\tBotticelli\t1485\thttps://en.wikipedia.org/wiki/The_Birth_of_Venus\tmature\n\
                    b.jpg\tHay\tConstable\t1821\thttps://en.wikipedia.org/wiki/The_Hay_Wain\n";
        let paintings = parse(text);
        assert!(paintings[0].mature);
        assert!(!paintings[1].mature);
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
            menu_hidden: false,
            hold_until: 0.0,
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
            menu_hidden: false,
            hold_until: 0.0,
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
            let mut order = shuffle((0..13).collect(), seed);
            order.sort_unstable();
            assert_eq!(order, (0..13).collect::<Vec<_>>());
        }
        assert!(shuffle(Vec::new(), 5).is_empty());
        assert_eq!(shuffle(vec![0], 5), vec![0]);
    }
}
