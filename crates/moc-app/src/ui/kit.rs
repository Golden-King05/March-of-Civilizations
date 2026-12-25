//! The building blocks every screen is made of: panel frames and headers, tabs, section titles, figure rows, cards and
//! buttons. They read the colours and fonts from the [`theme`](super::theme), so a screen built from them changes with the
//! look, and every screen shares one rhythm.
#![allow(dead_code)] // adopted screen by screen as the interface is rebuilt

use egui::{Color32, CornerRadius, Margin, Response, RichText, Sense, Stroke, Ui, vec2};

use super::icons::{self, Icon};
use super::theme;
use moc_core::tr;

fn round() -> CornerRadius {
    CornerRadius::same(theme::rounding())
}

/// The frame of a side panel: the panel colour, a trim along the edge it meets the map on, and room inside.
pub fn panel_frame() -> egui::Frame {
    egui::Frame::new()
        .fill(theme::panel())
        .stroke(Stroke::new(1.0, theme::border_strong()))
        .inner_margin(Margin::symmetric(16, 14))
}

/// A framed block of content with a second thin rule inside the first, the way a printed page is bordered. Modern
/// is flat, with only the one line.
pub fn framed<R>(ui: &mut Ui, add_contents: impl FnOnce(&mut Ui) -> R) -> egui::InnerResponse<R> {
    let response = egui::Frame::new()
        .fill(theme::panel_raised())
        .stroke(Stroke::new(1.0, theme::border_strong()))
        .corner_radius(round())
        .inner_margin(Margin::symmetric(14, 12))
        .show(ui, add_contents);
    if theme::kind() != theme::Kind::Modern {
        ui.painter().rect_stroke(
            response.response.rect.shrink(3.0),
            round(),
            Stroke::new(1.0, theme::border().gamma_multiply(0.7)),
            egui::StrokeKind::Inside,
        );
    }
    response
}

/// A card: a raised block that groups a few related figures. `lit` marks the one that is selected.
pub fn card<R>(
    ui: &mut Ui,
    lit: bool,
    add_contents: impl FnOnce(&mut Ui) -> R,
) -> egui::InnerResponse<R> {
    egui::Frame::new()
        .fill(if lit {
            theme::panel_raised().lerp_to_gamma(theme::accent(), 0.12)
        } else {
            theme::panel_raised()
        })
        .stroke(Stroke::new(
            1.0,
            if lit {
                theme::accent()
            } else {
                theme::border()
            },
        ))
        .corner_radius(round())
        .inner_margin(Margin::symmetric(12, 10))
        .show(ui, add_contents)
}

/// A divider: a fine rule with a small diamond in the middle in the serif looks, a plain line in Modern.
pub fn rule(ui: &mut Ui) {
    let width = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(vec2(width, 10.0), Sense::hover());
    let painter = ui.painter();
    let y = rect.center().y;
    if theme::kind() == theme::Kind::Modern {
        painter.hline(rect.x_range(), y, Stroke::new(1.0, theme::border()));
        return;
    }
    let mid = rect.center().x;
    let gap = 9.0;
    let trim = Stroke::new(1.0, theme::border_strong());
    painter.hline(rect.left()..=mid - gap, y, trim);
    painter.hline(mid + gap..=rect.right(), y, trim);
    painter.add(egui::Shape::convex_polygon(
        vec![
            egui::pos2(mid, y - 4.0),
            egui::pos2(mid + 4.0, y),
            egui::pos2(mid, y + 4.0),
            egui::pos2(mid - 4.0, y),
        ],
        theme::accent(),
        Stroke::NONE,
    ));
}

