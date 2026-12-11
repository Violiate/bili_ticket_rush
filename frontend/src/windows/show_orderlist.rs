use chrono::TimeZone;
use common::show_orderlist::Order;
use eframe::egui::{self, Color32, Image, RichText, Rounding, Stroke, Vec2};

use crate::app::{ImageLoadState, Myapp};
use crate::windows::confirm_ticket::{draw_inline_status_icon, draw_vector_info};
use crate::windows::{bounded_window_sizes, show_resizable_body_with};

const ORDER_PAGE_SIZE: usize = 10;
const ORDER_FILTER_MEM_KEY: &str = "orderlist_status_filter_v2";
const ORDER_SEARCH_MEM_KEY: &str = "orderlist_search_query_v2";

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum OrderFilter {
    All,
    Unpaid,
    Completed,
    Closed,
}

impl OrderFilter {
    fn label(self) -> &'static str {
        match self {
            OrderFilter::All => "全部订单",
            OrderFilter::Unpaid => "待支付",
            OrderFilter::Completed => "已完成",
            OrderFilter::Closed => "已取消/其他",
        }
    }

    fn matches(self, order: &Order) -> bool {
        match self {
            OrderFilter::All => true,
            OrderFilter::Unpaid => is_order_unpaid(order),
            OrderFilter::Completed => !is_order_unpaid(order) && order.status == 2,
            OrderFilter::Closed => !is_order_unpaid(order) && order.status != 2,
        }
    }
}

#[derive(Clone, Copy)]
struct OrderPalette {
    card_bg: Color32,
    card_border: Color32,
    card_hover_border: Color32,
    unpaid_accent: Color32,
    detail_bg: Color32,
    detail_border: Color32,
    poster_bg: Color32,
    poster_border: Color32,
    divider: Color32,
    text_primary: Color32,
    text_secondary: Color32,
    text_muted: Color32,
    accent: Color32,
    accent_soft: Color32,
    emerald: Color32,
    emerald_soft: Color32,
    amber: Color32,
    amber_soft: Color32,
    red: Color32,
    red_soft: Color32,
    price_red: Color32,
    badge_bg: Color32,
    btn_bg: Color32,
    btn_border: Color32,
}

impl OrderPalette {
    fn from_dark_mode(dark: bool) -> Self {
        if dark {
            Self {
                card_bg: Color32::from_rgb(31, 34, 43),
                card_border: Color32::from_rgb(56, 62, 76),
                card_hover_border: Color32::from_rgb(84, 132, 206),
                unpaid_accent: Color32::from_rgb(245, 158, 11),
                detail_bg: Color32::from_rgb(24, 27, 35),
                detail_border: Color32::from_rgb(48, 54, 68),
                poster_bg: Color32::from_rgb(39, 43, 54),
                poster_border: Color32::from_rgb(62, 68, 84),
                divider: Color32::from_rgb(50, 56, 70),
                text_primary: Color32::from_rgb(238, 241, 248),
                text_secondary: Color32::from_rgb(184, 191, 208),
                text_muted: Color32::from_rgb(132, 140, 158),
                accent: Color32::from_rgb(59, 130, 246),
                accent_soft: Color32::from_rgb(26, 48, 84),
                emerald: Color32::from_rgb(52, 211, 153),
                emerald_soft: Color32::from_rgb(20, 58, 42),
                amber: Color32::from_rgb(251, 191, 36),
                amber_soft: Color32::from_rgb(66, 48, 20),
                red: Color32::from_rgb(248, 113, 113),
                red_soft: Color32::from_rgb(64, 26, 30),
                price_red: Color32::from_rgb(251, 113, 133),
                badge_bg: Color32::from_rgb(48, 54, 68),
                btn_bg: Color32::from_rgb(42, 47, 60),
                btn_border: Color32::from_rgb(70, 78, 96),
            }
        } else {
            Self {
                card_bg: Color32::from_rgb(255, 255, 255),
                card_border: Color32::from_rgb(220, 226, 238),
                card_hover_border: Color32::from_rgb(120, 166, 240),
                unpaid_accent: Color32::from_rgb(234, 140, 14),
                detail_bg: Color32::from_rgb(246, 248, 252),
                detail_border: Color32::from_rgb(226, 232, 244),
                poster_bg: Color32::from_rgb(242, 245, 250),
                poster_border: Color32::from_rgb(218, 224, 236),
                divider: Color32::from_rgb(232, 236, 244),
                text_primary: Color32::from_rgb(24, 30, 44),
                text_secondary: Color32::from_rgb(76, 84, 104),
                text_muted: Color32::from_rgb(126, 134, 152),
                accent: Color32::from_rgb(45, 136, 245),
                accent_soft: Color32::from_rgb(228, 240, 255),
                emerald: Color32::from_rgb(14, 154, 102),
                emerald_soft: Color32::from_rgb(224, 248, 236),
                amber: Color32::from_rgb(186, 98, 10),
                amber_soft: Color32::from_rgb(255, 244, 218),
                red: Color32::from_rgb(216, 48, 56),
                red_soft: Color32::from_rgb(254, 230, 230),
                price_red: Color32::from_rgb(225, 42, 68),
                badge_bg: Color32::from_rgb(235, 239, 248),
                btn_bg: Color32::from_rgb(246, 248, 252),
                btn_border: Color32::from_rgb(208, 216, 230),
            }
        }
    }
}

struct OrderListFrameActions {
    page_to_request: Option<usize>,
    images_to_request: Vec<(String, String)>,
    copied_order_id: Option<String>,
    pay_order_to_fetch: Option<Order>,
    toggle_detail_id: Option<String>,
    next_filter: Option<OrderFilter>,
    search_query: String,
}

impl Default for OrderListFrameActions {
    fn default() -> Self {
        Self {
            page_to_request: None,
            images_to_request: Vec::new(),
            copied_order_id: None,
            pay_order_to_fetch: None,
            toggle_detail_id: None,
            next_filter: None,
            search_query: String::new(),
        }
    }
}

