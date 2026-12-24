//! Digging a canal: the card over the map while its way is picked, the card in a province's buildings, and the
//! list of canals being dug.

use moc_core::dug::{PRICE_PER_PROVINCE, WEEKS_PER_PROVINCE};
use moc_core::{Money, ScenarioId, tr, tr_plural};
use moc_map::ProvinceId;

use super::{Action, kit, theme, widgets};
use crate::dig::{CanalPreview, DugRow};
use crate::session::GameSession;

/// How wide the card over the map is, where there is room.
const CARD_WIDTH: f32 = 340.0;

/// A length of time in whole years, rounded up.
fn years(weeks: u32) -> String {
    tr_plural!("canal.card.years", weeks.div_ceil(WEEKS_PER_PROVINCE))
}

/// What the stretches are dug with in this campaign.
fn materials_note(session: &GameSession) -> String {
    match session.state.scenario {
        ScenarioId::GrandCampaign1836 => tr!("canal.card.materials_old"),
        _ => tr!("canal.card.materials_new"),
    }
}

fn note(ui: &mut egui::Ui, text: String, color: egui::Color32) {
    ui.label(egui::RichText::new(text).size(13.0).color(color));
}

/// The card at the top of the free map while a canal's way is picked.
pub fn map_card(
    ctx: &egui::Context,
    session: &GameSession,
    free: egui::Rect,
    actions: &mut Vec<Action>,
) {
    let Some(preview) = session.canal_preview() else {
        return;
    };
    let width = CARD_WIDTH.min(free.width() - 24.0).max(200.0);
    egui::Area::new(egui::Id::new("canal dig card"))
        // In the corner, so it covers as little as it can of the way being drawn.
        .pivot(egui::Align2::RIGHT_TOP)
        .fixed_pos(free.right_top() + egui::vec2(-12.0, 12.0))
        .movable(false)
        .show(ctx, |ui| {
            kit::panel_frame()
                .corner_radius(theme::rounding())
                .shadow(ui.visuals().popup_shadow)
                .show(ui, |ui| {
                    ui.set_width(width);
                    preview_card(ui, session, &preview, actions);
                });
        });
}

fn preview_card(
    ui: &mut egui::Ui,
    session: &GameSession,
    preview: &CanalPreview,
    actions: &mut Vec<Action>,
) {
    ui.label(
        egui::RichText::new(tr!("canal.card.title"))
            .font(theme::display(20.0))
            .color(theme::text()),
    );
    let started = preview.provinces > 1;
    if started {
        note(
            ui,
            tr!(
                "canal.card.from_to",
                from = preview.from.clone(),
                to = preview.to.clone()
            ),
            theme::text_dim(),
        );
    }
    note(ui, tr!("canal.card.how_to"), theme::text_dim());
    ui.add_space(4.0);
    let mut ready = false;
    match &preview.plan {
        Ok(plan) => {
            kit::stat_row(
                ui,
                &tr!("canal.card.provinces"),
                moc_core::i18n::count(preview.provinces as u64),
            );
            let affordable = preview.treasury.covers(plan.price);
            kit::stat_row_in(
                ui,
                &tr!("canal.card.price"),
                plan.price.to_string(),
                if affordable {
                    theme::text()
                } else {
                    theme::danger()
                },
            );
            kit::stat_row(ui, &tr!("canal.card.time"), years(plan.weeks));
            match plan.saved {
                None => note(ui, tr!("canal.card.joins_waters"), theme::good()),
                Some(km) if km >= 1.0 => note(
                    ui,
                    tr!(
                        "canal.card.shortens",
                        km = moc_core::i18n::integer(km.round() as i64)
                    ),
                    theme::good(),
                ),
                Some(_) => note(ui, tr!("canal.card.no_shorter"), theme::warn()),
            }
            if !affordable {
                note(
                    ui,
                    tr!(
                        "canal.dig.cannot_afford",
                        price = plan.price,
                        treasury = preview.treasury
                    ),
                    theme::danger(),
                );
            }
            ready = affordable;
        }
        // With only the first province picked there is nothing wrong yet: the way is still to be drawn.
        Err(why) if started => note(ui, why.clone(), theme::warn()),
        Err(_) => {}
    }
    widgets::caption(ui, &materials_note(session));
    ui.add_space(6.0);
    ui.horizontal_wrapped(|ui| {
        if ui
            .add_enabled_ui(ready, |ui| {
                kit::button_primary(ui, &tr!("canal.card.dig")).clicked()
            })
            .inner
        {
            actions.push(Action::StartDigging);
        }
        if started && ui.button(tr!("canal.card.step_back")).clicked() {
            actions.push(Action::ShortenCanal);
        }
        if ui.button(tr!("canal.card.cancel")).clicked() {
            actions.push(Action::CancelPlacing);
        }
    });
}