/// The head of a panel: an icon, the title in the display face, a line of what it is for, and a close button on the
/// right. Returns whether close was pressed.
pub fn panel_header(ui: &mut Ui, icon: Option<Icon>, title: &str, subtitle: Option<&str>) -> bool {
    let mut closed = false;
    ui.horizontal(|ui| {
        if let Some(icon) = icon {
            icons::icon(ui, icon, 26.0, theme::accent());
        }
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 1.0;
            ui.label(
                RichText::new(title)
                    .font(theme::display(24.0))
                    .color(theme::text()),
            );
            if let Some(subtitle) = subtitle {
                ui.label(RichText::new(subtitle).size(12.5).color(theme::text_dim()));
            }
        });
        ui.with_layout(egui::Layout::right_to_left(egui::Align::TOP), |ui| {
            if button_icon(ui, Icon::Close, &tr!("common.close")).clicked() {
                closed = true;
            }
        });
    });
    ui.add_space(2.0);
    rule(ui);
    closed
}

/// A heading for a group of figures: small capitals in the accent colour, with a rule that runs on to the edge.
pub fn section<R>(ui: &mut Ui, title: &str, add_contents: impl FnOnce(&mut Ui) -> R) -> R {
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        ui.label(
            RichText::new(title.to_uppercase())
                .font(theme::strong(12.0))
                .color(theme::accent()),
        );
        let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 12.0), Sense::hover());
        ui.painter().hline(
            rect.x_range(),
            rect.center().y,
            Stroke::new(1.0, theme::border()),
        );
    });
    ui.add_space(2.0);
    add_contents(ui)
}

/// A strip of tabs. The one in use is lit with an accent line under it. Returns whether another was picked.
/// Tabs close up to fit the width they have, and go on to a second row if the words alone are too many.
pub fn tabs(ui: &mut Ui, current: &mut usize, labels: &[&str]) -> bool {
    const SPACING: f32 = 4.0;
    let mut changed = false;
    let words: f32 = labels
        .iter()
        .map(|label| {
            ui.painter()
                .layout_no_wrap((*label).to_owned(), theme::strong(14.0), theme::text())
                .size()
                .x
        })
        .sum();
    let count = labels.len() as f32;
    let room = ui.available_width() - words - SPACING * (count - 1.0).max(0.0);
    let padding = (room / count.max(1.0)).floor().clamp(8.0, 22.0);
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = SPACING;
        for (index, label) in labels.iter().enumerate() {
            let selected = *current == index;
            let font = theme::strong(14.0);
            let galley = ui.painter().layout_no_wrap(
                (*label).to_owned(),
                font,
                if selected {
                    theme::accent_hi()
                } else {
                    theme::text_dim()
                },
            );
            let size = vec2(galley.size().x + padding, 30.0);
            let (rect, response) = ui.allocate_exact_size(size, Sense::click());
            if ui.is_rect_visible(rect) {
                if response.hovered() && !selected {
                    ui.painter().rect_filled(
                        rect,
                        CornerRadius::same(theme::rounding()),
                        theme::panel_raised(),
                    );
                }
                let colour = if selected {
                    theme::accent_hi()
                } else if response.hovered() {
                    theme::text()
                } else {
                    theme::text_dim()
                };
                ui.painter().galley(
                    egui::pos2(
                        rect.center().x - galley.size().x / 2.0,
                        rect.center().y - galley.size().y / 2.0,
                    ),
                    galley,
                    colour,
                );
                if selected {
                    ui.painter().hline(
                        rect.x_range(),
                        rect.bottom() - 1.0,
                        Stroke::new(2.0, theme::accent()),
                    );
                }
            }
            if response.clicked() && !selected {
                *current = index;
                changed = true;
            }
        }
    });
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 1.0), Sense::hover());
    ui.painter().hline(
        rect.x_range(),
        rect.center().y,
        Stroke::new(1.0, theme::border()),
    );
    changed
}

/// A figure with its name: the name dim on the left, the figure on the right.
pub fn stat_row(ui: &mut Ui, label: &str, value: impl Into<String>) {
    stat_row_in(ui, label, value, theme::text());
}

