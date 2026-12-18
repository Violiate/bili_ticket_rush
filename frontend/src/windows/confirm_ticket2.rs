use std::collections::BTreeSet;
use std::sync::Arc;

use common::cookie_manager::CookieManager;
use common::taskmanager::{
    format_fen_compact, parse_price_yuan_to_fen, GrabTicketRequest, Mode2Filter, TaskRequest,
    TaskStatus,
};
use common::ticket::{ScreenInfo, TicketInfo};
use eframe::egui::{self, Color32, RichText, Rounding, Stroke, Vec2};

use crate::app::{resolve_initial_buyers, Myapp};
use crate::windows::confirm_ticket::{
    draw_inline_status_icon, draw_vector_checkmark, draw_vector_exclamation, draw_vector_info,
    pill_badge, render_buyer_cards_grid, subtle_action_button, ConfirmPalette,
};
use crate::windows::{bounded_window_sizes, show_resizable_body};

/// 捡漏配置页实时命中预览快照
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Mode2PreviewSummary {
    pub total_tickets: usize,
    pub matched_tickets: usize,
    pub matched_labels: Vec<String>,
}

fn should_skip_by_words(text: &str, skip_words_lower: &[String]) -> bool {
    if skip_words_lower.is_empty() || text.is_empty() {
        return false;
    }
    let lowered = text.to_lowercase();
    skip_words_lower.iter().any(|w| lowered.contains(w))
}

fn collect_skip_words_lower(skip_words: &Option<Vec<String>>) -> Vec<String> {
    skip_words
        .as_ref()
        .map(|list| {
            list.iter()
                .map(|w| w.trim().to_lowercase())
                .filter(|w| !w.is_empty())
                .collect()
        })
        .unwrap_or_default()
}

/// 统计当前项目在指定 `Mode2Filter` 与 `skip_words` 下的命中票档概况
pub(crate) fn compute_mode2_preview(
    project: &TicketInfo,
    filter: &Mode2Filter,
    skip_words: &Option<Vec<String>>,
) -> Mode2PreviewSummary {
    let norm = filter.normalized();
    let skip_lower = collect_skip_words_lower(skip_words);
    let mut summary = Mode2PreviewSummary::default();

    for screen in &project.screen_list {
        let screen_name = screen
            .name
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("未命名场次");
        let screen_matched =
            norm.matches_screen(screen.id) && !should_skip_by_words(screen_name, &skip_lower);

        for ticket in &screen.ticket_list {
            summary.total_tickets += 1;
            if !screen_matched {
                continue;
            }
            let ticket_screen_name = ticket.screen_name.as_deref().unwrap_or("");
            let desc = ticket
                .desc
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or("未知票种");
            if should_skip_by_words(ticket_screen_name, &skip_lower)
                || should_skip_by_words(desc, &skip_lower)
            {
                continue;
            }
            if !norm.matches_price(ticket.price) {
                continue;
            }
            summary.matched_tickets += 1;
            let price_part = ticket
                .price
                .map(|p| format!(" ¥{}", format_fen_compact(p as u64)))
                .unwrap_or_default();
            let short_screen = truncate_chars(screen_name, 10);
            let short_desc = truncate_chars(desc, 12);
            summary
                .matched_labels
                .push(format!("{}·{}{}", short_screen, short_desc, price_part));
        }
    }

    summary
}

/// 提取当前候选场次中去重并升序排列的票档价位（单位：分），用于一键快捷价位胶囊
pub(crate) fn collect_unique_price_tiers(
    project: &TicketInfo,
    selected_screen_ids: &[usize],
) -> Vec<u64> {
    let mut set = BTreeSet::new();
    for screen in &project.screen_list {
        if !selected_screen_ids.is_empty()
            && !screen
                .id
                .is_some_and(|id| selected_screen_ids.contains(&id))
        {
            continue;
        }
        for ticket in &screen.ticket_list {
            if let Some(p) = ticket.price {
                set.insert(p as u64);
            }
        }
    }
    set.into_iter().collect()
}

fn truncate_chars(text: &str, max_chars: usize) -> String {
    let trimmed = text.trim();
    let count = trimmed.chars().count();
    if count <= max_chars || max_chars <= 1 {
        trimmed.to_string()
    } else {
        let head: String = trimmed.chars().take(max_chars - 1).collect();
        format!("{}…", head)
    }
}

fn screen_price_range_label(screen: &ScreenInfo) -> String {
    let mut min_p: Option<u64> = None;
    let mut max_p: Option<u64> = None;
    for t in &screen.ticket_list {
        if let Some(p) = t.price.map(|v| v as u64) {
            min_p = Some(min_p.map_or(p, |cur| cur.min(p)));
            max_p = Some(max_p.map_or(p, |cur| cur.max(p)));
        }
    }
    let tier_count = screen.ticket_list.len();
    match (min_p, max_p) {
        (Some(lo), Some(hi)) if lo == hi => {
            format!("¥{}  ·  {} 个票档", format_fen_compact(lo), tier_count)
        }
        (Some(lo), Some(hi)) => format!(
            "¥{} ~ ¥{}  ·  {} 个票档",
            format_fen_compact(lo),
            format_fen_compact(hi),
            tier_count
        ),
        _ => format!("{} 个票档", tier_count),
    }
}

fn screen_status_badge(screen: &ScreenInfo, palette: &ConfirmPalette) -> (&'static str, Color32, Color32) {
    if screen.clickable || screen.ticket_list.iter().any(|t| t.clickable.unwrap_or(false)) {
        ("有票", palette.green_bg, palette.green)
    } else if screen.sale_flag_number == 1 || screen.sale_flag.display_name.contains("未开售") {
        ("未开售", palette.amber_bg, palette.amber)
    } else {
        ("暂售罄", palette.badge_bg, palette.text_muted)
    }
}

fn screen_matched_ticket_count(
    screen: &ScreenInfo,
    filter: &Mode2Filter,
    skip_words_lower: &[String],
) -> usize {
    let screen_name = screen.name.as_deref().unwrap_or("");
    if should_skip_by_words(screen_name, skip_words_lower) {
        return 0;
    }
    screen
        .ticket_list
        .iter()
        .filter(|t| {
            let t_screen = t.screen_name.as_deref().unwrap_or("");
            let desc = t.desc.as_deref().unwrap_or("");
            !should_skip_by_words(t_screen, skip_words_lower)
                && !should_skip_by_words(desc, skip_words_lower)
                && filter.matches_price(t.price)
        })
        .count()
}