pub fn show(app: &mut Myapp, ctx: &egui::Context) {
    let mut window_open = app.show_orderlist_window.is_some();
    if !window_open {
        return;
    }

    let uid_str = app.show_orderlist_window.clone().unwrap_or_default();
    let uid = uid_str.parse::<i64>().unwrap_or(0);
    let account_name = app
        .account_manager
        .accounts
        .iter()
        .find(|a| a.uid == uid)
        .map(|a| a.name.clone())
        .unwrap_or_else(|| format!("UID {}", uid));

    let current_orders = app
        .total_order_data
        .as_ref()
        .filter(|d| d.account_id == uid_str && d.page == app.orderlist_page)
        .and_then(|d| d.data.clone());

    let total_orders = current_orders
        .as_ref()
        .map(|d| d.data.total.max(0) as usize)
        .or_else(|| {
            app.total_order_data
                .as_ref()
                .filter(|d| d.account_id == uid_str)
                .and_then(|d| d.data.as_ref())
                .map(|d| d.data.total.max(0) as usize)
        })
        .unwrap_or(0);
    let total_pages = ((total_orders + ORDER_PAGE_SIZE - 1) / ORDER_PAGE_SIZE).max(1);
    let current_page = app.orderlist_page;

    let filter_id = egui::Id::new((ORDER_FILTER_MEM_KEY, uid));
    let active_filter = ctx
        .data(|d| d.get_temp::<OrderFilter>(filter_id))
        .unwrap_or(OrderFilter::All);
    let search_id = egui::Id::new((ORDER_SEARCH_MEM_KEY, uid));
    let initial_search_query = ctx
        .data(|d| d.get_temp::<String>(search_id))
        .unwrap_or_default();

    let unpaid_on_page = current_orders
        .as_ref()
        .map(|resp| resp.data.list.iter().filter(|o| is_order_unpaid(o)).count())
        .unwrap_or(0);

    let mut actions = OrderListFrameActions {
        search_query: initial_search_query,
        ..Default::default()
    };
    let mut esc_close = false;
    let palette = OrderPalette::from_dark_mode(ctx.style().visuals.dark_mode);
    let (default_sz, min_sz, max_sz) = bounded_window_sizes(ctx, 860.0, 640.0, 520.0, 400.0);

    let requesting = app.orderlist_requesting;
    let error_msg = app.orderlist_error.clone();
    let expanded_detail_id = app.orderlist_detail_id.clone();
    let paying_order_id = app.orderlist_paying_order_id.clone();

    egui::Window::new("个人订单中心")
        .id(egui::Id::new("orderlist_window_v2"))
        .open(&mut window_open)
        .collapsible(false)
        .default_size(default_sz)
        .min_width(min_sz[0])
        .min_height(min_sz[1])
        .resize(|r| r.max_size(max_sz))
        .constrain(true)
        .resizable(true)
        .show(ctx, |ui| {
            if ui.ctx().memory(|m| m.focus().is_none())
                && ui.input(|i| i.key_pressed(egui::Key::Escape))
            {
                esc_close = true;
            }

            show_resizable_body_with(
                ui,
                "orderlist_scroll_v2",
                &mut actions,
                |ui, acts| {
                    render_header_bar(
                        ui,
                        &account_name,
                        uid,
                        total_orders,
                        current_orders.is_some(),
                        unpaid_on_page,
                        active_filter,
                        requesting,
                        current_page,
                        &palette,
                        acts,
                    );
                },
                |ui, acts| {
                    render_footer_pagination(
                        ui,
                        current_page,
                        total_pages,
                        total_orders,
                        requesting,
                        &palette,
                        acts,
                    );
                },
                |ui, acts| {
                    let body_outer_w = (ui.available_width() - 6.0).max(320.0);

                    // 错误提示卡片
                    if let Some(ref err) = error_msg {
                        render_error_banner(
                            ui,
                            err,
                            requesting,
                            current_page,
                            body_outer_w,
                            &palette,
                            acts,
                        );
                        ui.add_space(10.0);
                    }

                    if let Some(ref order_resp) = current_orders {
                        if order_resp.data.list.is_empty() {
                            render_empty_state(
                                ui,
                                if current_page > 0 {
                                    "当前页暂无订单记录"
                                } else {
                                    "该账号暂无会员购订单记录"
                                },
                                "完成抢票或下单后，订单将自动同步显示在此处",
                                false,
                                body_outer_w,
                                &palette,
                                acts,
                            );
                        } else {
                            let filtered: Vec<&Order> = order_resp
                                .data
                                .list
                                .iter()
                                .filter(|o| {
                                    active_filter.matches(o)
                                        && matches_order_search(o, &acts.search_query)
                                })
                                .collect();

                            if filtered.is_empty() {
                                let has_search = !acts.search_query.trim().is_empty();
                                let empty_title = if has_search {
                                    format!("未找到包含「{}」的订单", acts.search_query.trim())
                                } else {
                                    format!("本页暂无「{}」状态的订单", active_filter.label())
                                };
                                render_empty_state(
                                    ui,
                                    &empty_title,
                                    "你可以清空搜索词、切换筛选标签或翻页查看更多订单",
                                    true,
                                    body_outer_w,
                                    &palette,
                                    acts,
                                );
                            } else {
                                for (idx, order) in filtered.iter().enumerate() {
                                    if idx > 0 {
                                        ui.add_space(10.0);
                                    }
                                    let is_expanded = expanded_detail_id.as_deref()
                                        == Some(order.order_id.as_str());
                                    render_order_card(
                                        ui,
                                        order,
                                        is_expanded,
                                        paying_order_id.as_deref(),
                                        &app.image_cache,
                                        body_outer_w,
                                        &palette,
                                        acts,
                                    );
                                }
                            }
                        }
                    } else if requesting {
                        render_loading_state(ui, body_outer_w, &palette);
                    } else if error_msg.is_none() {
                        render_empty_state(
                            ui,
                            "暂无订单数据",
                            "点击右上角「刷新订单」获取最新订单列表",
                            false,
                            body_outer_w,
                            &palette,
                            acts,
                        );
                    }

                    ui.add_space(8.0);
                },
            );
        });

    if let Some(next_filter) = actions.next_filter {
        ctx.data_mut(|d| d.insert_temp(filter_id, next_filter));
        if next_filter == OrderFilter::All && !actions.search_query.is_empty() {
            actions.search_query.clear();
        }
    }
    ctx.data_mut(|d| d.insert_temp(search_id, actions.search_query));

    if let Some(toggle_id) = actions.toggle_detail_id {
        if app.orderlist_detail_id.as_deref() == Some(toggle_id.as_str()) {
            app.orderlist_detail_id = None;
        } else {
            app.orderlist_detail_id = Some(toggle_id);
        }
    }

    for (key, url) in actions.images_to_request {
        app.request_image(&key, &url);
    }

    if let Some(oid) = actions.copied_order_id {
        app.show_success(format!("已复制订单号: {}", oid));
    }

    if let Some(order) = actions.pay_order_to_fetch {
        if uid > 0 {
            app.request_order_pay_qr(uid, &order);
        }
    }

    if let Some(target_page) = actions.page_to_request {
        if uid > 0 {
            app.orderlist_error = None;
            app.request_orderlist(uid, target_page);
        }
    }

    if !window_open || esc_close {
        app.show_orderlist_window = None;
        app.orderlist_requesting = false;
        app.orderlist_active_task_id = None;
        app.orderlist_error = None;
        app.orderlist_detail_id = None;
        app.orderlist_paying_order_id = None;
        app.orderlist_pay_task_id = None;
        app.orderlist_need_reload = false;
        app.clear_order_thumbnails();
    }
}