/// [`stat_row`] with the figure in a colour: good, warning or danger.
pub fn stat_row_in(ui: &mut Ui, label: &str, value: impl Into<String>, colour: Color32) {
    ui.horizontal(|ui| {
        ui.label(RichText::new(label).color(theme::text_dim()));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(
                RichText::new(value.into())
                    .font(theme::strong(15.0))
                    .color(colour),
            );
        });
    });
}

/// A big figure over its label, for the numbers a panel is about.
pub fn kpi(ui: &mut Ui, label: &str, value: impl Into<String>, colour: Color32) {
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        ui.label(RichText::new(label).size(12.0).color(theme::text_dim()));
        ui.label(
            RichText::new(value.into())
                .font(theme::display(26.0))
                .color(colour),
        );
    });
}

/// A figure over time, oldest first, as a line with the ground under it filled. Its highest and lowest are written
/// in the corners where `marks` gives their words, and `readout` says what the point under the pointer is, told how
/// many places it is from the newest. Nothing is drawn of fewer than two points.
pub fn line_chart(
    ui: &mut Ui,
    values: &[f32],
    height: f32,
    colour: Color32,
    marks: Option<&dyn Fn(f32) -> String>,
    readout: &dyn Fn(f32, usize) -> String,
) {
    if values.len() < 2 {
        return;
    }
    let (rect, response) =
        ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::hover());
    let low = values.iter().copied().fold(f32::INFINITY, f32::min);
    let high = values.iter().copied().fold(f32::NEG_INFINITY, f32::max);
    let painter = ui.painter_at(rect);
    painter.rect(
        rect,
        round(),
        theme::panel_sunken(),
        Stroke::new(1.0, theme::border()),
        egui::StrokeKind::Inside,
    );
    // Room at the top and foot for the words, and a flat line down the middle where nothing has changed.
    let inset = if marks.is_some() { 15.0 } else { 4.0 };
    let plot = rect.shrink2(vec2(4.0, inset));
    let at = |index: usize, value: f32| {
        let along = index as f32 / (values.len() - 1) as f32;
        let up = if high > low {
            (value - low) / (high - low)
        } else {
            0.5
        };
        egui::pos2(
            plot.left() + along * plot.width(),
            plot.bottom() - up * plot.height(),
        )
    };
    let points: Vec<egui::Pos2> = values
        .iter()
        .enumerate()
        .map(|(index, &value)| at(index, value))
        .collect();
    let mut ground = egui::Mesh::default();
    let fill = colour.gamma_multiply(0.18);
    for point in &points {
        ground.colored_vertex(*point, fill);
        ground.colored_vertex(egui::pos2(point.x, plot.bottom()), fill);
    }
    for left in 0..points.len() as u32 - 1 {
        let first = left * 2;
        ground.add_triangle(first, first + 1, first + 2);
        ground.add_triangle(first + 1, first + 3, first + 2);
    }
    painter.add(egui::Shape::mesh(ground));
    painter.add(egui::Shape::line(points.clone(), Stroke::new(1.6, colour)));
    if let Some(words) = marks {
        let font = theme::prose(11.0);
        painter.text(
            rect.left_top() + vec2(6.0, 2.0),
            egui::Align2::LEFT_TOP,
            words(high),
            font.clone(),
            theme::text_dim(),
        );
        painter.text(
            rect.left_bottom() + vec2(6.0, -2.0),
            egui::Align2::LEFT_BOTTOM,
            words(low),
            font,
            theme::text_dim(),
        );
    }
    if let Some(pointer) = response.hover_pos() {
        let along = ((pointer.x - plot.left()) / plot.width()).clamp(0.0, 1.0);
        let index = (along * (values.len() - 1) as f32).round() as usize;
        let point = points[index];
        painter.vline(
            point.x,
            rect.y_range(),
            Stroke::new(1.0, theme::border_strong()),
        );
        painter.circle_filled(point, 3.0, colour);
        response.on_hover_text_at_pointer(readout(values[index], values.len() - 1 - index));
    }
}