/// The canals being dug, each with how far along it is; the player's own can be given up, after asking again.
pub fn dig_list(ui: &mut egui::Ui, rows: &[DugRow], actions: &mut Vec<Action>) {
    let asking = egui::Id::new("give up a canal");
    for row in rows {
        ui.add_space(6.0);
        kit::framed(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(
                egui::RichText::new(&row.name)
                    .font(theme::strong(15.0))
                    .color(theme::text()),
            );
            kit::bar(ui, row.progress, theme::accent());
            let share = moc_core::i18n::percent(f64::from(row.progress) * 100.0, 0);
            let time = years(row.weeks_left);
            // Short of something, the time is only what it would take with it: say so.
            let progress = if row.waiting.is_some() {
                tr!("canal.list.dug_and_left_slowed", share = share, time = time)
            } else {
                tr!("canal.list.dug_and_left", share = share, time = time)
            };
            note(ui, progress, theme::text_dim());
            if !row.held {
                note(ui, tr!("canal.list.land_lost"), theme::danger());
            } else if let Some(good) = &row.waiting {
                note(
                    ui,
                    tr!("canal.list.short_of", good = good.clone()),
                    theme::warn(),
                );
            }
            if !row.mine {
                return;
            }
            if ui.data(|data| data.get_temp::<u32>(asking)) == Some(row.id) {
                note(ui, tr!("canal.list.sure"), theme::danger());
                ui.horizontal_wrapped(|ui| {
                    if kit::button_danger(ui, &tr!("canal.list.give_up_for_good")).clicked() {
                        actions.push(Action::GiveUpCanal(row.id));
                        ui.data_mut(|data| data.remove::<u32>(asking));
                    }
                    if ui.button(tr!("canal.list.keep_digging")).clicked() {
                        ui.data_mut(|data| data.remove::<u32>(asking));
                    }
                });
            } else if ui.small_button(tr!("canal.list.give_up")).clicked() {
                ui.data_mut(|data| data.insert_temp(asking, row.id));
            }
        });
    }
}

/// What a province's buildings offer for canals: digging one from here, and those being dug through it.
pub fn province_card(
    ui: &mut egui::Ui,
    session: &GameSession,
    province: ProvinceId,
    actions: &mut Vec<Action>,
) {
    widgets::caption(
        ui,
        tr!(
            "canal.card.what_it_takes",
            price = Money(PRICE_PER_PROVINCE),
            materials = materials_note(session)
        ),
    );
    ui.add_space(4.0);
    if session
        .placing_canal
        .as_ref()
        .is_some_and(|route| route.first() == Some(&province.0))
    {
        note(ui, tr!("canal.card.picking"), theme::accent());
    } else if session.can_dig_from(province) {
        if kit::button_primary(ui, &tr!("canal.card.dig_from_here")).clicked() {
            actions.push(Action::DigCanalFrom(province));
        }
    } else {
        widgets::caption(ui, &tr!("canal.card.not_from_here"));
    }
    dig_list(ui, &session.digs_at(province), actions);
}