/// 显示捡漏模式的精细化配置与确认窗口：
/// 支持选择实名购票人、指定监控场次、票价区间过滤（含一键快捷价位胶囊）与跳过关键词过滤，
/// 并实时展示当前筛选命中的票档预览。
pub fn show(app: &mut Myapp, ctx: &egui::Context, uid: &i64) {
    let mut open = app.confirm_ticket_info.is_some();
    if !open {
        return;
    }

    let biliticket_index = match app.bilibiliticket_list.iter().position(|bt| bt.uid == *uid) {
        Some(index) => index,
        None => {
            log::error!("没有找到uid为{}的抢票信息", uid);
            app.confirm_ticket_info = None;
            app.buyer_info_requesting = false;
            app.buyer_info_active_task_id = None;
            app.buyer_info_error = None;
            app.reset_buyer_selection();
            return;
        }
    };

    let (biliticket_uid, account_name, project_id, cookie_manager, buyers_loaded, buyers, project_info) = {
        let biliticket = &app.bilibiliticket_list[biliticket_index];
        let cm: Arc<CookieManager> = match &biliticket.account.cookie_manager {
            Some(cm) => cm.clone(),
            None => {
                let acc_uid = biliticket.uid;
                log::error!("账号 {} 未登录或cookie管理器未初始化", acc_uid);
                app.show_error(format!("账号 {} 的客户端未初始化，请重新登录", acc_uid));
                app.is_loading = false;
                app.confirm_ticket_info = None;
                app.buyer_info_requesting = false;
                app.buyer_info_active_task_id = None;
                app.buyer_info_error = None;
                app.reset_buyer_selection();
                return;
            }
        };
        let buyers_loaded = biliticket.all_buyer_info.is_some();
        let buyers = biliticket
            .all_buyer_info
            .as_ref()
            .map(|data| data.list.clone())
            .unwrap_or_default();

        (
            biliticket.uid,
            biliticket.account.name.clone(),
            biliticket.project_id.clone(),
            cm,
            buyers_loaded,
            buyers,
            biliticket.project_info.clone(),
        )
    };

    // 切换目标项目时自动清空旧项目的场次/票价选择；同一项目重开则保留
    app.sync_mode2_filter_for_project(&project_id);

    // 若项目详情已加载，清理不再存在于当前项目中的无效场次 ID
    if let Some(ref proj) = project_info {
        app.mode2_selected_screen_ids
            .retain(|sid| proj.screen_list.iter().any(|s| s.id == Some(*sid)));
    }

    let configured_default_ids = app.custom_config.default_buyers_for_uid(biliticket_uid);
    if buyers_loaded
        && !buyers.is_empty()
        && app.default_buyers_applied_uid != Some(biliticket_uid)
    {
        app.default_buyers_applied_uid = Some(biliticket_uid);
        if app.selected_buyer_list.is_none() {
            let auto_list = resolve_initial_buyers(
                app.custom_config.enable_default_buyers,
                &configured_default_ids,
                &buyers,
                true,
            );
            if !auto_list.is_empty() {
                app.selected_buyer_list = Some(auto_list);
                app.selected_buyer_uid = Some(biliticket_uid);
            }
        }
    }

    let mut cancel_clicked = false;
    let mut submit_clicked = false;
    let mut refresh_buyers_clicked = false;
    let mut refresh_project_header = false;
    let mut refresh_project_body = false;
    let mut add_buyer_clicked = false;
    let mut save_as_default_buyers: Option<Vec<i64>> = None;
    let mut skip_words_changed = false;

    let (default_sz, min_sz, max_sz) = bounded_window_sizes(ctx, 760.0, 660.0, 520.0, 420.0);

    let palette = ConfirmPalette::from_dark_mode(ctx.style().visuals.dark_mode);
    let dark_mode = ctx.style().visuals.dark_mode;
    let ime_composing = app.is_ime_composing();

    // 实时解析最低/最高票价输入
    let min_price_res = parse_price_yuan_to_fen(&app.mode2_min_price_input);
    let max_price_res = parse_price_yuan_to_fen(&app.mode2_max_price_input);
    let min_invalid = min_price_res.is_err();
    let max_invalid = max_price_res.is_err();
    let price_error: Option<String> = min_price_res
        .as_ref()
        .err()
        .cloned()
        .or_else(|| max_price_res.as_ref().err().cloned());
    let price_valid = price_error.is_none();

    let raw_min_fen = min_price_res.ok().flatten();
    let raw_max_fen = max_price_res.ok().flatten();
    let price_swapped = matches!((raw_min_fen, raw_max_fen), (Some(lo), Some(hi)) if lo > hi);

    let active_filter = Mode2Filter {
        target_screen_ids: app.mode2_selected_screen_ids.clone(),
        min_price_fen: raw_min_fen,
        max_price_fen: raw_max_fen,
    }
    .normalized();

    let preview_opt = project_info
        .as_ref()
        .map(|proj| compute_mode2_preview(proj, &active_filter, &app.skip_words));
    let zero_matched = preview_opt
        .as_ref()
        .is_some_and(|p| p.total_tickets > 0 && p.matched_tickets == 0);

    let project_title = project_info
        .as_ref()
        .and_then(|p| p.name.as_deref())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);

    egui::Window::new("捡漏模式 - 配置与确认")
        .id(egui::Id::new("confirm_ticket2_window_v2"))
        .open(&mut open)
        .collapsible(false)
        .resizable(true)
        .constrain(true)
        .default_size(default_sz)
        .min_width(min_sz[0])
        .min_height(min_sz[1])
        .resize(|r| r.max_size(max_sz))
        .show(ctx, |ui| {
            let valid_selected_count = app.selected_buyer_list.as_ref().map_or(0, |list| {
                list.iter()
                    .filter(|sel| buyers.iter().any(|b| b.id == sel.id))
                    .count()
            });
            let has_buyers = valid_selected_count > 0;
            let can_submit = has_buyers && price_valid;

            let (hint_text, hint_color, hint_is_ok) = if !price_valid {
                (
                    format!(
                        "票价过滤输入有误：{}",
                        price_error.as_deref().unwrap_or("请检查金额格式")
                    ),
                    palette.red,
                    false,
                )
            } else if !has_buyers {
                (
                    "请先选择至少 1 位实名购票人".to_string(),
                    palette.amber,
                    false,
                )
            } else if zero_matched {
                (
                    format!(
                        "已选 {} 人，但当前过滤条件暂未命中任何已知票档，建议检查场次/票价/关键词",
                        valid_selected_count
                    ),
                    palette.amber,
                    false,
                )
            } else {
                let match_suffix = preview_opt
                    .as_ref()
                    .filter(|p| p.total_tickets > 0)
                    .map(|p| format!("（命中 {}/{} 票档）", p.matched_tickets, p.total_tickets))
                    .unwrap_or_default();
                (
                    format!(
                        "已选 {} 人  ·  {}{}",
                        valid_selected_count,
                        active_filter.summary(),
                        match_suffix
                    ),
                    palette.green,
                    true,
                )
            };

            let no_widget_focused = ui.ctx().memory(|m| m.focus().is_none());
            if no_widget_focused && !ime_composing {
                if can_submit && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                    submit_clicked = true;
                } else if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                    cancel_clicked = true;
                }
            }

            show_resizable_body(
                ui,
                "confirm_ticket2_main_scroll",
                |ui| {
                    // 顶部：项目标题 + 模式徽章 + 实时命中计数 + 刷新项目按钮
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;
                        let title_text = project_title
                            .as_deref()
                            .map(|t| truncate_chars(t, 28))
                            .unwrap_or_else(|| format!("项目 {}", project_id));
                        let title_resp = ui.label(
                            RichText::new(title_text)
                                .size(15.0)
                                .strong()
                                .color(palette.text_primary),
                        );
                        if let Some(full) = project_title.as_deref() {
                            title_resp.on_hover_text(full);
                        }
                        pill_badge(ui, "捡漏回流", palette.blue_bg, palette.blue);

                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.spacing_mut().item_spacing.x = 6.0;
                            if ui
                                .add_enabled(
                                    !app.project_info_requesting,
                                    egui::Button::new(
                                        RichText::new("刷新场次")
                                            .size(11.5)
                                            .color(palette.text_secondary),
                                    )
                                    .fill(palette.item_bg)
                                    .stroke(Stroke::new(1.0, palette.item_border))
                                    .rounding(6.0)
                                    .min_size(Vec2::new(62.0, 24.0)),
                                )
                                .on_hover_text("重新拉取该项目的最新场次与票档信息")
                                .clicked()
                            {
                                refresh_project_header = true;
                            }

                            if let Some(ref pv) = preview_opt {
                                if pv.total_tickets > 0 {
                                    let (bg, fg) = if pv.matched_tickets > 0 {
                                        (palette.green_bg, palette.green)
                                    } else {
                                        (palette.amber_bg, palette.amber)
                                    };
                                    pill_badge(
                                        ui,
                                        &format!("命中 {}/{} 票档", pv.matched_tickets, pv.total_tickets),
                                        bg,
                                        fg,
                                    );
                                }
                            }
                        });
                    });

                    ui.add_space(3.0);
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = Vec2::new(7.0, 2.0);
                        ui.label(
                            RichText::new(format!("账号: {} ({})", account_name, biliticket_uid))
                                .size(12.2)
                                .color(palette.text_secondary),
                        );
                        ui.label(RichText::new("·").color(palette.text_muted));
                        ui.label(
                            RichText::new(format!("项目 ID: {}", project_id))
                                .size(12.2)
                                .color(palette.text_secondary),
                        );
                        ui.label(RichText::new("·").color(palette.text_muted));
                        ui.label(
                            RichText::new(active_filter.summary())
                                .size(12.2)
                                .color(if active_filter.is_empty() {
                                    palette.text_muted
                                } else {
                                    palette.blue
                                }),
                        );
                    });

                    ui.add_space(5.0);
                    ui.separator();
                    ui.add_space(5.0);
                },
                |ui| {
                    ui.add_space(4.0);
                    ui.separator();
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 7.0;
                        draw_inline_status_icon(ui, hint_is_ok, hint_color, Color32::WHITE);
                        ui.add(
                            egui::Label::new(
                                RichText::new(&hint_text).size(12.3).color(hint_color),
                            )
                            .wrap(true),
                        );
                    });
                    ui.add_space(5.0);
                    ui.horizontal(|ui| {
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.spacing_mut().item_spacing.x = 8.0;
                            if render_centered_primary_button(
                                ui,
                                "开始捡漏",
                                Vec2::new(112.0, 34.0),
                                can_submit,
                                &palette,
                            ) {
                                submit_clicked = true;
                            }

                            if ui
                                .add(
                                    egui::Button::new(
                                        RichText::new("取消")
                                            .size(13.0)
                                            .color(palette.text_secondary),
                                    )
                                    .fill(palette.item_bg)
                                    .stroke(Stroke::new(1.0, palette.item_border))
                                    .rounding(7.0)
                                    .min_size(Vec2::new(68.0, 34.0)),
                                )
                                .clicked()
                            {
                                cancel_clicked = true;
                            }
                        });
                    });
                },
                |ui| {
                    let card_outer_w = (ui.available_width() - 6.0).max(320.0);
                    let card_inner_w = (card_outer_w - 30.0).max(280.0);

                    // 卡片 ①：选择实名购票人
                    let selected_names: Vec<String> = app
                        .selected_buyer_list
                        .as_ref()
                        .map(|list| {
                            list.iter()
                                .filter(|sel| buyers.iter().any(|b| b.id == sel.id))
                                .map(|b| b.name.clone())
                                .collect()
                        })
                        .unwrap_or_default();
                    let selected_count = selected_names.len();

                    egui::Frame::none()
                        .fill(palette.card_bg)
                        .stroke(Stroke::new(1.0, palette.card_border))
                        .rounding(10.0)
                        .inner_margin(egui::Margin::symmetric(14.0, 12.0))
                        .show(ui, |ui| {
                            ui.set_width(card_inner_w);

                            let selected_ids: Vec<i64> = app
                                .selected_buyer_list
                                .as_ref()
                                .map(|list| {
                                    list.iter()
                                        .filter(|sel| buyers.iter().any(|b| b.id == sel.id))
                                        .map(|b| b.id)
                                        .take(2)
                                        .collect()
                                })
                                .unwrap_or_default();
                            let can_save_default = !selected_ids.is_empty()
                                && selected_ids.len() <= 2
                                && (selected_ids != configured_default_ids
                                    || !app.custom_config.enable_default_buyers);

                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 8.0;
                                ui.label(
                                    RichText::new("① 选择实名购票人")
                                        .size(14.8)
                                        .strong()
                                        .color(palette.text_primary),
                                );
                                let (bg, fg) = if selected_count > 0 {
                                    (palette.green_bg, palette.green)
                                } else {
                                    (palette.amber_bg, palette.amber)
                                };
                                pill_badge(ui, &format!("已选 {} 人", selected_count), bg, fg);

                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        ui.spacing_mut().item_spacing.x = 6.0;
                                        if ui
                                            .add(
                                                egui::Button::new(
                                                    RichText::new("+ 新增")
                                                        .size(12.0)
                                                        .strong()
                                                        .color(Color32::WHITE),
                                                )
                                                .fill(palette.accent)
                                                .rounding(6.0)
                                                .min_size(Vec2::new(62.0, 26.0)),
                                            )
                                            .on_hover_text("为当前账号添加新的实名购票人")
                                            .clicked()
                                        {
                                            add_buyer_clicked = true;
                                        }
                                        if ui
                                            .add_enabled(
                                                !app.buyer_info_requesting,
                                                egui::Button::new(
                                                    RichText::new("刷新")
                                                        .size(12.0)
                                                        .color(palette.text_primary),
                                                )
                                                .fill(palette.item_bg)
                                                .stroke(Stroke::new(1.0, palette.item_border))
                                                .rounding(6.0)
                                                .min_size(Vec2::new(50.0, 26.0)),
                                            )
                                            .on_hover_text("重新拉取账号下的实名购票人列表")
                                            .clicked()
                                        {
                                            refresh_buyers_clicked = true;
                                        }
                                        if selected_count > 0
                                            && subtle_action_button(
                                                ui,
                                                "清空",
                                                palette.item_bg,
                                                palette.item_border,
                                                palette.text_secondary,
                                            )
                                            .on_hover_text("清空已选购票人")
                                            .clicked()
                                        {
                                            app.selected_buyer_list = None;
                                        }
                                        if can_save_default
                                            && subtle_action_button(
                                                ui,
                                                "设为默认",
                                                palette.blue_bg,
                                                palette.blue.linear_multiply(0.45),
                                                palette.blue,
                                            )
                                            .on_hover_text(
                                                "将当前已选购票人（最多2位）保存为本账号默认，下次自动勾选",
                                            )
                                            .clicked()
                                        {
                                            save_as_default_buyers = Some(selected_ids);
                                        }
                                    },
                                );
                            });

                            if selected_count > 1 {
                                ui.add_space(7.0);
                                egui::Frame::none()
                                    .fill(palette.amber_bg)
                                    .rounding(7.0)
                                    .inner_margin(egui::Margin::symmetric(10.0, 5.0))
                                    .show(ui, |ui| {
                                        ui.set_width((card_inner_w - 22.0).max(200.0));
                                        ui.add(
                                            egui::Label::new(
                                                RichText::new(
                                                    "提示：若目标项目仅限单人实名购票，多选购票人可能导致下单失败",
                                                )
                                                .size(12.0)
                                                .color(palette.amber),
                                            )
                                            .wrap(true),
                                        );
                                    });
                            }

                            ui.add_space(6.0);
                            if !selected_names.is_empty() {
                                ui.label(
                                    RichText::new(format!(
                                        "当前已选：{}  ·  点击卡片切换（仅支持实名制项目）",
                                        selected_names.join("、")
                                    ))
                                    .size(12.0)
                                    .color(palette.green),
                                );
                            } else {
                                ui.label(
                                    RichText::new(
                                        "点击下方购票人卡片即可勾选（支持多选，捡漏仅支持实名制项目）",
                                    )
                                    .size(12.0)
                                    .color(palette.text_muted),
                                );
                            }

                            ui.add_space(9.0);

                            if app.buyer_info_requesting {
                                ui.horizontal(|ui| {
                                    ui.spinner();
                                    ui.label(
                                        RichText::new("正在加载实名购票人...")
                                            .color(palette.text_secondary),
                                    );
                                });
                            } else if let Some(ref err_msg) = app.buyer_info_error {
                                egui::Frame::none()
                                    .fill(palette.error_bg)
                                    .stroke(Stroke::new(1.0, palette.red))
                                    .rounding(7.0)
                                    .inner_margin(10.0)
                                    .show(ui, |ui| {
                                        ui.set_width((card_inner_w - 22.0).max(200.0));
                                        ui.add(
                                            egui::Label::new(
                                                RichText::new(format!(
                                                    "获取购票人失败: {}",
                                                    err_msg
                                                ))
                                                .color(palette.red),
                                            )
                                            .wrap(true),
                                        );
                                        ui.add_space(6.0);
                                        if ui.button("重试获取购票人").clicked() {
                                            refresh_buyers_clicked = true;
                                        }
                                    });
                            } else if !buyers_loaded {
                                ui.horizontal(|ui| {
                                    ui.spinner();
                                    ui.label(
                                        RichText::new("正在加载实名购票人...")
                                            .color(palette.text_secondary),
                                    );
                                });
                            } else if buyers.is_empty() {
                                egui::Frame::none()
                                    .fill(palette.item_bg)
                                    .stroke(Stroke::new(1.0, palette.item_border))
                                    .rounding(8.0)
                                    .inner_margin(16.0)
                                    .show(ui, |ui| {
                                        ui.set_width((card_inner_w - 34.0).max(200.0));
                                        ui.vertical_centered(|ui| {
                                            ui.label(
                                                RichText::new("当前账号暂无实名购票人")
                                                    .size(14.0)
                                                    .strong()
                                                    .color(palette.amber),
                                            );
                                            ui.add_space(8.0);
                                            if ui
                                                .add(
                                                    egui::Button::new(
                                                        RichText::new("+ 立即添加购票人")
                                                            .color(Color32::WHITE)
                                                            .strong(),
                                                    )
                                                    .fill(palette.accent)
                                                    .rounding(7.0)
                                                    .min_size(Vec2::new(136.0, 32.0)),
                                                )
                                                .clicked()
                                            {
                                                add_buyer_clicked = true;
                                            }
                                        });
                                    });
                            } else {
                                let _ = render_buyer_cards_grid(
                                    ui,
                                    "confirm_mode2",
                                    &buyers,
                                    &configured_default_ids,
                                    &mut app.selected_buyer_list,
                                    true,
                                    card_inner_w,
                                    &palette,
                                );
                                if app.selected_buyer_list.is_some() {
                                    app.selected_buyer_uid = Some(biliticket_uid);
                                }
                            }
                        });

                    ui.add_space(10.0);

                    // 卡片 ②：目标场次与票价精细过滤
                    let has_any_fine_filter = !app.mode2_selected_screen_ids.is_empty()
                        || !app.mode2_min_price_input.trim().is_empty()
                        || !app.mode2_max_price_input.trim().is_empty();

                    egui::Frame::none()
                        .fill(palette.card_bg)
                        .stroke(Stroke::new(1.0, palette.card_border))
                        .rounding(10.0)
                        .inner_margin(egui::Margin::symmetric(14.0, 12.0))
                        .show(ui, |ui| {
                            ui.set_width(card_inner_w);

                            // 标题行
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 8.0;
                                ui.label(
                                    RichText::new("② 目标场次与票价过滤（可选）")
                                        .size(14.8)
                                        .strong()
                                        .color(palette.text_primary),
                                );
                                if has_any_fine_filter {
                                    pill_badge(
                                        ui,
                                        &active_filter.summary(),
                                        palette.blue_bg,
                                        palette.blue,
                                    );
                                } else {
                                    pill_badge(
                                        ui,
                                        "全部场次 · 票价不限",
                                        palette.badge_bg,
                                        palette.text_secondary,
                                    );
                                }

                                if has_any_fine_filter {
                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            if subtle_action_button(
                                                ui,
                                                "重置筛选",
                                                palette.item_bg,
                                                palette.item_border,
                                                palette.text_secondary,
                                            )
                                            .on_hover_text("恢复监控全部场次且不限票价")
                                            .clicked()
                                            {
                                                app.mode2_selected_screen_ids.clear();
                                                app.mode2_min_price_input.clear();
                                                app.mode2_max_price_input.clear();
                                            }
                                        },
                                    );
                                }
                            });

                            ui.add_space(8.0);

                            // 子区块 A：指定监控场次
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 8.0;
                                ui.label(
                                    RichText::new("监控场次")
                                        .size(13.0)
                                        .strong()
                                        .color(palette.text_primary),
                                );
                                ui.label(
                                    RichText::new(if app.mode2_selected_screen_ids.is_empty() {
                                        "当前默认监控全部场次；点击下方卡片可锁定指定场次"
                                    } else {
                                        "仅监控已勾选场次，再次点击可取消"
                                    })
                                    .size(11.8)
                                    .color(palette.text_muted),
                                );

                                if let Some(ref proj) = project_info {
                                    if !proj.screen_list.is_empty() {
                                        let clickable_ids: Vec<usize> = proj
                                            .screen_list
                                            .iter()
                                            .filter(|s| {
                                                s.clickable
                                                    || s.ticket_list
                                                        .iter()
                                                        .any(|t| t.clickable.unwrap_or(false))
                                            })
                                            .filter_map(|s| s.id)
                                            .collect();

                                        ui.with_layout(
                                            egui::Layout::right_to_left(egui::Align::Center),
                                            |ui| {
                                                ui.spacing_mut().item_spacing.x = 6.0;
                                                if !app.mode2_selected_screen_ids.is_empty()
                                                    && subtle_action_button(
                                                        ui,
                                                        "监控全部",
                                                        palette.item_bg,
                                                        palette.item_border,
                                                        palette.text_secondary,
                                                    )
                                                    .on_hover_text("清空场次勾选，监控本项目全部场次")
                                                    .clicked()
                                                {
                                                    app.mode2_selected_screen_ids.clear();
                                                }
                                                if !clickable_ids.is_empty()
                                                    && clickable_ids.len() < proj.screen_list.len()
                                                    && app.mode2_selected_screen_ids != clickable_ids
                                                    && subtle_action_button(
                                                        ui,
                                                        "仅选有票",
                                                        palette.green_bg,
                                                        palette.green.linear_multiply(0.45),
                                                        palette.green,
                                                    )
                                                    .on_hover_text("一键勾选当前状态为可售的场次")
                                                    .clicked()
                                                {
                                                    app.mode2_selected_screen_ids = clickable_ids;
                                                }
                                            },
                                        );
                                    }
                                }
                            });

                            ui.add_space(7.0);

                            if app.project_info_requesting {
                                egui::Frame::none()
                                    .fill(palette.item_bg)
                                    .stroke(Stroke::new(1.0, palette.item_border))
                                    .rounding(8.0)
                                    .inner_margin(egui::Margin::symmetric(12.0, 9.0))
                                    .show(ui, |ui| {
                                        ui.set_width((card_inner_w - 26.0).max(200.0));
                                        ui.horizontal(|ui| {
                                            ui.spinner();
                                            ui.label(
                                                RichText::new(
                                                    "正在加载项目场次与票档价位（加载期间不影响下方配置）...",
                                                )
                                                .size(12.2)
                                                .color(palette.text_secondary),
                                            );
                                        });
                                    });
                            } else if let Some(ref err_msg) = app.project_info_error {
                                egui::Frame::none()
                                    .fill(palette.amber_bg)
                                    .stroke(Stroke::new(1.0, palette.amber.linear_multiply(0.45)))
                                    .rounding(8.0)
                                    .inner_margin(egui::Margin::symmetric(12.0, 8.0))
                                    .show(ui, |ui| {
                                        ui.set_width((card_inner_w - 26.0).max(200.0));
                                        ui.horizontal(|ui| {
                                            ui.spacing_mut().item_spacing.x = 7.0;
                                            let (ic_r, _) = ui.allocate_exact_size(
                                                Vec2::new(16.0, 16.0),
                                                egui::Sense::hover(),
                                            );
                                            ui.painter().circle_filled(
                                                ic_r.center(),
                                                7.5,
                                                palette.amber,
                                            );
                                            draw_vector_exclamation(
                                                ui.painter(),
                                                ic_r.center(),
                                                6.2,
                                                Color32::WHITE,
                                            );
                                            ui.add(
                                                egui::Label::new(
                                                    RichText::new(format!(
                                                        "暂未拉取到场次列表（{}），仍可按全部场次与票价区间启动捡漏",
                                                        truncate_chars(err_msg, 46)
                                                    ))
                                                    .size(12.0)
                                                    .color(palette.amber),
                                                )
                                                .wrap(true),
                                            );
                                            ui.with_layout(
                                                egui::Layout::right_to_left(egui::Align::Center),
                                                |ui| {
                                                    if subtle_action_button(
                                                        ui,
                                                        "重试",
                                                        palette.item_bg,
                                                        palette.amber.linear_multiply(0.55),
                                                        palette.amber,
                                                    )
                                                    .clicked()
                                                    {
                                                        refresh_project_body = true;
                                                    }
                                                },
                                            );
                                        });
                                    });
                            } else if let Some(ref proj) = project_info {
                                if proj.screen_list.is_empty() {
                                    ui.label(
                                        RichText::new("该项目暂未返回具体场次，将自动监控全部可售场次")
                                            .size(12.2)
                                            .color(palette.text_muted),
                                    );
                                } else {
                                    let skip_lower = collect_skip_words_lower(&app.skip_words);
                                    render_mode2_screen_cards_grid(
                                        ui,
                                        &proj.screen_list,
                                        &mut app.mode2_selected_screen_ids,
                                        &active_filter,
                                        &skip_lower,
                                        card_inner_w,
                                        &palette,
                                    );
                                }
                            } else {
                                egui::Frame::none()
                                    .fill(palette.item_bg)
                                    .stroke(Stroke::new(1.0, palette.item_border))
                                    .rounding(8.0)
                                    .inner_margin(egui::Margin::symmetric(12.0, 9.0))
                                    .show(ui, |ui| {
                                        ui.set_width((card_inner_w - 26.0).max(200.0));
                                        ui.horizontal(|ui| {
                                            ui.spinner();
                                            ui.label(
                                                RichText::new("准备同步项目场次信息...")
                                                    .size(12.2)
                                                    .color(palette.text_secondary),
                                            );
                                        });
                                    });
                            }

                            // 细分隔线
                            ui.add_space(10.0);
                            let (sep_rect, _) = ui.allocate_exact_size(
                                Vec2::new(card_inner_w, 1.0),
                                egui::Sense::hover(),
                            );
                            ui.painter().rect_filled(
                                sep_rect,
                                Rounding::ZERO,
                                palette.card_border.linear_multiply(0.7),
                            );
                            ui.add_space(10.0);

                            // 子区块 B：票价区间过滤（元）
                            let price_tiers: Vec<u64> = project_info
                                .as_ref()
                                .map(|proj| {
                                    collect_unique_price_tiers(proj, &app.mode2_selected_screen_ids)
                                })
                                .unwrap_or_default();

                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 8.0;
                                ui.label(
                                    RichText::new("票价区间（元）")
                                        .size(13.0)
                                        .strong()
                                        .color(palette.text_primary),
                                );
                                ui.label(
                                    RichText::new("留空代表该侧不限（含边界值）")
                                        .size(11.8)
                                        .color(palette.text_muted),
                                );

                                if let (Some(&lo), Some(&hi)) =
                                    (price_tiers.first(), price_tiers.last())
                                {
                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            let range_txt = if lo == hi {
                                                format!("当前范围：¥{}", format_fen_compact(lo))
                                            } else {
                                                format!(
                                                    "当前范围：¥{} ~ ¥{}",
                                                    format_fen_compact(lo),
                                                    format_fen_compact(hi)
                                                )
                                            };
                                            ui.label(
                                                RichText::new(range_txt)
                                                    .size(11.8)
                                                    .color(palette.text_secondary),
                                            );
                                        },
                                    );
                                }
                            });

                            ui.add_space(7.0);

                            // 严格等高双列票价输入框
                            let has_price_input = !app.mode2_min_price_input.trim().is_empty()
                                || !app.mode2_max_price_input.trim().is_empty();
                            let clear_btn_reserve = if has_price_input { 62.0 } else { 0.0 };
                            let input_box_w = ((card_inner_w - 30.0 - clear_btn_reserve) / 2.0)
                                .clamp(110.0, 220.0);

                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 8.0;
                                render_price_input_box(
                                    ui,
                                    "mode2_min_price",
                                    &mut app.mode2_min_price_input,
                                    "最低价（不限）",
                                    input_box_w,
                                    min_invalid,
                                    &palette,
                                );
                                ui.label(
                                    RichText::new("—")
                                        .size(14.0)
                                        .color(palette.text_muted),
                                );
                                render_price_input_box(
                                    ui,
                                    "mode2_max_price",
                                    &mut app.mode2_max_price_input,
                                    "最高价（不限）",
                                    input_box_w,
                                    max_invalid,
                                    &palette,
                                );
                                if has_price_input
                                    && subtle_action_button(
                                        ui,
                                        "不限",
                                        palette.item_bg,
                                        palette.item_border,
                                        palette.text_secondary,
                                    )
                                    .on_hover_text("清空最低价与最高价限制")
                                    .clicked()
                                {
                                    app.mode2_min_price_input.clear();
                                    app.mode2_max_price_input.clear();
                                }
                            });

                            if let Some(ref err_msg) = price_error {
                                ui.add_space(4.0);
                                ui.label(RichText::new(err_msg).size(11.8).color(palette.red));
                            } else if price_swapped {
                                if let (Some(lo), Some(hi)) =
                                    (active_filter.min_price_fen, active_filter.max_price_fen)
                                {
                                    ui.add_space(4.0);
                                    ui.label(
                                        RichText::new(format!(
                                            "提示：最低价高于最高价，已自动按 ¥{} ~ ¥{} 区间匹配",
                                            format_fen_compact(lo),
                                            format_fen_compact(hi)
                                        ))
                                        .size(11.8)
                                        .color(palette.amber),
                                    );
                                }
                            }

                            // 一键快捷价位胶囊（来自当前目标场次的真实票价）
                            if !price_tiers.is_empty() {
                                ui.add_space(8.0);
                                ui.horizontal_wrapped(|ui| {
                                    ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
                                    ui.label(
                                        RichText::new("快捷价位：")
                                            .size(12.0)
                                            .color(palette.text_muted),
                                    );

                                    let unlimited_active = !active_filter.has_price_filter();
                                    if render_price_tier_chip(
                                        ui,
                                        "不限",
                                        unlimited_active,
                                        false,
                                        &palette,
                                    )
                                    .on_hover_text("不限制票价区间")
                                    .clicked()
                                    {
                                        app.mode2_min_price_input.clear();
                                        app.mode2_max_price_input.clear();
                                    }

                                    for &tier_fen in price_tiers.iter().take(12) {
                                        let tier_str = format_fen_compact(tier_fen);
                                        let exact_locked = active_filter.min_price_fen
                                            == Some(tier_fen)
                                            && active_filter.max_price_fen == Some(tier_fen);
                                        let in_active_range = active_filter.has_price_filter()
                                            && active_filter.matches_price(Some(tier_fen as usize));

                                        let resp = render_price_tier_chip(
                                            ui,
                                            &format!("¥{}", tier_str),
                                            exact_locked,
                                            !exact_locked && in_active_range,
                                            &palette,
                                        )
                                        .on_hover_text(format!(
                                            "左键：一键锁定 ¥{} 档位（再点取消）\n右键：设为最高价上限（¥{} 及以下）",
                                            tier_str, tier_str
                                        ));

                                        if resp.clicked() {
                                            if exact_locked {
                                                app.mode2_min_price_input.clear();
                                                app.mode2_max_price_input.clear();
                                            } else {
                                                app.mode2_min_price_input = tier_str.clone();
                                                app.mode2_max_price_input = tier_str;
                                            }
                                        } else if resp.secondary_clicked() {
                                            app.mode2_min_price_input.clear();
                                            app.mode2_max_price_input = tier_str;
                                        }
                                    }
                                });
                            }

                            // 子区块 C：实时命中票档预览条
                            if let Some(ref pv) = preview_opt {
                                if pv.total_tickets > 0 {
                                    ui.add_space(10.0);
                                    let (strip_bg, strip_border, accent_fg) =
                                        if pv.matched_tickets > 0 {
                                            if dark_mode {
                                                (
                                                    Color32::from_rgb(24, 44, 34),
                                                    Color32::from_rgb(42, 118, 76),
                                                    palette.green,
                                                )
                                            } else {
                                                (
                                                    Color32::from_rgb(238, 252, 244),
                                                    Color32::from_rgb(167, 238, 198),
                                                    palette.green,
                                                )
                                            }
                                        } else {
                                            (
                                                palette.amber_bg,
                                                palette.amber.linear_multiply(0.55),
                                                palette.amber,
                                            )
                                        };

                                    egui::Frame::none()
                                        .fill(strip_bg)
                                        .stroke(Stroke::new(1.0, strip_border))
                                        .rounding(8.0)
                                        .inner_margin(egui::Margin::symmetric(11.0, 8.0))
                                        .show(ui, |ui| {
                                            ui.set_width((card_inner_w - 24.0).max(200.0));
                                            if pv.matched_tickets > 0 {
                                                let preview_head: Vec<&str> = pv
                                                    .matched_labels
                                                    .iter()
                                                    .take(3)
                                                    .map(String::as_str)
                                                    .collect();
                                                let extra = pv.matched_labels.len().saturating_sub(3);
                                                let sample_text = if extra > 0 {
                                                    format!(
                                                        "{} 等共 {} 项",
                                                        preview_head.join("  ·  "),
                                                        pv.matched_tickets
                                                    )
                                                } else {
                                                    preview_head.join("  ·  ")
                                                };

                                                let resp = ui.horizontal(|ui| {
                                                    ui.spacing_mut().item_spacing.x = 7.0;
                                                    let (ic_r, _) = ui.allocate_exact_size(
                                                        Vec2::new(15.0, 15.0),
                                                        egui::Sense::hover(),
                                                    );
                                                    ui.painter().circle_filled(
                                                        ic_r.center(),
                                                        7.0,
                                                        accent_fg,
                                                    );
                                                    draw_vector_info(
                                                        ui.painter(),
                                                        ic_r.center(),
                                                        5.6,
                                                        Color32::WHITE,
                                                    );
                                                    ui.add(
                                                        egui::Label::new(
                                                            RichText::new(format!(
                                                                "预计监控 {}/{} 票档：{}",
                                                                pv.matched_tickets,
                                                                pv.total_tickets,
                                                                sample_text
                                                            ))
                                                            .size(12.0)
                                                            .color(accent_fg),
                                                        )
                                                        .wrap(true),
                                                    );
                                                });
                                                if pv.matched_labels.len() > 3 {
                                                    resp.response.on_hover_text(
                                                        pv.matched_labels.join("\n"),
                                                    );
                                                }
                                            } else {
                                                ui.horizontal(|ui| {
                                                    ui.spacing_mut().item_spacing.x = 7.0;
                                                    let (ic_r, _) = ui.allocate_exact_size(
                                                        Vec2::new(15.0, 15.0),
                                                        egui::Sense::hover(),
                                                    );
                                                    ui.painter().circle_filled(
                                                        ic_r.center(),
                                                        7.0,
                                                        accent_fg,
                                                    );
                                                    draw_vector_exclamation(
                                                        ui.painter(),
                                                        ic_r.center(),
                                                        5.8,
                                                        Color32::WHITE,
                                                    );
                                                    ui.add(
                                                        egui::Label::new(
                                                            RichText::new(format!(
                                                                "当前筛选条件未命中本项目任何已知票档（0/{}），请适当放宽场次、票价或关键词条件",
                                                                pv.total_tickets
                                                            ))
                                                            .size(12.0)
                                                            .color(accent_fg),
                                                        )
                                                        .wrap(true),
                                                    );
                                                });
                                            }
                                        });
                                }
                            }
                        });

                    ui.add_space(10.0);

                    // 卡片 ③：跳过关键词过滤（可选）
                    let kw_count = app.skip_words.as_ref().map_or(0, Vec::len);
                    egui::Frame::none()
                        .fill(palette.card_bg)
                        .stroke(Stroke::new(1.0, palette.card_border))
                        .rounding(10.0)
                        .inner_margin(egui::Margin::symmetric(14.0, 12.0))
                        .show(ui, |ui| {
                            ui.set_width(card_inner_w);
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 8.0;
                                ui.label(
                                    RichText::new("③ 跳过关键词过滤（可选）")
                                        .size(14.8)
                                        .strong()
                                        .color(palette.text_primary),
                                );
                                if kw_count > 0 {
                                    pill_badge(
                                        ui,
                                        &format!("已排除 {} 词", kw_count),
                                        palette.blue_bg,
                                        palette.blue,
                                    );
                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            if subtle_action_button(
                                                ui,
                                                "清空全部",
                                                palette.item_bg,
                                                palette.item_border,
                                                palette.text_secondary,
                                            )
                                            .clicked()
                                            {
                                                app.skip_words = None;
                                                skip_words_changed = true;
                                            }
                                        },
                                    );
                                }
                            });
                            ui.add_space(3.0);
                            ui.label(
                                RichText::new(
                                    "命中关键词的场次或票种将被自动跳过，多个词可用空格或逗号分隔",
                                )
                                .size(12.0)
                                .color(palette.text_muted),
                            );
                            ui.add_space(8.0);

                            let input_w = (card_inner_w - 86.0).clamp(160.0, 460.0);
                            ui.horizontal(|ui| {
                                let text_edit = ui.add(
                                    egui::TextEdit::singleline(&mut app.skip_words_input)
                                        .hint_text("例如：VIP、单日票、看台（回车或点击添加）")
                                        .desired_width(input_w)
                                        .min_size(Vec2::new(input_w, 30.0)),
                                );
                                let enter_pressed = text_edit.lost_focus()
                                    && !ime_composing
                                    && ui.input(|i| i.key_pressed(egui::Key::Enter));
                                if ui
                                    .add(
                                        egui::Button::new("添加")
                                            .rounding(6.0)
                                            .min_size(Vec2::new(62.0, 30.0)),
                                    )
                                    .clicked()
                                    || enter_pressed
                                {
                                    merge_skip_words(&mut app.skip_words, &app.skip_words_input);
                                    app.skip_words_input.clear();
                                    skip_words_changed = true;
                                }
                            });

                            if let Some(words) = app.skip_words.clone() {
                                if !words.is_empty() {
                                    ui.add_space(8.0);
                                    let mut word_to_delete: Option<String> = None;

                                    ui.horizontal_wrapped(|ui| {
                                        ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
                                        for word in &words {
                                            let chip = egui::Button::new(
                                                RichText::new(format!("{}  ×", word))
                                                    .color(Color32::WHITE)
                                                    .size(12.2),
                                            )
                                            .fill(palette.accent)
                                            .rounding(12.0);

                                            if ui
                                                .add(chip)
                                                .on_hover_text("点击删除该跳过关键词")
                                                .clicked()
                                            {
                                                word_to_delete = Some(word.clone());
                                            }
                                        }
                                    });

                                    if let Some(word) = word_to_delete {
                                        if let Some(words_mut) = &mut app.skip_words {
                                            if let Some(pos) =
                                                words_mut.iter().position(|w| w == &word)
                                            {
                                                words_mut.remove(pos);
                                            }
                                            if words_mut.is_empty() {
                                                app.skip_words = None;
                                            }
                                            skip_words_changed = true;
                                        }
                                    }
                                }
                            }
                        });

                    ui.add_space(6.0);
                },
            );
        });

    if let Some(ids) = save_as_default_buyers {
        app.custom_config
            .set_default_buyers_for_uid(biliticket_uid, ids);
        app.custom_config.enable_default_buyers = true;
        if app.auto_save_settings() {
            app.show_success("已保存为当前账号默认购票人，下次打开将自动勾选");
        }
    }

    if skip_words_changed {
        app.persist_skip_words();
    }

    if add_buyer_clicked {
        app.add_buyer_input = crate::windows::add_buyer::AddBuyerInput::default();
        app.add_buyer_active_task_id = None;
        app.add_buyer_submitting = false;
        app.add_buyer_error = None;
        app.show_add_buyer_window = Some(uid.to_string());
    }

    if refresh_buyers_clicked {
        app.buyer_info_requesting = false;
        app.buyer_info_active_task_id = None;
        app.invalidate_buyer_cache(biliticket_uid);
        app.reset_buyer_selection();
    }

    if refresh_project_header || refresh_project_body {
        if let Some(bt) = app.bilibiliticket_list.get_mut(biliticket_index) {
            bt.project_info = None;
        }
        app.project_info_requesting = false;
        app.project_info_active_task_id = None;
        app.project_info_error = None;
        app.project_info_last_request_time = None;
    }

    if submit_clicked && price_valid {
        // 若用户在输入框中键入了尚未点击"添加"的关键词，提交前自动合并并持久化
        if !app.skip_words_input.trim().is_empty() {
            merge_skip_words(&mut app.skip_words, &app.skip_words_input);
            app.skip_words_input.clear();
            app.persist_skip_words();
        }
        app.record_recent_project_and_save(
            &project_id,
            project_title.as_deref().unwrap_or(""),
        );

        let final_filter = Mode2Filter {
            target_screen_ids: app.mode2_selected_screen_ids.clone(),
            min_price_fen: parse_price_yuan_to_fen(&app.mode2_min_price_input)
                .ok()
                .flatten(),
            max_price_fen: parse_price_yuan_to_fen(&app.mode2_max_price_input)
                .ok()
                .flatten(),
        }
        .normalized();

        if let Some(buyer_list) = app.selected_buyer_list.clone() {
            let valid_list: Vec<_> = buyer_list
                .into_iter()
                .filter(|sel| buyers.iter().any(|b| b.id == sel.id))
                .collect();

            if !valid_list.is_empty() {
                let ids: Vec<i64> = valid_list.iter().map(|b| b.id).collect();
                log::info!(
                    "开始捡漏模式，购票人IDs: {:?}，过滤条件: {}",
                    ids,
                    final_filter.summary()
                );

                let biliticket = &mut app.bilibiliticket_list[biliticket_index];
                biliticket.id_bind = 1;
                biliticket.buyer_info = Some(valid_list.clone());
                let biliticket_snapshot = biliticket.clone();

                let grab_ticket_request = GrabTicketRequest {
                    task_id: String::new(),
                    uid: biliticket_uid,
                    project_id,
                    screen_id: String::new(),
                    ticket_id: String::new(),
                    count: valid_list.len() as i16,
                    buyer_info: valid_list,
                    is_hot: true,
                    grab_mode: 2,
                    status: TaskStatus::Pending,
                    start_time: None,
                    cookie_manager,
                    biliticket: biliticket_snapshot,
                    local_captcha: app.local_captcha.clone(),
                    skip_words: app.skip_words.clone(),
                    mode2_filter: final_filter,
                };

                log::debug!("提交捡漏模式任务: {:?}", grab_ticket_request);

                match app
                    .task_manager
                    .submit_task(TaskRequest::GrabTicketRequest(grab_ticket_request))
                {
                    Ok(task_id) => {
                        log::info!("提交捡漏模式任务成功，任务ID: {}", task_id);
                        app.show_success("捡漏任务已提交，请在「监视面板」查看进度");
                        app.confirm_ticket_info = None;
                        app.buyer_info_requesting = false;
                        app.buyer_info_active_task_id = None;
                        app.buyer_info_error = None;
                        app.reset_buyer_selection();
                    }
                    Err(e) => {
                        log::error!("提交捡漏模式任务失败: {}", e);
                        app.show_error(format!("提交捡漏模式任务失败: {}", e));
                    }
                }
            }
        }
    }

    if !open || cancel_clicked {
        app.confirm_ticket_info = None;
        app.buyer_info_requesting = false;
        app.buyer_info_active_task_id = None;
        app.buyer_info_error = None;
        app.reset_buyer_selection();
    }
}