/// A small label in a tinted pill.
pub fn pill(ui: &mut Ui, text: &str, colour: Color32) {
    let font = theme::strong(12.0);
    let galley = ui.painter().layout_no_wrap(text.to_owned(), font, colour);
    let (rect, _) = ui.allocate_exact_size(galley.size() + vec2(14.0, 6.0), Sense::hover());
    ui.painter().rect(
        rect,
        CornerRadius::same(99),
        colour.gamma_multiply(0.16),
        Stroke::new(1.0, colour.gamma_multiply(0.6)),
        egui::StrokeKind::Inside,
    );
    ui.painter()
        .galley(rect.center() - galley.size() / 2.0, galley, colour);
}

/// A small toggle in the shape of a pill, for choosing among a few things to filter by: lit when `selected`. Returns
/// the response, which is clicked when it is picked.
pub fn chip(ui: &mut Ui, text: &str, selected: bool) -> Response {
    let colour = if selected {
        theme::accent_hi()
    } else {
        theme::text_dim()
    };
    let galley = ui
        .painter()
        .layout_no_wrap(text.to_owned(), theme::strong(13.0), colour);
    let (rect, response) = ui.allocate_exact_size(galley.size() + vec2(20.0, 10.0), Sense::click());
    if ui.is_rect_visible(rect) {
        let fill = if selected {
            theme::panel_raised().lerp_to_gamma(theme::accent(), 0.25)
        } else if response.hovered() {
            theme::panel_raised()
        } else {
            theme::panel_sunken()
        };
        let line = if selected {
            theme::accent()
        } else if response.hovered() {
            theme::border_strong()
        } else {
            theme::border()
        };
        ui.painter().rect(
            rect,
            CornerRadius::same(99),
            fill,
            Stroke::new(1.0, line),
            egui::StrokeKind::Inside,
        );
        let colour = if selected || response.hovered() {
            if selected {
                theme::accent_hi()
            } else {
                theme::text()
            }
        } else {
            theme::text_dim()
        };
        ui.painter()
            .galley(rect.center() - galley.size() / 2.0, galley, colour);
    }
    response
}

/// The button for the main thing to do on a panel: filled with the accent.
pub fn button_primary(ui: &mut Ui, text: &str) -> Response {
    ui.add(
        egui::Button::new(
            RichText::new(text)
                .font(theme::strong(15.0))
                .color(theme::on_accent()),
        )
        .fill(theme::accent())
        .stroke(Stroke::new(1.0, theme::accent_hi()))
        .min_size(vec2(0.0, 30.0)),
    )
}

/// A button for something destructive: outlined in the danger colour.
pub fn button_danger(ui: &mut Ui, text: &str) -> Response {
    ui.add(
        egui::Button::new(
            RichText::new(text)
                .font(theme::strong(15.0))
                .color(theme::danger()),
        )
        .stroke(Stroke::new(1.0, theme::danger().gamma_multiply(0.7)))
        .min_size(vec2(0.0, 30.0)),
    )
}

/// Two lines for the top bar, a figure over what it is doing, that open something when clicked. Returns whether
/// it was.
pub fn readout_button(ui: &mut Ui, figure: &str, under: &str, tooltip: &str) -> bool {
    let response = ui
        .vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            ui.add(
                egui::Label::new(
                    RichText::new(figure)
                        .font(theme::display(20.0))
                        .color(theme::text()),
                )
                .selectable(false),
            );
            ui.add(
                egui::Label::new(RichText::new(under).size(12.0).color(theme::text_dim()))
                    .selectable(false),
            );
        })
        .response
        .interact(Sense::click());
    // The outline says it can be clicked, to a pointer and to a controller that has tabbed to it.
    if response.hovered() || response.has_focus() {
        ui.painter().rect_stroke(
            response.rect.expand(4.0),
            round(),
            Stroke::new(1.0, theme::accent()),
            egui::StrokeKind::Outside,
        );
    }
    response.on_hover_text(tooltip).clicked()
}

