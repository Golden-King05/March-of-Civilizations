//! The Art Gallery: every painting that can come up behind the title screen, to look through and to look at whole.
//!
//! It opens from the chip under the painting's name, which is there while the menu is out of the way (right-click the
//! name). A player can search by title or painter, narrow by when it was made or by style, and sort. Picking one shows
//! the whole of it, not the part of it that fills the screen behind the menu.
//!
//! Pictures are read off the main thread: small copies for the grid, as the cards come into view, and the full picture
//! of the one being looked at.

use std::collections::HashMap;
use std::path::Path;
use std::sync::mpsc::{Receiver, TryRecvError, channel};

use egui::{Color32, CornerRadius, Rect, Sense, Stroke, pos2, vec2};

use super::icons::Icon;
use super::paintings::{Painting, Period, Style, start_year};
use super::{kit, theme};

/// The most pictures being read at once for the grid.
const MAX_LOADING: usize = 4;
/// The size, in pixels, a picture in the grid is scaled down to.
const THUMB_PIXELS: u32 = 480;
/// The picture's box on a card, in points.
const THUMB_BOX: egui::Vec2 = vec2(236.0, 156.0);
/// The room a card takes below its picture for the name and painter.
const CARD_TEXT: f32 = 46.0;

/// What the grid is ordered by.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum Sort {
    /// Oldest first.
    #[default]
    Year,
    Title,
    Artist,
}

impl Sort {
    const ALL: [Sort; 3] = [Sort::Year, Sort::Title, Sort::Artist];

    fn label(self) -> &'static str {
        match self {
            Sort::Year => "Oldest first",
            Sort::Title => "Title",
            Sort::Artist => "Painter",
        }
    }
}

/// A picture on its way, or here, or not to be had.
enum Slot {
    Loading(Receiver<Option<egui::ColorImage>>),
    Ready(egui::TextureHandle),
    Failed,
}

impl Slot {
    fn texture(&self) -> Option<&egui::TextureHandle> {
        match self {
            Slot::Ready(texture) => Some(texture),
            _ => None,
        }
    }

    /// Takes in the picture when it has been read.
    fn poll(&mut self, ctx: &egui::Context, name: String) {
        if let Slot::Loading(receiver) = self {
            match receiver.try_recv() {
                Ok(Some(image)) => {
                    *self =
                        Slot::Ready(ctx.load_texture(name, image, egui::TextureOptions::LINEAR));
                }
                Ok(None) | Err(TryRecvError::Disconnected) => *self = Slot::Failed,
                Err(TryRecvError::Empty) => {}
            }
        }
    }
}

/// Reads a picture on another thread, scaled down to fit `within` pixels if given, and wakes the screen when done.
fn read(ctx: &egui::Context, path: std::path::PathBuf, within: Option<u32>) -> Slot {
    let (sender, receiver) = channel();
    let ctx = ctx.clone();
    std::thread::spawn(move || {
        let decoded = std::fs::read(&path)
            .ok()
            .and_then(|bytes| image::load_from_memory(&bytes).ok())
            .map(|picture| {
                let picture = match within {
                    Some(side) => picture.thumbnail(side, side),
                    None => picture,
                };
                let rgba = picture.to_rgba8();
                egui::ColorImage::from_rgba_unmultiplied(
                    [rgba.width() as usize, rgba.height() as usize],
                    rgba.as_raw(),
                )
            });
        let _ = sender.send(decoded);
        ctx.request_repaint();
    });
    Slot::Loading(receiver)
}

/// Lower case with the common accents taken off, so that "eugene" finds Eugène and "durer" finds Dürer.
fn fold(text: &str) -> String {
    text.chars()
        .flat_map(char::to_lowercase)
        .map(|c| match c {
            'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' => 'a',
            'ç' => 'c',
            'è' | 'é' | 'ê' | 'ë' => 'e',
            'ì' | 'í' | 'î' | 'ï' => 'i',
            'ñ' => 'n',
            'ò' | 'ó' | 'ô' | 'õ' | 'ö' | 'ø' => 'o',
            'ù' | 'ú' | 'û' | 'ü' => 'u',
            'ý' | 'ÿ' => 'y',
            other => other,
        })
        .collect()
}

/// What the gallery is asked to show.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct Filter {
    pub query: String,
    pub period: Option<Period>,
    pub style: Option<Style>,
    pub sort: Sort,
}