#[allow(clippy::too_many_arguments)]
fn render_header_bar(
    ui: &mut egui::Ui,
    account_name: &str,
    uid: i64,
    total_orders: usize,
    has_loaded: bool,
    unpaid_on_page: usize,
    active_filter: OrderFilter,
    requesting: bool,
    current_page: usize,
    palette: &OrderPalette,
    acts: &mut OrderListFrameActions,
) {
    // 第一行：标题 + 账号胶囊 + 刷新按钮
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        ui.label(
            RichText::new("全部订单")
                .size(18.0)
                .strong()
                .color(palette.text_primary),
        );
        render_pill(
            ui,
            &format!("{} · {}", account_name, uid),
            palette.accent_soft,
            palette.accent,
        );
        if has_loaded {
            render_pill(
                ui,
                &format!("共 {} 笔", total_orders),
                palette.badge_bg,
                palette.text_secondary,
            );
        }

        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            let refresh_label = if requesting { "刷新中..." } else { "刷新订单" };
            let refresh_btn = egui::Button::new(
                RichText::new(refresh_label)
                    .size(12.5)
                    .strong()
                    .color(palette.text_primary),
            )
            .fill(palette.btn_bg)
            .stroke(Stroke::new(1.0, palette.btn_border))
            .rounding(Rounding::same(7.0))
            .min_size(Vec2::new(76.0, 28.0));

            if ui
                .add_enabled(!requesting, refresh_btn)
                .on_hover_text("重新拉取当前页的最新订单与支付状态")
                .clicked()
            {
                acts.page_to_request = Some(current_page);
            }
            if requesting {
                ui.spinner();
            }
        });
    });

    ui.add_space(8.0);

    // 第二行：状态快速筛选胶囊条 + 右侧关键词实时搜索框
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = Vec2::new(7.0, 5.0);
        for filter in [
            OrderFilter::All,
            OrderFilter::Unpaid,
            OrderFilter::Completed,
            OrderFilter::Closed,
        ] {
            let selected = active_filter == filter;
            let label = if filter == OrderFilter::Unpaid && unpaid_on_page > 0 {
                format!("待支付 ({})", unpaid_on_page)
            } else {
                filter.label().to_string()
            };
            let (fill, stroke_c, fg) = if selected {
                (palette.accent, palette.accent, Color32::WHITE)
            } else if filter == OrderFilter::Unpaid && unpaid_on_page > 0 {
                (
                    palette.amber_soft,
                    palette.amber.linear_multiply(0.5),
                    palette.amber,
                )
            } else {
                (palette.btn_bg, palette.btn_border, palette.text_secondary)
            };

            let chip = egui::Button::new(RichText::new(label).size(12.0).strong().color(fg))
                .fill(fill)
                .stroke(Stroke::new(1.0, stroke_c))
                .rounding(Rounding::same(13.0))
                .min_size(Vec2::new(0.0, 25.0));

            if ui
                .add(chip)
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .clicked()
            {
                acts.next_filter = Some(filter);
            }
        }

        // 实时筛选搜索框（支持按活动名 / 订单号 / 场次即时过滤）
        let search_w = if ui.available_width() >= 210.0 {
            195.0
        } else {
            (ui.available_width() - 4.0).max(140.0)
        };
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            egui::Frame::none()
                .fill(palette.btn_bg)
                .stroke(Stroke::new(1.0, palette.btn_border))
                .rounding(Rounding::same(13.0))
                .inner_margin(egui::Margin::symmetric(9.0, 3.0))
                .show(ui, |ui| {
                    ui.set_width((search_w - 18.0).max(110.0));
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 4.0;
                        let has_text = !acts.search_query.is_empty();
                        let edit_w = (ui.available_width() - if has_text { 18.0 } else { 2.0 })
                            .max(80.0);
                        ui.add(
                            egui::TextEdit::singleline(&mut acts.search_query)
                                .hint_text("搜索活动 / 订单号")
                                .font(egui::FontId::proportional(12.0))
                                .text_color(palette.text_primary)
                                .desired_width(edit_w)
                                .frame(false),
                        );
                        if has_text
                            && ui
                                .add(
                                    egui::Button::new(
                                        RichText::new("×")
                                            .size(12.5)
                                            .color(palette.text_muted),
                                    )
                                    .frame(false)
                                    .min_size(Vec2::new(16.0, 16.0)),
                                )
                                .on_hover_text("清空搜索")
                                .clicked()
                        {
                            acts.search_query.clear();
                        }
                    });
                });
        });
    });

    ui.add_space(6.0);
    draw_hairline(ui, palette.divider);
    ui.add_space(6.0);
}

#[allow(clippy::too_many_arguments)]
fn render_footer_pagination(
    ui: &mut egui::Ui,
    current_page: usize,
    total_pages: usize,
    total_orders: usize,
    requesting: bool,
    palette: &OrderPalette,
    acts: &mut OrderListFrameActions,
) {
    ui.add_space(4.0);
    draw_hairline(ui, palette.divider);
    ui.add_space(6.0);

    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        let can_prev = !requesting && current_page > 0;
        let can_next = !requesting && (current_page + 1) * ORDER_PAGE_SIZE < total_orders;

        let prev_btn = egui::Button::new(
            RichText::new("上一页")
                .size(12.5)
                .color(if can_prev {
                    palette.text_primary
                } else {
                    palette.text_muted
                }),
        )
        .fill(palette.btn_bg)
        .stroke(Stroke::new(1.0, palette.btn_border))
        .rounding(Rounding::same(7.0))
        .min_size(Vec2::new(68.0, 28.0));
        if ui.add_enabled(can_prev, prev_btn).clicked() {
            acts.page_to_request = Some(current_page - 1);
        }

        egui::Frame::none()
            .fill(palette.badge_bg)
            .rounding(Rounding::same(7.0))
            .inner_margin(egui::Margin::symmetric(10.0, 4.0))
            .show(ui, |ui| {
                ui.label(
                    RichText::new(format!("第 {} / {} 页", current_page + 1, total_pages))
                        .size(12.2)
                        .strong()
                        .color(palette.text_primary),
                );
            });

        let next_btn = egui::Button::new(
            RichText::new("下一页")
                .size(12.5)
                .color(if can_next {
                    palette.text_primary
                } else {
                    palette.text_muted
                }),
        )
        .fill(palette.btn_bg)
        .stroke(Stroke::new(1.0, palette.btn_border))
        .rounding(Rounding::same(7.0))
        .min_size(Vec2::new(68.0, 28.0));
        if ui.add_enabled(can_next, next_btn).clicked() {
            acts.page_to_request = Some(current_page + 1);
        }

        if total_orders > 0 {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(
                    RichText::new(format!(
                        "每页 {} 笔  ·  共 {} 笔订单",
                        ORDER_PAGE_SIZE, total_orders
                    ))
                    .size(12.0)
                    .color(palette.text_muted),
                );
            });
        }
    });
}