/// A square button with an icon in it and a tooltip to say what it does.
pub fn button_icon(ui: &mut Ui, icon: Icon, tooltip: &str) -> Response {
    let (rect, response) = ui.allocate_exact_size(vec2(28.0, 28.0), Sense::click());
    if ui.is_rect_visible(rect) {
        if response.hovered() {
            ui.painter().rect_filled(
                rect,
                round(),
                theme::panel_raised().lerp_to_gamma(theme::accent(), 0.2),
            );
        }
        icons::paint(
            ui.painter(),
            rect.shrink(6.0),
            icon,
            if response.hovered() {
                theme::accent_hi()
            } else {
                theme::text_dim()
            },
        );
    }
    response.on_hover_text(tooltip)
}

/// The id of a searchable list's search box.
fn search_box_id(id: impl egui::AsIdSalt) -> egui::Id {
    egui::Id::new("search combo").with(id)
}

/// A dropdown that can be searched, for any list too long to scan: countries, goods. The choices are listed by name,
/// the list stays open while the search box is used, and it closes on a choice. `first` is offered whatever is typed
/// ("every country"). Returns what was picked this frame.
pub fn search_combo<'a, T: Copy + PartialEq>(
    ui: &mut Ui,
    id: impl egui::AsIdSalt + Copy,
    shown: String,
    current: Option<T>,
    first: Option<(T, String)>,
    choices: impl IntoIterator<Item = (T, &'a str)>,
) -> Option<T> {
    let search = search_box_id(id);
    egui::ComboBox::from_id_salt(id)
        .selected_text(shown)
        .width(220.0)
        .height(330.0)
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
        .show_ui(ui, |ui| {
            let mut typed: String = ui.data(|data| data.get_temp(search)).unwrap_or_default();
            ui.add(
                egui::TextEdit::singleline(&mut typed)
                    .id(search)
                    .hint_text(tr!("kit.search"))
                    .desired_width(200.0),
            );
            let needle = typed.to_lowercase();
            let mut picked = None;
            if let Some((value, label)) = first
                && ui.selectable_label(current == Some(value), label).clicked()
            {
                picked = Some(value);
            }
            let mut listed: Vec<(T, &str)> = choices
                .into_iter()
                .filter(|(_, name)| name.to_lowercase().contains(&needle))
                .collect();
            listed.sort_by_cached_key(|(_, name)| name.to_lowercase());
            egui::ScrollArea::vertical()
                .max_height(260.0)
                .show(ui, |ui| {
                    for (value, name) in listed {
                        if ui.selectable_label(current == Some(value), name).clicked() {
                            picked = Some(value);
                        }
                    }
                });
            if picked.is_some() {
                typed.clear();
                ui.close();
            }
            ui.data_mut(|data| data.insert_temp(search, typed));
            picked
        })
        .inner
        .flatten()
}

/// A line of dim italic text for a place with nothing in it.
pub fn empty_note(ui: &mut Ui, text: &str) {
    ui.label(
        RichText::new(text)
            .italics()
            .size(13.0)
            .color(theme::text_dim()),
    );
}

/// A horizontal bar, `fraction` full, in `colour`, on a sunken track.
pub fn bar(ui: &mut Ui, fraction: f32, colour: Color32) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 8.0), Sense::hover());
    let radius = CornerRadius::same(4);
    ui.painter()
        .rect_filled(rect, radius, theme::panel_sunken());
    let mut fill = rect;
    fill.set_width(
        (rect.width() * fraction.clamp(0.0, 1.0)).max(if fraction > 0.0 { 4.0 } else { 0.0 }),
    );
    ui.painter().rect_filled(fill, radius, colour);
}