/// The paintings to list, as indexes into `paintings`, for a player who may (`adult`) or may not see those with
/// nudity: those whose title or painter holds every word of the search, that were made in the period and in the
/// style picked, in the order asked for.
pub fn listing(paintings: &[Painting], adult: bool, filter: &Filter) -> Vec<usize> {
    let words: Vec<String> = fold(&filter.query)
        .split_whitespace()
        .map(str::to_owned)
        .collect();
    let mut found: Vec<usize> = (0..paintings.len())
        .filter(|&index| {
            let painting = &paintings[index];
            if painting.mature && !adult {
                return false;
            }
            if filter.period.is_some() && painting.period() != filter.period {
                return false;
            }
            if filter.style.is_some() && painting.style != filter.style {
                return false;
            }
            let text = fold(&format!("{} {}", painting.title, painting.artist));
            words.iter().all(|word| text.contains(word.as_str()))
        })
        .collect();
    let year = |index: &usize| start_year(&paintings[*index].year).unwrap_or(i32::MAX);
    match filter.sort {
        Sort::Year => found.sort_by_key(|index| (year(index), *index)),
        Sort::Title => found.sort_by_key(|&index| (fold(&paintings[index].title), index)),
        Sort::Artist => {
            found.sort_by_key(|&index| (fold(&paintings[index].artist), year(&index), index))
        }
    }
    found
}

/// The window itself, and what it remembers between frames.
#[derive(Default)]
pub struct Gallery {
    open: bool,
    filter: Filter,
    /// The painting being looked at whole, if one is.
    viewing: Option<usize>,
    thumbs: HashMap<usize, Slot>,
    full: Option<(usize, Slot)>,
}

impl Gallery {
    pub fn open(&mut self) {
        self.open = true;
    }

    /// Puts the gallery away. What was searched for is kept for the next time it is opened; the pictures being
    /// looked at whole are let go of.
    pub fn close(&mut self) {
        self.open = false;
        self.viewing = None;
        self.full = None;
    }

    pub fn is_open(&self) -> bool {
        self.open
    }

    /// Draws the gallery while it is open.
    pub fn show(
        &mut self,
        ctx: &egui::Context,
        paintings: &[Painting],
        folder: &Path,
        adult: bool,
    ) {
        if !self.open {
            return;
        }
        // Escape steps back: from a picture to the grid, from the grid to the title screen.
        if ctx.input(|input| input.key_pressed(egui::Key::Escape)) {
            if self.viewing.is_some() {
                self.viewing = None;
                self.full = None;
            } else {
                self.close();
                return;
            }
        }
        let screen = ctx.content_rect();
        // A dim ground that also keeps clicks from reaching what is under it.
        egui::Area::new(egui::Id::new("gallery ground"))
            .order(egui::Order::Middle)
            .fixed_pos(screen.min)
            .show(ctx, |ui| {
                let (rect, _) = ui.allocate_exact_size(screen.size(), Sense::click_and_drag());
                ui.painter()
                    .rect_filled(rect, 0.0, Color32::from_black_alpha(190));
            });

        let size = (screen.size() - vec2(72.0, 72.0))
            .min(vec2(1500.0, 1000.0))
            .max(vec2(320.0, 260.0));
        let mut close = false;
        egui::Window::new("Art Gallery")
            .title_bar(false)
            .collapsible(false)
            .resizable(false)
            .frame(kit::panel_frame().corner_radius(CornerRadius::same(theme::rounding() + 2)))
            .anchor(egui::Align2::CENTER_CENTER, vec2(0.0, 0.0))
            .show(ctx, |ui| {
                // The frame takes 32 across and 28 down of the room.
                ui.set_min_size(size - vec2(32.0, 28.0));
                ui.set_max_size(size - vec2(32.0, 28.0));
                let subtitle = format!(
                    "{} paintings",
                    listing(paintings, adult, &Filter::default()).len()
                );
                if kit::panel_header(ui, Some(Icon::Gallery), "Art Gallery", Some(&subtitle)) {
                    close = true;
                }
                ui.add_space(6.0);
                match self.viewing {
                    Some(index) if index < paintings.len() => {
                        self.view(ui, ctx, paintings, folder, adult, index)
                    }
                    _ => self.grid(ui, ctx, paintings, folder, adult),
                }
            });
        if close {
            self.close();
        }
    }