/// 渲染纯矢量自绘的 2 列（窄屏自动 1 列）场次多选卡片网格，严格与 ScrollArea 裁剪区求交，绝不透出底栏
pub(crate) fn render_mode2_screen_cards_grid(
    ui: &mut egui::Ui,
    screens: &[ScreenInfo],
    selected_screen_ids: &mut Vec<usize>,
    active_filter: &Mode2Filter,
    skip_words_lower: &[String],
    container_w: f32,
    palette: &ConfirmPalette,
) {
    let gap = 10.0;
    let cols: usize = if container_w >= 430.0 && screens.len() > 1 {
        2
    } else {
        1
    };
    let card_w = if cols == 2 {
        ((container_w - gap) * 0.5).floor().max(180.0)
    } else {
        container_w.max(200.0)
    };
    let card_h = 62.0;

    let mut toggle_screen_id: Option<usize> = None;

    for row in screens.chunks(cols) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            for screen in row {
                let sid = screen.id.unwrap_or(0);
                let is_selected = sid > 0 && selected_screen_ids.contains(&sid);
                let (rect, resp) =
                    ui.allocate_exact_size(Vec2::new(card_w, card_h), egui::Sense::click());
                let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);

                if ui.is_rect_visible(rect) {
                    let clip = rect.expand(1.5).intersect(ui.clip_rect());
                    if clip.is_positive() {
                        let painter = ui.painter_at(clip);
                        let fill = if is_selected {
                            palette.blue_bg
                        } else if resp.hovered() {
                            palette.item_hover_bg
                        } else {
                            palette.item_bg
                        };
                        let stroke = if is_selected {
                            Stroke::new(1.5, palette.accent)
                        } else if resp.hovered() {
                            Stroke::new(1.0, palette.accent.linear_multiply(0.55))
                        } else {
                            Stroke::new(1.0, palette.item_border)
                        };
                        painter.rect(rect, Rounding::same(9.0), fill, stroke);

                        // 左侧纯矢量多选圆圈 + 抗锯齿对勾
                        let check_center = egui::pos2(rect.left() + 20.0, rect.center().y);
                        if is_selected {
                            painter.circle_filled(check_center, 8.5, palette.accent);
                            draw_vector_checkmark(&painter, check_center, 7.2, 2.0, Color32::WHITE);
                        } else {
                            painter.circle_stroke(
                                check_center,
                                8.0,
                                Stroke::new(1.4, palette.item_border),
                            );
                        }

                        // 右上角状态胶囊（有票 / 未开售 / 暂售罄）
                        let (status_txt, status_bg, status_fg) =
                            screen_status_badge(screen, palette);
                        let badge_galley = painter.layout_no_wrap(
                            status_txt.to_string(),
                            egui::FontId::proportional(10.8),
                            status_fg,
                        );
                        let badge_w = badge_galley.size().x + 12.0;
                        let badge_h = 18.0;
                        let badge_rect = egui::Rect::from_min_size(
                            egui::pos2(rect.right() - 10.0 - badge_w, rect.top() + 10.0),
                            Vec2::new(badge_w, badge_h),
                        );
                        painter.rect_filled(badge_rect, Rounding::same(5.0), status_bg);
                        painter.galley(
                            egui::pos2(
                                badge_rect.center().x - badge_galley.size().x * 0.5,
                                badge_rect.center().y - badge_galley.size().y * 0.5,
                            ),
                            badge_galley,
                        );

                        // 场次名称（单行截断，完整内容悬浮展示）
                        let text_left = rect.left() + 38.0;
                        let name_max_w = (badge_rect.left() - text_left - 8.0).max(40.0);
                        let raw_name = screen
                            .name
                            .as_deref()
                            .map(str::trim)
                            .filter(|s| !s.is_empty())
                            .unwrap_or("未命名场次");
                        let max_name_chars = ((name_max_w / 12.5).floor() as usize).max(6);
                        let display_name = truncate_chars(raw_name, max_name_chars);
                        let name_galley = painter.layout_no_wrap(
                            display_name,
                            egui::FontId::proportional(13.2),
                            palette.text_primary,
                        );
                        painter.galley(
                            egui::pos2(
                                text_left,
                                rect.top() + 11.0 + (18.0 - name_galley.size().y) * 0.5,
                            ),
                            name_galley,
                        );

                        // 第二行：价格跨度、票档数量与当前条件命中数
                        let mut sub_text = screen_price_range_label(screen);
                        if active_filter.has_price_filter() || !skip_words_lower.is_empty() {
                            let matched =
                                screen_matched_ticket_count(screen, active_filter, skip_words_lower);
                            sub_text.push_str(&format!("  ·  命中 {}", matched));
                        }
                        let sub_max_w = (rect.right() - text_left - 10.0).max(40.0);
                        let sub_max_chars = ((sub_max_w / 8.0).floor() as usize).max(10);
                        let sub_galley = painter.layout_no_wrap(
                            truncate_chars(&sub_text, sub_max_chars),
                            egui::FontId::proportional(11.6),
                            if is_selected {
                                palette.blue
                            } else {
                                palette.text_secondary
                            },
                        );
                        painter.galley(
                            egui::pos2(text_left, rect.bottom() - 12.0 - sub_galley.size().y),
                            sub_galley,
                        );
                    }
                }

                // 悬浮提示：完整场次名 + 下属全部票档明细
                let mut tooltip_lines = vec![screen
                    .name
                    .as_deref()
                    .unwrap_or("未命名场次")
                    .to_string()];
                for t in &screen.ticket_list {
                    let desc = t.desc.as_deref().unwrap_or("未知票种");
                    let price_s = t
                        .price
                        .map(|p| format!("¥{}", format_fen_compact(p as u64)))
                        .unwrap_or_else(|| "未知价".to_string());
                    let state_s = if t.clickable.unwrap_or(false) {
                        "可售"
                    } else {
                        "暂不可售"
                    };
                    tooltip_lines.push(format!("• {}  {}（{}）", desc, price_s, state_s));
                }
                let resp = resp.on_hover_text(tooltip_lines.join("\n"));

                if resp.clicked() && sid > 0 {
                    toggle_screen_id = Some(sid);
                }
            }
        });
        ui.add_space(8.0);
    }

    if let Some(sid) = toggle_screen_id {
        if let Some(pos) = selected_screen_ids.iter().position(|&id| id == sid) {
            selected_screen_ids.remove(pos);
        } else {
            selected_screen_ids.push(sid);
        }
    }
}

