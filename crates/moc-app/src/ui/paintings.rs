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
const FADE: f64 = 1.6;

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
                Some(shown) if now - shown.arrived >= SECONDS_EACH && self.order.len() > 1 => {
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
    pub fn draw(&mut self, ui: &mut egui::Ui, rect: Rect) -> bool {
        let now = ui.input(|input| input.time);
        let ctx = ui.ctx().clone();
        self.advance(&ctx, now);
        let Some(current) = &self.current else {
            ctx.request_repaint_after(Duration::from_millis(100));
            return false;
        };
        let fade = ((now - current.arrived) / FADE).clamp(0.0, 1.0) as f32;
        let painter = ui.painter();
        if let Some(previous) = &self.previous {
            cover(painter, &previous.texture, rect, Color32::WHITE);
        }
        cover(
            painter,
            &current.texture,
            rect,
            Color32::WHITE.gamma_multiply(fade),
        );
        // Darkened a little, so that whatever is written over it can be read.
        painter.rect_filled(rect, 0.0, Color32::from_black_alpha(70));

        // Awake only for the fade and the turn of the next picture.
        ctx.request_repaint_after(Duration::from_millis(if fade < 1.0 { 16 } else { 500 }));

        let credit = self.paintings[current.painting].clone();
        credit_corner(ui, &credit);
        true
    }
}

/// Draws a texture so that it covers `rect` whole, cropped on the sides it overflows.
fn cover(painter: &egui::Painter, texture: &egui::TextureHandle, rect: Rect, tint: Color32) {
    let [width, height] = texture.size();
    let (image, screen) = (
        width as f32 / height.max(1) as f32,
        rect.width() / rect.height().max(1.0),
    );
    let uv = if image > screen {
        let shown = screen / image;
        Rect::from_min_max(
            pos2((1.0 - shown) / 2.0, 0.0),
            pos2((1.0 + shown) / 2.0, 1.0),
        )
    } else {
        let shown = image / screen;
        Rect::from_min_max(
            pos2(0.0, (1.0 - shown) / 2.0),
            pos2(1.0, (1.0 + shown) / 2.0),
        )
    };
    painter.image(texture.id(), rect, uv, tint);
}

/// The title of the painting, its painter and its year, in the bottom right corner: a link to its page.
fn credit_corner(ui: &mut egui::Ui, painting: &Painting) {
    egui::Area::new(egui::Id::new("painting credit"))
        .anchor(egui::Align2::RIGHT_BOTTOM, vec2(-18.0, -16.0))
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
            if response.on_hover_text("Open its Wikipedia page").clicked() {
                ui.ctx().open_url(egui::OpenUrl::new_tab(&painting.url));
            }
        });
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
        for known in ["Liberty Leading the People", "The Birth of Venus"] {
            if let Some(painting) = paintings.iter().find(|painting| painting.title == known) {
                assert!(painting.mature, "{known} shows nudity");
            }
        }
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