    /// The search, the filters and the cards.
    fn grid(
        &mut self,
        ui: &mut egui::Ui,
        ctx: &egui::Context,
        paintings: &[Painting],
        folder: &Path,
        adult: bool,
    ) {
        ui.horizontal(|ui| {
            ui.add(
                egui::TextEdit::singleline(&mut self.filter.query)
                    .hint_text("Search by title or painter")
                    .desired_width(280.0),
            );
            ui.add_space(10.0);
            ui.label(egui::RichText::new("Sort").color(theme::text_dim()));
            for sort in Sort::ALL {
                if kit::chip(ui, sort.label(), self.filter.sort == sort).clicked() {
                    self.filter.sort = sort;
                }
            }
        });
        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| {
            ui.label(egui::RichText::new("Made").color(theme::text_dim()));
            if kit::chip(ui, "Any time", self.filter.period.is_none()).clicked() {
                self.filter.period = None;
            }
            for period in Period::ALL {
                if kit::chip(ui, period.label(), self.filter.period == Some(period)).clicked() {
                    self.filter.period = Some(period);
                }
            }
        });
        ui.add_space(2.0);
        ui.horizontal_wrapped(|ui| {
            ui.label(egui::RichText::new("Style").color(theme::text_dim()));
            if kit::chip(ui, "Any style", self.filter.style.is_none()).clicked() {
                self.filter.style = None;
            }
            for style in Style::ALL {
                if kit::chip(ui, style.label(), self.filter.style == Some(style)).clicked() {
                    self.filter.style = Some(style);
                }
            }
        });
        ui.add_space(4.0);
        kit::rule(ui);

        let found = listing(paintings, adult, &self.filter);
        let total = listing(paintings, adult, &Filter::default()).len();
        if found.len() != total {
            ui.label(
                egui::RichText::new(format!("{} of {total} paintings", found.len()))
                    .size(12.5)
                    .color(theme::text_dim()),
            );
        }
        if found.is_empty() {
            kit::empty_note(
                ui,
                "No painting matches. Try fewer words, or set the period and style back to any.",
            );
            return;
        }