/// 严格等高的货币输入框（带 ¥ 前缀、焦点/错误高亮边框）
fn render_price_input_box(
    ui: &mut egui::Ui,
    id_salt: &str,
    value: &mut String,
    hint: &str,
    box_w: f32,
    is_invalid: bool,
    palette: &ConfirmPalette,
) {
    let id = ui.make_persistent_id(id_salt);
    let has_focus = ui.ctx().memory(|m| m.has_focus(id));
    let stroke = if is_invalid {
        Stroke::new(1.4, palette.red)
    } else if has_focus {
        Stroke::new(1.4, palette.accent)
    } else {
        Stroke::new(1.0, palette.item_border)
    };

    egui::Frame::none()
        .fill(palette.item_bg)
        .stroke(stroke)
        .rounding(8.0)
        .inner_margin(egui::Margin::symmetric(10.0, 5.0))
        .show(ui, |ui| {
            ui.set_width((box_w - 22.0).max(80.0));
            ui.set_height(22.0);
            ui.horizontal_centered(|ui| {
                ui.spacing_mut().item_spacing.x = 5.0;
                ui.label(
                    RichText::new("¥")
                        .size(13.0)
                        .strong()
                        .color(if is_invalid {
                            palette.red
                        } else {
                            palette.text_muted
                        }),
                );
                let edit_w = (ui.available_width() - 2.0).max(56.0);
                ui.add(
                    egui::TextEdit::singleline(value)
                        .id(id)
                        .hint_text(hint)
                        .font(egui::FontId::proportional(13.0))
                        .text_color(palette.text_primary)
                        .desired_width(edit_w)
                        .frame(false),
                );
            });
        });
}