fn render_error_banner(
    ui: &mut egui::Ui,
    err_msg: &str,
    requesting: bool,
    current_page: usize,
    outer_w: f32,
    palette: &OrderPalette,
    acts: &mut OrderListFrameActions,
) {
    let inner_w = (outer_w - 28.0).max(240.0);
    egui::Frame::none()
        .fill(palette.red_soft)
        .stroke(Stroke::new(1.0, palette.red.linear_multiply(0.65)))
        .rounding(Rounding::same(10.0))
        .inner_margin(egui::Margin::symmetric(14.0, 10.0))
        .show(ui, |ui| {
            ui.set_width(inner_w);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                draw_inline_status_icon(ui, false, palette.red, Color32::WHITE);
                let text_w = (inner_w - 110.0).max(140.0);
                ui.allocate_ui_with_layout(
                    Vec2::new(text_w, 0.0),
                    egui::Layout::top_down(egui::Align::Min),
                    |ui| {
                        ui.set_max_width(text_w);
                        ui.add(
                            egui::Label::new(
                                RichText::new(format!("获取订单列表失败：{}", err_msg))
                                    .size(13.0)
                                    .color(palette.red),
                            )
                            .wrap(true),
                        );
                    },
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let retry_btn = egui::Button::new(
                        RichText::new("重试")
                            .size(12.5)
                            .strong()
                            .color(Color32::WHITE),
                    )
                    .fill(palette.red)
                    .rounding(Rounding::same(6.0))
                    .min_size(Vec2::new(58.0, 26.0));
                    if ui.add_enabled(!requesting, retry_btn).clicked() {
                        acts.page_to_request = Some(current_page);
                    }
                });
            });
        });
}

fn render_loading_state(ui: &mut egui::Ui, outer_w: f32, palette: &OrderPalette) {
    let inner_w = (outer_w - 28.0).max(240.0);
    egui::Frame::none()
        .fill(palette.card_bg)
        .stroke(Stroke::new(1.0, palette.card_border))
        .rounding(Rounding::same(11.0))
        .inner_margin(egui::Margin::symmetric(16.0, 48.0))
        .show(ui, |ui| {
            ui.set_width(inner_w);
            ui.vertical_centered(|ui| {
                ui.add(egui::Spinner::new().size(28.0));
                ui.add_space(12.0);
                ui.label(
                    RichText::new("正在同步个人订单列表...")
                        .size(14.5)
                        .strong()
                        .color(palette.text_primary),
                );
                ui.add_space(4.0);
                ui.label(
                    RichText::new("请稍候，正在向哔哩哔哩会员购获取最新订单状态")
                        .size(12.0)
                        .color(palette.text_muted),
                );
            });
        });
}

fn render_empty_state(
    ui: &mut egui::Ui,
    title: &str,
    subtitle: &str,
    show_reset_filter: bool,
    outer_w: f32,
    palette: &OrderPalette,
    acts: &mut OrderListFrameActions,
) {
    let inner_w = (outer_w - 28.0).max(240.0);
    egui::Frame::none()
        .fill(palette.card_bg)
        .stroke(Stroke::new(1.0, palette.card_border))
        .rounding(Rounding::same(11.0))
        .inner_margin(egui::Margin::symmetric(16.0, 44.0))
        .show(ui, |ui| {
            ui.set_width(inner_w);
            ui.vertical_centered(|ui| {
                ui.label(
                    RichText::new(title)
                        .size(15.5)
                        .strong()
                        .color(palette.text_primary),
                );
                ui.add_space(5.0);
                ui.label(
                    RichText::new(subtitle)
                        .size(12.5)
                        .color(palette.text_muted),
                );
                if show_reset_filter {
                    ui.add_space(12.0);
                    let btn = egui::Button::new(
                        RichText::new("查看全部订单")
                            .size(12.5)
                            .strong()
                            .color(Color32::WHITE),
                    )
                    .fill(palette.accent)
                    .rounding(Rounding::same(7.0))
                    .min_size(Vec2::new(108.0, 30.0));
                    if ui.add(btn).clicked() {
                        acts.next_filter = Some(OrderFilter::All);
                    }
                }
            });
        });
}