        // Pictures already read are taken in; more are started for the cards on view, a few at a time.
        let mut loading = self
            .thumbs
            .values()
            .filter(|slot| matches!(slot, Slot::Loading(_)))
            .count();
        for (&index, slot) in &mut self.thumbs {
            slot.poll(ctx, format!("gallery thumb {index}"));
        }
        let mut picked = None;
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = vec2(12.0, 12.0);
                    for &index in &found {
                        let card = card_size();
                        let (rect, response) = ui.allocate_exact_size(card, Sense::click());
                        if !ui.is_rect_visible(rect) {
                            continue;
                        }
                        if loading < MAX_LOADING && !self.thumbs.contains_key(&index) {
                            let path = folder.join(&paintings[index].file);
                            self.thumbs
                                .insert(index, read(ctx, path, Some(THUMB_PIXELS)));
                            loading += 1;
                        }
                        draw_card(
                            ui,
                            rect,
                            &response,
                            &paintings[index],
                            self.thumbs.get(&index),
                        );
                        if response.clicked() {
                            picked = Some(index);
                        }
                    }
                });
            });
        if let Some(index) = picked {
            self.look_at(ctx, folder, paintings, index);
        }
    }

    /// Opens one painting whole.
    fn look_at(
        &mut self,
        ctx: &egui::Context,
        folder: &Path,
        paintings: &[Painting],
        index: usize,
    ) {
        self.viewing = Some(index);
        self.full = Some((index, read(ctx, folder.join(&paintings[index].file), None)));
    }

    /// One painting, the whole of it, with what is known of it.
    fn view(
        &mut self,
        ui: &mut egui::Ui,
        ctx: &egui::Context,
        paintings: &[Painting],
        folder: &Path,
        adult: bool,
        index: usize,
    ) {
        let list = listing(paintings, adult, &self.filter);
        let place = list.iter().position(|&i| i == index);
        let painting = &paintings[index];
        let mut step: Option<isize> = None;
        let mut back = false;
        ui.horizontal(|ui| {
            if kit::button_icon(ui, Icon::ChevronLeft, "Back to all the paintings").clicked() {
                back = true;
            }
            ui.label(egui::RichText::new("All paintings").color(theme::text_dim()));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if kit::button_icon(ui, Icon::ChevronRight, "The next painting").clicked() {
                    step = Some(1);
                }
                if kit::button_icon(ui, Icon::ChevronLeft, "The one before").clicked() {
                    step = Some(-1);
                }
                if let Some(place) = place {
                    ui.label(
                        egui::RichText::new(format!("{} of {}", place + 1, list.len()))
                            .size(12.5)
                            .color(theme::text_dim()),
                    );
                }
            });
        });
        let (left, right) = ctx.input(|input| {
            (
                input.key_pressed(egui::Key::ArrowLeft),
                input.key_pressed(egui::Key::ArrowRight),
            )
        });
        if left {
            step = Some(-1);
        }
        if right {
            step = Some(1);
        }
        ui.add_space(4.0);

        // The picture takes what the words do not.
        let words_height = 92.0;
        let room = vec2(
            ui.available_width(),
            (ui.available_height() - words_height).max(120.0),
        );
        let (rect, _) = ui.allocate_exact_size(room, Sense::hover());
        ui.painter().rect_filled(
            rect,
            CornerRadius::same(theme::rounding()),
            theme::panel_sunken(),
        );
        if let Some((_, slot)) = &mut self.full {
            slot.poll(ctx, format!("gallery full {index}"));
        }
        let texture = self
            .full
            .as_ref()
            .filter(|(shown, _)| *shown == index)
            .and_then(|(_, slot)| slot.texture())
            .or_else(|| self.thumbs.get(&index).and_then(Slot::texture));
        match texture {
            Some(texture) => contain(ui.painter(), texture, rect.shrink(6.0)),
            None => {
                let failed = matches!(self.full, Some((_, Slot::Failed)));
                ui.painter().text(
                    rect.center(),
                    egui::Align2::CENTER_CENTER,
                    if failed {
                        "This picture could not be read"
                    } else {
                        "Opening the painting…"
                    },
                    theme::prose(16.0),
                    theme::text_dim(),
                );
            }
        }

        ui.add_space(8.0);
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                ui.label(
                    egui::RichText::new(&painting.title)
                        .font(theme::display(22.0))
                        .color(theme::text()),
                );
                ui.label(
                    egui::RichText::new(format!("{}, {}", painting.artist, painting.year))
                        .font(theme::prose(15.0))
                        .color(theme::text_dim()),
                );
                ui.add_space(2.0);
                ui.horizontal(|ui| {
                    if let Some(period) = painting.period() {
                        kit::pill(ui, period.label(), theme::info());
                    }
                    if let Some(style) = painting.style {
                        kit::pill(ui, style.label(), theme::accent());
                    }
                    if let Some(region) = painting.region {
                        kit::pill(ui, region.label(), theme::text_dim());
                    }
                });
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if kit::button_primary(ui, "Read about it").clicked() {
                    ctx.open_url(egui::OpenUrl::new_tab(&painting.url));
                }
            });
        });

        if back {
            self.viewing = None;
            self.full = None;
        } else if let (Some(step), Some(place)) = (step, place) {
            let next = (place as isize + step).rem_euclid(list.len() as isize) as usize;
            self.look_at(ctx, folder, paintings, list[next]);
        }
    }
}

fn card_size() -> egui::Vec2 {
    vec2(THUMB_BOX.x + 16.0, THUMB_BOX.y + 16.0 + CARD_TEXT)
}

/// Draws a texture whole inside `rect`, as large as it will go without being cut or stretched.
fn contain(painter: &egui::Painter, texture: &egui::TextureHandle, rect: Rect) {
    let [width, height] = texture.size();
    let scale = (rect.width() / width.max(1) as f32).min(rect.height() / height.max(1) as f32);
    let shown = vec2(width as f32, height as f32) * scale;
    let at = Rect::from_center_size(rect.center(), shown);
    painter.image(
        texture.id(),
        at,
        Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
        Color32::WHITE,
    );
}