fn render_price_tier_chip(
    ui: &mut egui::Ui,
    label: &str,
    is_solid_active: bool,
    is_soft_active: bool,
    palette: &ConfirmPalette,
) -> egui::Response {
    let (fill, stroke, text_color) = if is_solid_active {
        (palette.accent, Stroke::new(1.0, palette.accent), Color32::WHITE)
    } else if is_soft_active {
        (
            palette.blue_bg,
            Stroke::new(1.0, palette.accent.linear_multiply(0.75)),
            palette.blue,
        )
    } else {
        (
            palette.item_bg,
            Stroke::new(1.0, palette.item_border),
            palette.text_secondary,
        )
    };

    ui.add(
        egui::Button::new(
            RichText::new(label)
                .size(12.0)
                .strong()
                .color(text_color),
        )
        .fill(fill)
        .stroke(stroke)
        .rounding(12.0)
        .min_size(Vec2::new(46.0, 24.0)),
    )
    .on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// 自绘严格居中的主 CTA 按钮，避免在右对齐布局下文字偏左贴边
fn render_centered_primary_button(
    ui: &mut egui::Ui,
    label: &str,
    size: Vec2,
    enabled: bool,
    palette: &ConfirmPalette,
) -> bool {
    let sense = if enabled {
        egui::Sense::click()
    } else {
        egui::Sense::hover()
    };
    let (rect, resp) = ui.allocate_exact_size(size, sense);
    let resp = if enabled {
        resp.on_hover_cursor(egui::CursorIcon::PointingHand)
    } else {
        resp
    };

    if ui.is_rect_visible(rect) {
        let fill = if !enabled {
            palette.badge_bg
        } else if resp.is_pointer_button_down_on() {
            Color32::from_rgb(32, 112, 214)
        } else if resp.hovered() {
            Color32::from_rgb(58, 148, 252)
        } else {
            palette.accent
        };
        let text_color = if enabled {
            Color32::WHITE
        } else {
            palette.text_muted
        };
        let painter = ui.painter();
        painter.rect_filled(rect, Rounding::same(7.0), fill);
        painter.text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            label,
            egui::FontId::proportional(14.0),
            text_color,
        );
    }

    enabled && resp.clicked()
}