#[allow(clippy::too_many_arguments)]
fn render_order_card(
    ui: &mut egui::Ui,
    order: &Order,
    is_expanded: bool,
    paying_order_id: Option<&str>,
    image_cache: &std::collections::HashMap<String, ImageLoadState>,
    outer_w: f32,
    palette: &OrderPalette,
    acts: &mut OrderListFrameActions,
) {
    let unpaid = is_order_unpaid(order);
    let card_inner_w = (outer_w - 30.0).max(280.0);
    let card_border = if unpaid {
        palette.unpaid_accent.linear_multiply(0.75)
    } else {
        palette.card_border
    };

    let (status_bg, status_fg) = resolve_status_colors(order, palette);
    let status_label = if order.sub_status_name.trim().is_empty() {
        match order.status {
            1 => "待支付",
            2 => "已支付",
            4 => "已取消",
            _ => "状态未知",
        }
    } else {
        order.sub_status_name.trim()
    };

    let card_resp = egui::Frame::none()
        .fill(palette.card_bg)
        .stroke(Stroke::new(if unpaid { 1.3 } else { 1.0 }, card_border))
        .rounding(Rounding::same(11.0))
        .inner_margin(egui::Margin::symmetric(15.0, 12.0))
        .show(ui, |ui| {
            ui.set_width(card_inner_w);

            // ========== 卡片顶栏：类型标签 + 订单号（点击复制）+ 时间 + 状态胶囊 ==========
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 7.0;
                render_pill(
                    ui,
                    short_order_type_label(order.order_type),
                    palette.badge_bg,
                    palette.text_secondary,
                );

                let order_no_text = format!("NO. {}", order.order_id);
                let oid_resp = ui
                    .add(
                        egui::Label::new(
                            RichText::new(order_no_text)
                                .size(12.2)
                                .family(egui::FontFamily::Monospace)
                                .color(palette.text_secondary),
                        )
                        .sense(egui::Sense::click()),
                    )
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .on_hover_text("点击复制订单编号");
                if oid_resp.clicked() && !order.order_id.is_empty() {
                    ui.output_mut(|o| o.copied_text = order.order_id.clone());
                    acts.copied_order_id = Some(order.order_id.clone());
                }

                let formatted_time = format_order_time(&order.ctime);
                if !formatted_time.is_empty() && card_inner_w >= 540.0 {
                    ui.label(RichText::new("·").size(12.0).color(palette.text_muted));
                    ui.label(
                        RichText::new(formatted_time)
                            .size(11.8)
                            .color(palette.text_muted),
                    );
                }

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    render_pill(ui, status_label, status_bg, status_fg);
                });
            });

            ui.add_space(8.0);
            draw_hairline(ui, palette.divider);
            ui.add_space(10.0);

            // ========== 卡片主体：封面缩略图 + 居中详情 + 右侧金额与主按钮 ==========
            let poster_w = 78.0;
            let poster_h = 92.0;
            let right_col_w: f32 = if card_inner_w >= 620.0 { 166.0 } else { 142.0 };
            let col_gap = 12.0;
            let mid_col_w = (card_inner_w - poster_w - right_col_w - col_gap * 2.0 - 4.0).max(120.0);

            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = col_gap;

                // 左列：圆角框封面图
                render_poster_thumb(
                    ui,
                    order,
                    Vec2::new(poster_w, poster_h),
                    image_cache,
                    palette,
                    acts,
                );

                // 中列：活动标题 + 场次/张数 + 演出时间 + 支付渠道
                ui.allocate_ui_with_layout(
                    Vec2::new(mid_col_w, poster_h),
                    egui::Layout::top_down(egui::Align::Min),
                    |ui| {
                        ui.set_max_width(mid_col_w);
                        let title = if order.item_info.name.trim().is_empty() {
                            "未命名订单项目"
                        } else {
                            order.item_info.name.trim()
                        };
                        ui.add(
                            egui::Label::new(
                                RichText::new(title)
                                    .size(15.2)
                                    .strong()
                                    .color(palette.text_primary),
                            )
                            .wrap(true),
                        );

                        ui.add_space(6.0);

                        // 场次 / 票种 + 数量
                        let mut screen_parts: Vec<String> = Vec::new();
                        if !order.item_info.screen_name.trim().is_empty() {
                            screen_parts.push(order.item_info.screen_name.trim().to_string());
                        }
                        if !order.item_info.sku_name.trim().is_empty()
                            && order.item_info.sku_name.trim()
                                != order.item_info.screen_name.trim()
                        {
                            screen_parts.push(order.item_info.sku_name.trim().to_string());
                        }
                        let screen_summary = if screen_parts.is_empty() {
                            format!("{} 张", order.count.max(1))
                        } else {
                            format!("{}  ·  {} 张", screen_parts.join(" / "), order.count.max(1))
                        };
                        ui.add(
                            egui::Label::new(
                                RichText::new(screen_summary)
                                    .size(12.6)
                                    .color(palette.text_secondary),
                            )
                            .wrap(true),
                        );

                        // 演出时间（若有）
                        let start_t = format_order_time(&order.item_info.screen_start_time);
                        if !start_t.is_empty() {
                            ui.add_space(3.0);
                            ui.add(
                                egui::Label::new(
                                    RichText::new(format!("演出时间：{}", start_t))
                                        .size(11.8)
                                        .color(palette.text_muted),
                                )
                                .wrap(true),
                            );
                        }

                        // 支付渠道标签（若有）
                        if let Some(ref ch) = order.pay_channel {
                            let ch_clean = ch.trim();
                            if !ch_clean.is_empty() {
                                ui.add_space(4.0);
                                render_pill(ui, ch_clean, palette.badge_bg, palette.text_muted);
                            }
                        }
                    },
                );

                // 右列：价格突出展示 + 底部操作按钮
                ui.allocate_ui_with_layout(
                    Vec2::new(right_col_w, poster_h),
                    egui::Layout::top_down(egui::Align::Max),
                    |ui| {
                        ui.set_width(right_col_w);

                        // 价格块（右对齐）
                        let display_money = if order.pay_money > 0 {
                            order.pay_money
                        } else {
                            order.total_money.max(0)
                        };
                        ui.horizontal(|ui| {
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::BOTTOM),
                                |ui| {
                                    ui.spacing_mut().item_spacing.x = 4.0;
                                    ui.label(
                                        RichText::new(format!(
                                            "¥{:.2}",
                                            display_money as f64 / 100.0
                                        ))
                                        .size(18.5)
                                        .strong()
                                        .color(if unpaid {
                                            palette.price_red
                                        } else {
                                            palette.text_primary
                                        }),
                                    );
                                    ui.label(
                                        RichText::new(if unpaid { "待付" } else { "实付" })
                                            .size(11.5)
                                            .color(palette.text_muted),
                                    );
                                },
                            );
                        });

                        if order.total_money > display_money && display_money > 0 {
                            ui.label(
                                RichText::new(format!(
                                    "原价 ¥{:.2}",
                                    order.total_money as f64 / 100.0
                                ))
                                .size(11.2)
                                .color(palette.text_muted),
                            );
                        }

                        ui.add_space(10.0);

                        // 主按钮区
                        let is_fetching_this = paying_order_id == Some(order.order_id.as_str());
                        let any_fetching = paying_order_id.is_some();

                        if unpaid {
                            if is_fetching_this {
                                egui::Frame::none()
                                    .fill(palette.emerald_soft)
                                    .stroke(Stroke::new(
                                        1.0,
                                        palette.emerald.linear_multiply(0.5),
                                    ))
                                    .rounding(Rounding::same(7.0))
                                    .inner_margin(egui::Margin::symmetric(10.0, 5.0))
                                    .show(ui, |ui| {
                                        ui.horizontal(|ui| {
                                            ui.spinner();
                                            ui.label(
                                                RichText::new("获取支付码...")
                                                    .size(12.2)
                                                    .strong()
                                                    .color(palette.emerald),
                                            );
                                        });
                                    });
                            } else {
                                if centered_pill_button(
                                    ui,
                                    "立即扫码支付",
                                    13.0,
                                    Vec2::new(116.0, 30.0),
                                    7.0,
                                    !any_fetching,
                                    palette.emerald,
                                    Color32::TRANSPARENT,
                                    Color32::WHITE,
                                )
                                .on_hover_text("向 B 站重新拉取该订单的最新扫码支付链接并弹窗")
                                .clicked()
                                {
                                    acts.pay_order_to_fetch = Some(order.clone());
                                }
                            }
                            ui.add_space(5.0);
                        }

                        // 次级操作按钮行：查看详情 / 复制单号
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.spacing_mut().item_spacing.x = 6.0;
                            if centered_pill_button(
                                ui,
                                if is_expanded { "收起详情" } else { "详情" },
                                12.0,
                                Vec2::new(if is_expanded { 66.0 } else { 52.0 }, 24.0),
                                6.0,
                                true,
                                if is_expanded {
                                    palette.accent_soft
                                } else {
                                    palette.btn_bg
                                },
                                if is_expanded {
                                    palette.accent.linear_multiply(0.5)
                                } else {
                                    palette.btn_border
                                },
                                if is_expanded {
                                    palette.accent
                                } else {
                                    palette.text_secondary
                                },
                            )
                            .clicked()
                            {
                                acts.toggle_detail_id = Some(order.order_id.clone());
                            }

                            if centered_pill_button(
                                ui,
                                "复制单号",
                                12.0,
                                Vec2::new(64.0, 24.0),
                                6.0,
                                true,
                                palette.btn_bg,
                                palette.btn_border,
                                palette.text_secondary,
                            )
                            .clicked()
                            {
                                ui.output_mut(|o| o.copied_text = order.order_id.clone());
                                acts.copied_order_id = Some(order.order_id.clone());
                            }
                        });
                    },
                );
            });

            // ========== 可展开的精致凭证详情抽屉 ==========
            if is_expanded {
                ui.add_space(10.0);
                render_order_detail_drawer(ui, order, unpaid, card_inner_w, palette, acts);
            }
        })
        .response;

    // 待支付订单卡片左侧精致琥珀色竖向强调条
    if unpaid {
        let bar = egui::Rect::from_min_max(
            egui::pos2(card_resp.rect.left() + 3.0, card_resp.rect.top() + 12.0),
            egui::pos2(card_resp.rect.left() + 6.5, card_resp.rect.bottom() - 12.0),
        );
        ui.painter()
            .rect_filled(bar, Rounding::same(2.0), palette.unpaid_accent);
    } else if card_resp.hovered() {
        ui.painter().rect_stroke(
            card_resp.rect,
            Rounding::same(11.0),
            Stroke::new(1.1, palette.card_hover_border),
        );
    }
}