/// One card of the grid: the painting whole in its box, then its name and painter.
fn draw_card(
    ui: &mut egui::Ui,
    rect: Rect,
    response: &egui::Response,
    painting: &Painting,
    slot: Option<&Slot>,
) {
    let painter = ui.painter_at(rect);
    painter.rect(
        rect,
        CornerRadius::same(theme::rounding()),
        if response.hovered() {
            theme::panel_raised().lerp_to_gamma(theme::accent(), 0.12)
        } else {
            theme::panel_raised()
        },
        Stroke::new(
            1.0,
            if response.hovered() {
                theme::accent()
            } else {
                theme::border()
            },
        ),
        egui::StrokeKind::Inside,
    );
    let picture = Rect::from_min_size(rect.min + vec2(8.0, 8.0), THUMB_BOX);
    painter.rect_filled(picture, CornerRadius::same(2), theme::panel_sunken());
    match slot.and_then(Slot::texture) {
        Some(texture) => contain(&painter, texture, picture),
        None => {
            painter.text(
                picture.center(),
                egui::Align2::CENTER_CENTER,
                if matches!(slot, Some(Slot::Failed)) {
                    "No picture"
                } else {
                    "…"
                },
                theme::prose(14.0),
                theme::text_dim(),
            );
        }
    }
    let line = |text: &str, font: egui::FontId, colour: Color32| {
        let mut job = egui::text::LayoutJob::simple_singleline(text.to_owned(), font, colour);
        job.wrap = egui::text::TextWrapping {
            max_width: THUMB_BOX.x,
            max_rows: 1,
            break_anywhere: true,
            overflow_character: Some('…'),
        };
        painter.layout_job(job)
    };
    let top = picture.bottom() + 6.0;
    let title = line(&painting.title, theme::strong(14.0), theme::text());
    let artist = line(
        &format!("{}, {}", painting.artist, painting.year),
        theme::prose(12.5),
        theme::text_dim(),
    );
    let title_height = title.size().y;
    painter.galley(pos2(picture.left(), top), title, theme::text());
    painter.galley(
        pos2(picture.left(), top + title_height + 2.0),
        artist,
        theme::text_dim(),
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::paintings::parse;

    fn sample() -> Vec<Painting> {
        parse(
            "a.jpg\tThe Night Watch\tRembrandt van Rijn\t1642\thttps://e.org/a\tstyle:baroque\n\
             b.jpg\tThe Birth of Venus\tSandro Botticelli\tc. 1485\thttps://e.org/b\tmature\tstyle:renaissance\n\
             c.jpg\tStarry Night\tVincent van Gogh\t1889\thttps://e.org/c\tstyle:post_impressionist\n\
             d.jpg\tLiberty Leading the People\tEugène Delacroix\t1830\thttps://e.org/d\tstyle:romantic\n\
             e.jpg\tThe Weighing of the Heart\tScribe Hunefer\tc. 1275 BC\thttps://e.org/e\tstyle:ancient\n",
        )
    }

    fn titles(paintings: &[Painting], found: &[usize]) -> Vec<String> {
        found.iter().map(|&i| paintings[i].title.clone()).collect()
    }

    #[test]
    fn years_are_read_out_of_dates() {
        assert_eq!(start_year("1642"), Some(1642));
        assert_eq!(start_year("c. 1485"), Some(1485));
        assert_eq!(start_year("1884–86"), Some(1884));
        assert_eq!(start_year("c. 1275 BC"), Some(-1275));
        assert_eq!(start_year("undated"), None);
        assert_eq!(Period::of_year(-1275), Period::Before1400);
        assert_eq!(Period::of_year(1642), Period::Y1600s);
        assert_eq!(Period::of_year(1899), Period::Late1800s);
        assert_eq!(Period::of_year(1903), Period::From1900);
    }

    #[test]
    fn a_search_finds_by_title_or_painter_without_minding_case_or_accents() {
        let paintings = sample();
        let by = |query: &str| {
            listing(
                &paintings,
                true,
                &Filter {
                    query: query.to_owned(),
                    ..Filter::default()
                },
            )
        };
        assert_eq!(by("night").len(), 2, "a word in either title");
        assert_eq!(titles(&paintings, &by("watch")), ["The Night Watch"]);
        assert_eq!(titles(&paintings, &by("GOGH")), ["Starry Night"]);
        assert_eq!(by("eugene").len(), 1, "Eugène is found without the accent");
        assert_eq!(by("van").len(), 2, "painters' names are searched too");
        assert_eq!(
            by("the night rembrandt").len(),
            1,
            "every word must be there"
        );
        assert!(by("nothing like it").is_empty());
        assert_eq!(by("").len(), 5);
    }

    #[test]
    fn the_period_and_style_narrow_the_list_and_sorting_orders_it() {
        let paintings = sample();
        let with = |period, style, sort| {
            listing(
                &paintings,
                true,
                &Filter {
                    period,
                    style,
                    sort,
                    ..Filter::default()
                },
            )
        };
        assert_eq!(
            titles(&paintings, &with(None, None, Sort::Year)),
            [
                "The Weighing of the Heart",
                "The Birth of Venus",
                "The Night Watch",
                "Liberty Leading the People",
                "Starry Night"
            ]
        );
        assert_eq!(
            titles(&paintings, &with(Some(Period::Late1800s), None, Sort::Year)),
            ["Starry Night"]
        );
        assert_eq!(
            titles(&paintings, &with(None, Some(Style::Baroque), Sort::Year)),
            ["The Night Watch"]
        );
        assert!(with(Some(Period::Y1600s), Some(Style::Romantic), Sort::Year).is_empty());
        assert_eq!(
            titles(&paintings, &with(None, None, Sort::Title))[0],
            "Liberty Leading the People"
        );
        assert_eq!(
            titles(&paintings, &with(None, None, Sort::Artist)),
            [
                "Liberty Leading the People",
                "The Night Watch",
                "The Birth of Venus",
                "The Weighing of the Heart",
                "Starry Night"
            ],
            "by the painter's name as it is written: Eugène, Rembrandt, Sandro, Scribe, Vincent"
        );
    }

    #[test]
    fn paintings_with_nudity_are_left_out_for_those_not_known_to_be_adults() {
        let paintings = sample();
        let filter = Filter::default();
        assert_eq!(listing(&paintings, false, &filter).len(), 4);
        assert_eq!(listing(&paintings, true, &filter).len(), 5);
        let venus = Filter {
            query: "venus".to_owned(),
            ..Filter::default()
        };
        assert!(listing(&paintings, false, &venus).is_empty());
    }

    #[test]
    fn every_bundled_painting_has_a_style_and_a_period() {
        let text = std::fs::read_to_string(
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/paintings/paintings.tsv"),
        )
        .expect("the list of paintings");
        let paintings = parse(&text);
        assert!(paintings.len() > 50);
        for painting in &paintings {
            assert!(painting.style.is_some(), "{} has no style", painting.file);
            assert!(painting.period().is_some(), "{} has no year", painting.file);
        }
        for style in Style::ALL {
            assert!(
                paintings
                    .iter()
                    .any(|painting| painting.style == Some(style)),
                "no painting is {}",
                style.label()
            );
            assert_eq!(Style::from_key(style.key()), Some(style));
        }
        for period in Period::ALL {
            assert!(
                paintings
                    .iter()
                    .any(|painting| painting.period() == Some(period)),
                "no painting is from {}",
                period.label()
            );
        }
    }

    /// Draws the gallery, in the grid and on one painting, in every look, over two passes.
    #[test]
    fn the_gallery_draws_in_every_look_and_opens_a_painting() {
        let paintings = sample();
        let folder = std::env::temp_dir().join("moc-gallery-test-no-pictures");
        for kind in [
            theme::Kind::Parchment,
            theme::Kind::BrassInk,
            theme::Kind::Modern,
        ] {
            let ctx = egui::Context::default();
            theme::install(&ctx);
            theme::set_kind(kind);
            let mut gallery = Gallery::default();
            gallery.open();
            let run = |gallery: &mut Gallery, ctx: &egui::Context| {
                for _ in 0..2 {
                    let _ = ctx.run_ui(egui::RawInput::default(), |ui| {
                        gallery.show(ui.ctx(), &paintings, &folder, true);
                    });
                }
            };
            run(&mut gallery, &ctx);
            assert!(gallery.is_open());
            gallery.look_at(&ctx, &folder, &paintings, 2);
            run(&mut gallery, &ctx);
            assert_eq!(gallery.viewing, Some(2));
            gallery.filter.query = "no such painting".to_owned();
            gallery.viewing = None;
            run(&mut gallery, &ctx);
            gallery.close();
            assert!(!gallery.is_open());
            assert!(gallery.viewing.is_none() && gallery.full.is_none());
        }
    }

    #[test]
    fn escape_steps_back_from_a_painting_and_then_closes() {
        let paintings = sample();
        let folder = std::env::temp_dir().join("moc-gallery-test-no-pictures");
        let ctx = egui::Context::default();
        theme::install(&ctx);
        let mut gallery = Gallery::default();
        gallery.open();
        gallery.look_at(&ctx, &folder, &paintings, 0);
        let escape = || egui::RawInput {
            events: vec![egui::Event::Key {
                key: egui::Key::Escape,
                physical_key: Some(egui::Key::Escape),
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            }],
            ..Default::default()
        };
        let _ = ctx.run_ui(escape(), |ui| {
            gallery.show(ui.ctx(), &paintings, &folder, true)
        });
        assert!(gallery.is_open() && gallery.viewing.is_none());
        let _ = ctx.run_ui(escape(), |ui| {
            gallery.show(ui.ctx(), &paintings, &folder, true)
        });
        assert!(!gallery.is_open());
    }
}