/// 将输入串按空白/逗号拆分为关键词，去首尾空格并忽略大小写去重后追加
pub(crate) fn merge_skip_words(existing: &mut Option<Vec<String>>, raw_input: &str) {
    let mut words = existing.take().unwrap_or_default();
    for token in raw_input.split(|c: char| c.is_whitespace() || matches!(c, ',' | '，' | '、')) {
        let trimmed = token.trim();
        if trimmed.is_empty() {
            continue;
        }
        let lower = trimmed.to_lowercase();
        if !words.iter().any(|w| w.to_lowercase() == lower) {
            words.push(trimmed.to_string());
        }
    }
    if words.is_empty() {
        *existing = None;
    } else {
        *existing = Some(words);
    }
}

#[cfg(test)]
mod tests {
    use super::{
        collect_unique_price_tiers, compute_mode2_preview, merge_skip_words,
        render_mode2_screen_cards_grid,
    };
    use crate::windows::confirm_ticket::ConfirmPalette;
    use common::taskmanager::Mode2Filter;
    use common::ticket::{SaleFlag, ScreenInfo, ScreenTicketInfo, TicketInfo};
    use eframe::egui;

    fn sample_project() -> TicketInfo {
        TicketInfo {
            id: Some(100001),
            name: Some("示例动漫嘉年华".to_string()),
            screen_list: vec![
                ScreenInfo {
                    id: Some(200001),
                    name: Some("2026-05-01 第一天".to_string()),
                    clickable: true,
                    ticket_list: vec![
                        ScreenTicketInfo {
                            id: Some(300001),
                            price: Some(10800),
                            desc: Some("预售普通票".to_string()),
                            clickable: Some(true),
                            screen_name: Some("2026-05-01 第一天".to_string()),
                            ..Default::default()
                        },
                        ScreenTicketInfo {
                            id: Some(300002),
                            price: Some(38000),
                            desc: Some("VIP优先入场票".to_string()),
                            clickable: Some(false),
                            screen_name: Some("2026-05-01 第一天".to_string()),
                            ..Default::default()
                        },
                    ],
                    ..Default::default()
                },
                ScreenInfo {
                    id: Some(200002),
                    name: Some("2026-05-02 第二天".to_string()),
                    clickable: false,
                    sale_flag: SaleFlag {
                        number: 2,
                        display_name: "已售罄".to_string(),
                    },
                    ticket_list: vec![
                        ScreenTicketInfo {
                            id: Some(300003),
                            price: Some(10800),
                            desc: Some("预售普通票".to_string()),
                            clickable: Some(false),
                            screen_name: Some("2026-05-02 第二天".to_string()),
                            ..Default::default()
                        },
                        ScreenTicketInfo {
                            id: Some(300004),
                            price: Some(22800),
                            desc: Some("特典纪念票".to_string()),
                            clickable: Some(false),
                            screen_name: Some("2026-05-02 第二天".to_string()),
                            ..Default::default()
                        },
                    ],
                    ..Default::default()
                },
            ],
            ..Default::default()
        }
    }