fn render_poster_thumb(
    ui: &mut egui::Ui,
    order: &Order,
    size: Vec2,
    image_cache: &std::collections::HashMap<String, ImageLoadState>,
    palette: &OrderPalette,
    acts: &mut OrderListFrameActions,
) {
    let raw_img_url = if !order.img.url.trim().is_empty() {
        order.img.url.as_str()
    } else {
        order.item_info.image.as_deref().unwrap_or("")
    };

    egui::Frame::none()
        .fill(palette.poster_bg)
        .stroke(Stroke::new(1.0, palette.poster_border))
        .rounding(Rounding::same(8.0))
        .inner_margin(egui::Margin::same(2.0))
        .show(ui, |ui| {
            let inner_sz = Vec2::new((size.x - 4.0).max(40.0), (size.y - 4.0).max(40.0));
            ui.add_sized(inner_sz, |ui: &mut egui::Ui| {
                if let Some(thumb_url) = normalize_order_thumb_url(raw_img_url) {
                    let cache_key = format!("order:{}", thumb_url);
                    match image_cache.get(&cache_key) {
                        Some(ImageLoadState::Loaded(tex)) => ui
                            .centered_and_justified(|ui| {
                                ui.add(
                                    Image::new(tex)
                                        .fit_to_exact_size(inner_sz)
                                        .rounding(Rounding::same(6.0)),
                                )
                            })
                            .inner,
                        Some(ImageLoadState::Loading) => ui
                            .centered_and_justified(|ui| ui.spinner())
                            .inner,
                        Some(ImageLoadState::Failed) => ui
                            .centered_and_justified(|ui| {
                                ui.label(
                                    RichText::new("暂无封面")
                                        .size(11.5)
                                        .color(palette.text_muted),
                                )
                            })
                            .inner,
                        None => {
                            acts.images_to_request.push((cache_key, thumb_url));
                            ui.centered_and_justified(|ui| ui.spinner()).inner
                        }
                    }
                } else {
                    ui.centered_and_justified(|ui| {
                        ui.label(
                            RichText::new("无封面")
                                .size(11.5)
                                .color(palette.text_muted),
                        )
                    })
                    .inner
                }
            });
        });
}