/// One button of the rail down the left edge: an icon over a short name. The one in use is lit with an accent bar
/// down its side; one with something waiting on it wears a count.
pub fn rail_button(
    ui: &mut Ui,
    icon: Icon,
    label: &str,
    active: bool,
    enabled: bool,
    badge: usize,
    tooltip: &str,
) -> Response {
    let size = vec2(ui.available_width(), 58.0);
    let (rect, response) = ui.allocate_exact_size(
        size,
        if enabled {
            Sense::click()
        } else {
            Sense::hover()
        },
    );
    if ui.is_rect_visible(rect) {
        let hovered = response.hovered() && enabled;
        let colour = if !enabled {
            theme::text_dim().gamma_multiply(0.45)
        } else if active {
            theme::accent_hi()
        } else if hovered {
            theme::text()
        } else {
            theme::text_dim()
        };
        let painter = ui.painter();
        if active {
            painter.rect_filled(rect, round(), theme::accent().gamma_multiply(0.16));
            painter.rect_filled(
                egui::Rect::from_min_size(
                    rect.left_top() + vec2(0.0, 10.0),
                    vec2(3.0, rect.height() - 20.0),
                ),
                CornerRadius::same(2),
                theme::accent(),
            );
        } else if hovered {
            painter.rect_filled(rect, round(), theme::panel_raised());
        }
        let icon_rect = egui::Rect::from_center_size(
            egui::pos2(rect.center().x, rect.top() + 20.0),
            vec2(24.0, 24.0),
        );
        icons::paint(painter, icon_rect, icon, colour);
        painter.text(
            egui::pos2(rect.center().x, rect.bottom() - 13.0),
            egui::Align2::CENTER_CENTER,
            label,
            theme::strong(11.5),
            colour,
        );
        if badge > 0 {
            let centre = egui::pos2(rect.center().x + 14.0, rect.top() + 9.0);
            painter.circle_filled(centre, 8.0, theme::danger());
            painter.text(
                centre,
                egui::Align2::CENTER_CENTER,
                badge.min(99).to_string(),
                theme::strong(10.0),
                Color32::WHITE,
            );
        }
    }
    response.on_hover_text(tooltip)
}

/// A fine line between groups of rail buttons.
pub fn rail_divider(ui: &mut Ui) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 9.0), Sense::hover());
    ui.painter().hline(
        rect.left() + 10.0..=rect.right() - 10.0,
        rect.center().y,
        Stroke::new(1.0, theme::border()),
    );
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_searchable_list_stays_open_while_searching_and_closes_on_a_choice() {
        let ctx = egui::Context::default();
        crate::ui::theme::install(&ctx);
        let mut button = egui::Pos2::ZERO;
        let mut picked = None;
        let mut frame = |events: Vec<egui::Event>| {
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(800.0, 600.0),
                )),
                events,
                ..Default::default()
            };
            let _ = ctx.run_ui(input, |ui| {
                button = ui.next_widget_position();
                let choices = [(1u32, "Zambia"), (2, "Albania")];
                if let Some(choice) =
                    super::search_combo(ui, "test", "Choose".to_owned(), None, None, choices)
                {
                    picked = Some(choice);
                }
            });
            (button, picked)
        };
        let click = |at: egui::Pos2, pressed: bool| {
            vec![
                egui::Event::PointerMoved(at),
                egui::Event::PointerButton {
                    pos: at,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: Default::default(),
                },
            ]
        };
        frame(vec![]);
        let (button, _) = frame(vec![]);
        let open = button + egui::vec2(30.0, 10.0);
        frame(click(open, true));
        frame(click(open, false));
        frame(vec![]);
        let search = ctx
            .read_response(super::search_box_id("test"))
            .expect("the list is open")
            .rect
            .center();
        frame(click(search, true));
        frame(click(search, false));
        frame(vec![egui::Event::Text("alb".to_owned())]);
        frame(vec![]);
        assert!(egui::Popup::is_any_open(&ctx), "searching closed the list");
        // The one match sits just under the search box.
        let first = search + egui::vec2(0.0, 30.0);
        frame(click(first, true));
        let (_, picked) = frame(click(first, false));
        assert_eq!(picked, Some(2));
        frame(vec![]);
        assert!(!egui::Popup::is_any_open(&ctx));
    }
}