    #[test]
    fn merge_skip_words_trims_and_deduplicates_case_insensitively() {
        let mut words = None;
        merge_skip_words(&mut words, "  VIP  vip, 预售，VIP  测试 ");
        assert_eq!(
            words,
            Some(vec![
                "VIP".to_string(),
                "预售".to_string(),
                "测试".to_string()
            ])
        );

        merge_skip_words(&mut words, "vip 测试 新增");
        assert_eq!(
            words,
            Some(vec![
                "VIP".to_string(),
                "预售".to_string(),
                "测试".to_string(),
                "新增".to_string()
            ])
        );

        let mut empty = None;
        merge_skip_words(&mut empty, "   , ， ");
        assert_eq!(empty, None);
    }

    #[test]
    fn mode2_preview_and_price_tiers_respect_screen_price_and_skip_words() {
        let project = sample_project();

        // 全部场次去重排序价位
        assert_eq!(
            collect_unique_price_tiers(&project, &[]),
            vec![10800, 22800, 38000]
        );
        // 仅第一天场次价位
        assert_eq!(
            collect_unique_price_tiers(&project, &[200001]),
            vec![10800, 38000]
        );

        // 仅勾选第二天 + 票价 <= 250 元 => 命中第二天普通票 + 特典票（2/4）
        let f1 = Mode2Filter {
            target_screen_ids: vec![200002],
            min_price_fen: None,
            max_price_fen: Some(25000),
        };
        let pv1 = compute_mode2_preview(&project, &f1, &None);
        assert_eq!(pv1.total_tickets, 4);
        assert_eq!(pv1.matched_tickets, 2);

        // 叠加跳过关键词 "特典" => 仅命中第二天普通票（1/4）
        let pv2 = compute_mode2_preview(&project, &f1, &Some(vec!["特典".to_string()]));
        assert_eq!(pv2.matched_tickets, 1);

        // 严格无命中（第一天 + 200~300 元）=> 0/4
        let f_zero = Mode2Filter {
            target_screen_ids: vec![200001],
            min_price_fen: Some(20000),
            max_price_fen: Some(30000),
        };
        let pv_zero = compute_mode2_preview(&project, &f_zero, &None);
        assert_eq!(pv_zero.matched_tickets, 0);
    }