fn render_order_detail_drawer(
    ui: &mut egui::Ui,
    order: &Order,
    unpaid: bool,
    card_inner_w: f32,
    palette: &OrderPalette,
    acts: &mut OrderListFrameActions,
) {
    let drawer_inner_w = (card_inner_w - 26.0).max(240.0);
    egui::Frame::none()
        .fill(palette.detail_bg)
        .stroke(Stroke::new(1.0, palette.detail_border))
        .rounding(Rounding::same(8.0))
        .inner_margin(egui::Margin::symmetric(12.0, 10.0))
        .show(ui, |ui| {
            ui.set_width(drawer_inner_w);

            let created = format_order_time(&order.ctime);
            let show_start = format_order_time(&order.item_info.screen_start_time);
            let show_end = format_order_time(&order.item_info.screen_end_time);
            let time_range = if show_start.is_empty() {
                "-".to_string()
            } else if show_end.is_empty() {
                show_start
            } else {
                format!("{} ~ {}", show_start, show_end)
            };

            let rows: Vec<(&str, String)> = vec![
                ("订单编号", order.order_id.clone()),
                (
                    "项目 / 场次",
                    format!(
                        "项目 {}  ·  场次 {}",
                        if order.item_id > 0 {
                            order.item_id.to_string()
                        } else {
                            "-".to_string()
                        },
                        if order.item_info.screen_id.trim().is_empty() {
                            "-"
                        } else {
                            order.item_info.screen_id.trim()
                        }
                    ),
                ),
                (
                    "场次名称",
                    if order.item_info.screen_name.trim().is_empty() {
                        "-".to_string()
                    } else {
                        order.item_info.screen_name.trim().to_string()
                    },
                ),
                ("演出时间", time_range),
                (
                    "金额明细",
                    format!(
                        "{} 张  ·  总金额 ¥{:.2}  ·  实付 ¥{:.2}",
                        order.count.max(1),
                        order.total_money as f64 / 100.0,
                        order.pay_money as f64 / 100.0
                    ),
                ),
                (
                    "下单时间",
                    if created.is_empty() {
                        "-".to_string()
                    } else {
                        created
                    },
                ),
                (
                    "订单状态",
                    format!(
                        "{} (status={}, sub={})  ·  {}",
                        order.sub_status_name.trim(),
                        order.status,
                        order.sub_status,
                        order_type_label(order.order_type)
                    ),
                ),
            ];

            for (idx, (k, v)) in rows.iter().enumerate() {
                if idx > 0 {
                    ui.add_space(4.0);
                }
                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing.x = 10.0;
                    ui.add_sized(
                        [68.0, 18.0],
                        egui::Label::new(RichText::new(*k).size(12.0).color(palette.text_muted)),
                    );
                    let val_w = (drawer_inner_w - 84.0).max(120.0);
                    ui.allocate_ui_with_layout(
                        Vec2::new(val_w, 0.0),
                        egui::Layout::top_down(egui::Align::Min),
                        |ui| {
                            ui.set_max_width(val_w);
                            let rich = if *k == "订单编号" {
                                RichText::new(v)
                                    .size(12.2)
                                    .family(egui::FontFamily::Monospace)
                                    .color(palette.text_primary)
                            } else {
                                RichText::new(v).size(12.2).color(palette.text_primary)
                            };
                            ui.add(egui::Label::new(rich).wrap(true));
                        },
                    );
                });
            }

            if unpaid {
                ui.add_space(8.0);
                egui::Frame::none()
                    .fill(palette.amber_soft)
                    .stroke(Stroke::new(1.0, palette.amber.linear_multiply(0.4)))
                    .rounding(Rounding::same(7.0))
                    .inner_margin(egui::Margin::symmetric(10.0, 7.0))
                    .show(ui, |ui| {
                        ui.set_width((drawer_inner_w - 22.0).max(180.0));
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 7.0;
                            let (ic_rect, _) =
                                ui.allocate_exact_size(Vec2::splat(16.0), egui::Sense::hover());
                            ui.painter()
                                .circle_filled(ic_rect.center(), 7.5, palette.amber);
                            draw_vector_info(ui.painter(), ic_rect.center(), 6.2, Color32::WHITE);
                            ui.add(
                                egui::Label::new(
                                    RichText::new(
                                        "该订单待支付：可点击上方「立即扫码支付」弹窗扫码付款，或前往 B 站 App 会员购订单中心完成支付。",
                                    )
                                    .size(12.0)
                                    .color(palette.amber),
                                )
                                .wrap(true),
                            );
                        });
                    });
                let _ = acts;
            }
        });
}

#[allow(clippy::too_many_arguments)]
fn centered_pill_button(
    ui: &mut egui::Ui,
    text: &str,
    font_size: f32,
    size: Vec2,
    rounding: f32,
    enabled: bool,
    fill: Color32,
    border: Color32,
    text_color: Color32,
) -> egui::Response {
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
        let eff_fill = if !enabled {
            fill.linear_multiply(0.55)
        } else if resp.is_pointer_button_down_on() {
            fill.linear_multiply(0.88)
        } else if resp.hovered() {
            fill.linear_multiply(1.08)
        } else {
            fill
        };
        let eff_border = if border == Color32::TRANSPARENT {
            Stroke::NONE
        } else {
            Stroke::new(1.0, border)
        };
        let painter = ui.painter();
        painter.rect(rect, Rounding::same(rounding), eff_fill, eff_border);
        painter.text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            text,
            egui::FontId::proportional(font_size),
            if enabled {
                text_color
            } else {
                text_color.linear_multiply(0.65)
            },
        );
    }
    resp
}

fn render_pill(ui: &mut egui::Ui, text: &str, fill: Color32, text_color: Color32) {
    egui::Frame::none()
        .fill(fill)
        .rounding(Rounding::same(6.0))
        .inner_margin(egui::Margin::symmetric(7.5, 2.0))
        .show(ui, |ui| {
            ui.label(RichText::new(text).size(11.3).strong().color(text_color));
        });
}

fn draw_hairline(ui: &mut egui::Ui, color: Color32) {
    let (rect, _) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), 1.0), egui::Sense::hover());
    ui.painter().line_segment(
        [
            egui::pos2(rect.left(), rect.center().y),
            egui::pos2(rect.right(), rect.center().y),
        ],
        Stroke::new(1.0, color),
    );
}

fn resolve_status_colors(order: &Order, palette: &OrderPalette) -> (Color32, Color32) {
    if is_order_unpaid(order) {
        return (palette.amber_soft, palette.amber);
    }
    match order.status {
        2 => (palette.emerald_soft, palette.emerald),
        4 => (palette.red_soft, palette.red),
        _ => (palette.badge_bg, palette.text_muted),
    }
}

pub(crate) fn is_order_unpaid(order: &Order) -> bool {
    if order.status == 1 {
        return true;
    }
    let s = order.sub_status_name.trim();
    (s.contains("待支付") || s.contains("未支付"))
        && !s.contains("取消")
        && !s.contains("关闭")
        && !s.contains("超时")
}

pub(crate) fn matches_order_search(order: &Order, raw_query: &str) -> bool {
    let query = raw_query.trim().to_lowercase();
    if query.is_empty() {
        return true;
    }
    order.order_id.to_lowercase().contains(&query)
        || order.item_info.name.to_lowercase().contains(&query)
        || order.item_info.screen_name.to_lowercase().contains(&query)
        || order.item_info.sku_name.to_lowercase().contains(&query)
        || order.sub_status_name.to_lowercase().contains(&query)
}

fn short_order_type_label(order_type: i32) -> &'static str {
    match order_type {
        1 => "票务",
        2 => "周边",
        _ => "订单",
    }
}

fn order_type_label(order_type: i32) -> String {
    match order_type {
        1 => "普通票务订单".to_string(),
        2 => "周边商品订单".to_string(),
        other => format!("类型 {}", other),
    }
}

/// 智能格式化订单时间：若为 10 位秒级或 13 位毫秒级时间戳则转为本地可读时间，否则原样返回
pub(crate) fn format_order_time(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed == "0" {
        return String::new();
    }
    if trimmed.bytes().all(|b| b.is_ascii_digit()) {
        if let Ok(num) = trimmed.parse::<i64>() {
            let secs = if trimmed.len() >= 13 { num / 1000 } else { num };
            if secs > 946_684_800 {
                if let chrono::LocalResult::Single(dt) = chrono::Local.timestamp_opt(secs, 0) {
                    return dt.format("%Y-%m-%d %H:%M:%S").to_string();
                }
            }
        }
    }
    trimmed.to_string()
}

/// 规范化订单缩略图 URL：补全协议头，且仅在不含 `?` 与 `@` 时追加缩略图后缀
pub(crate) fn normalize_order_thumb_url(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }

    let normalized = if trimmed.starts_with("//") {
        format!("https:{}", trimmed)
    } else if let Some(rest) = trimmed.strip_prefix("http://") {
        format!("https://{}", rest)
    } else {
        trimmed.to_string()
    };

    if normalized.contains('?') || normalized.contains('@') {
        Some(normalized)
    } else {
        Some(format!("{}@148w_180h_1c.jpeg", normalized))
    }
}

#[cfg(test)]
mod tests {
    use super::{
        format_order_time, is_order_unpaid, matches_order_search, normalize_order_thumb_url,
        render_order_card, OrderListFrameActions, OrderPalette,
    };
    use common::show_orderlist::{ItemInfo, Order};
    use eframe::egui;
    use std::collections::HashMap;

    #[test]
    fn detects_unpaid_orders_accurately() {
        let unpaid_by_status = Order {
            status: 1,
            sub_status_name: "等待支付".to_string(),
            ..Default::default()
        };
        assert!(is_order_unpaid(&unpaid_by_status));

        let unpaid_by_name = Order {
            status: 0,
            sub_status_name: "待支付".to_string(),
            ..Default::default()
        };
        assert!(is_order_unpaid(&unpaid_by_name));

        let paid = Order {
            status: 2,
            sub_status_name: "已支付".to_string(),
            ..Default::default()
        };
        assert!(!is_order_unpaid(&paid));

        let cancelled = Order {
            status: 4,
            sub_status_name: "未支付已取消".to_string(),
            ..Default::default()
        };
        assert!(!is_order_unpaid(&cancelled));
    }

    #[test]
    fn format_order_time_handles_timestamps_and_formatted_strings() {
        assert_eq!(format_order_time(""), "");
        assert_eq!(format_order_time("0"), "");
        assert_eq!(
            format_order_time("2026-12-11 14:30:00"),
            "2026-12-11 14:30:00"
        );
        let formatted_sec = format_order_time("1733890000");
        assert!(formatted_sec.contains('-') && formatted_sec.contains(':'));
        let formatted_ms = format_order_time("1733890000000");
        assert_eq!(formatted_sec, formatted_ms);
    }

    #[test]
    fn normalize_order_thumb_url_handles_empty_query_at_and_normal_urls() {
        assert_eq!(normalize_order_thumb_url(""), None);
        assert_eq!(normalize_order_thumb_url("   "), None);
        assert_eq!(
            normalize_order_thumb_url("https://i0.hdslb.com/bfs/show/poster.jpg"),
            Some("https://i0.hdslb.com/bfs/show/poster.jpg@148w_180h_1c.jpeg".to_string())
        );
        assert_eq!(
            normalize_order_thumb_url("//i0.hdslb.com/bfs/show/poster.jpg"),
            Some("https://i0.hdslb.com/bfs/show/poster.jpg@148w_180h_1c.jpeg".to_string())
        );
        assert_eq!(
            normalize_order_thumb_url("http://i0.hdslb.com/bfs/show/poster.jpg"),
            Some("https://i0.hdslb.com/bfs/show/poster.jpg@148w_180h_1c.jpeg".to_string())
        );
        assert_eq!(
            normalize_order_thumb_url("https://i0.hdslb.com/bfs/show/poster.jpg@100w_100h.webp"),
            Some("https://i0.hdslb.com/bfs/show/poster.jpg@100w_100h.webp".to_string())
        );
        assert_eq!(
            normalize_order_thumb_url("https://i0.hdslb.com/bfs/show/poster.jpg?token=abc"),
            Some("https://i0.hdslb.com/bfs/show/poster.jpg?token=abc".to_string())
        );
    }

    #[test]
    fn order_card_layout_stays_stable_without_horizontal_drift() {
        let sample_order = Order {
            order_id: "1000000000000003".to_string(),
            order_type: 1,
            item_id: 100001,
            item_info: ItemInfo {
                name: "示例动漫嘉年华超长活动标题测试自动换行效果".to_string(),
                screen_id: "200001".to_string(),
                screen_name: "2026-05-01 预售VIP畅玩场".to_string(),
                sku_name: "VIP优先入场票".to_string(),
                screen_start_time: "2026-05-01 09:00:00".to_string(),
                ..Default::default()
            },
            total_money: 25600,
            count: 2,
            pay_money: 19800,
            pay_channel: Some("微信支付".to_string()),
            status: 1,
            sub_status: 1,
            ctime: "1733890000".to_string(),
            sub_status_name: "待支付".to_string(),
            ..Default::default()
        };

        assert!(matches_order_search(&sample_order, ""));
        assert!(matches_order_search(&sample_order, "00000003"));
        assert!(matches_order_search(&sample_order, "动漫嘉年华"));
        assert!(matches_order_search(&sample_order, "vip"));
        assert!(!matches_order_search(&sample_order, "不存在的活动"));

        let ctx = egui::Context::default();
        let cache = HashMap::new();
        let mut widths = Vec::new();
        for _ in 0..12 {
            let raw = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(1280.0, 800.0),
                )),
                ..Default::default()
            };
            let _ = ctx.run(raw, |ctx| {
                let palette = OrderPalette::from_dark_mode(false);
                let mut acts = OrderListFrameActions::default();
                let resp = egui::Window::new("个人订单中心")
                    .id(egui::Id::new("orderlist_stability_test_win"))
                    .default_size([860.0, 640.0])
                    .min_width(520.0)
                    .min_height(400.0)
                    .show(ctx, |ui| {
                        let w = (ui.available_width() - 6.0).max(320.0);
                        render_order_card(
                            ui,
                            &sample_order,
                            true,
                            None,
                            &cache,
                            w,
                            &palette,
                            &mut acts,
                        );
                    });
                if let Some(inner) = resp {
                    widths.push(inner.response.rect.width());
                }
            });
        }
        assert!(widths.len() >= 10);
        let early = widths[2];
        let final_w = *widths.last().unwrap();
        assert!(
            (final_w - early).abs() < 1.0 && final_w <= 880.0,
            "orderlist window width drifted: {:?}",
            widths
        );
    }
}