    #[test]
    fn mode2_screen_cards_grid_stays_within_bounds_across_wide_and_narrow_widths() {
        let project = sample_project();
        let ctx = egui::Context::default();
        let palette = ConfirmPalette::from_dark_mode(false);
        let filter = Mode2Filter::default();

        for width in [680.0_f32, 360.0_f32] {
            let mut selected = vec![200001usize];
            let mut measured_widths = Vec::new();
            for _ in 0..8 {
                let raw = egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(width + 60.0, 600.0),
                    )),
                    ..Default::default()
                };
                let _ = ctx.run(raw, |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        let resp = ui.allocate_ui_with_layout(
                            egui::vec2(width, 0.0),
                            egui::Layout::top_down(egui::Align::Min),
                            |ui| {
                                ui.set_width(width);
                                render_mode2_screen_cards_grid(
                                    ui,
                                    &project.screen_list,
                                    &mut selected,
                                    &filter,
                                    &[],
                                    width,
                                    &palette,
                                );
                            },
                        );
                        measured_widths.push(resp.response.rect.width());
                    });
                });
            }
            let max_w = measured_widths.iter().copied().fold(0.0_f32, f32::max);
            assert!(
                max_w <= width + 2.0,
                "screen cards grid overflowed container width {} (got {})",
                width,
                max_w
            );
            assert!(
                (measured_widths[0] - *measured_widths.last().unwrap()).abs() < 1.0,
                "screen cards grid drifted horizontally across frames: {:?}",
                measured_widths
            );
        }
    }
}
