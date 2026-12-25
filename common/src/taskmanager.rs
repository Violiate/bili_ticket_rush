use std::sync::Arc;
use std::time::Instant;

use base64::engine::general_purpose::STANDARD;
use base64::Engine;
use once_cell::sync::Lazy;
use reqwest::Client;

use crate::account::Account;
use crate::captcha::LocalCaptcha;
use crate::cookie_manager::CookieManager;
use crate::push::PushConfig;
use crate::show_orderlist::OrderResponse;
use crate::ticket::*;
use crate::utility::CustomConfig;

// 任务状态枚举
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TaskStatus {
    Pending,
    Running,
    Cancelling,
    Cancelled,
    Completed(bool),
    Failed(String),
}

// 任务请求枚举
pub enum TaskRequest {
    QrCodeLoginRequest(QrCodeLoginRequest),
    LoginSmsRequest(LoginSmsRequest),
    PushRequest(PushRequest),
    SubmitLoginSmsRequest(SubmitLoginSmsRequest),
    GetAllorderRequest(GetAllorderRequest),
    FetchOrderPayQrRequest(FetchOrderPayQrRequest),
    GetTicketInfoRequest(GetTicketInfoRequest),
    GetBuyerInfoRequest(GetBuyerInfoRequest),
    GrabTicketRequest(GrabTicketRequest),
    GenerateQrCodeRequest(GenerateQrCodeRequest),
    AddAccountRequest(AddAccountRequest),
    SignoutAccountRequest(SignoutAccountRequest),
    AddBuyerRequest(AddBuyerRequest),
    FetchPolicyRequest(FetchPolicyRequest),
    FetchImageRequest(FetchImageRequest),
    ResolveShortUrlRequest(ResolveShortUrlRequest),
}

// 任务结果枚举
#[derive(Clone)]
pub enum TaskResult {
    QrCodeLoginResult(TaskQrCodeLoginResult),
    LoginSmsResult(LoginSmsRequestResult),
    PushResult(PushRequestResult),
    SubmitSmsLoginResult(SubmitSmsLoginResult),
    GetAllorderRequestResult(GetAllorderRequestResult),
    FetchOrderPayQrResult(FetchOrderPayQrResult),
    GetTicketInfoResult(GetTicketInfoResult),
    GetBuyerInfoResult(GetBuyerInfoResult),
    GrabTicketResult(GrabTicketResult),
    GenerateQrCodeResult(GenerateQrCodeResult),
    AddAccountResult(AddAccountResult),
    SignoutAccountResult(SignoutAccountResult),
    AddBuyerResult(AddBuyerResult),
    FetchPolicyResult(FetchPolicyResult),
    FetchImageResult(FetchImageResult),
    ResolveShortUrlResult(ResolveShortUrlResult),
}

/// 捡漏模式精细化过滤条件：
/// - `target_screen_ids`: 为空表示监控全部场次；非空表示仅监控命中的场次 ID
/// - `min_price_fen` / `max_price_fen`: 票价区间（单位：分，闭区间 `[min, max]`）；`None` 表示该侧不限
#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Mode2Filter {
    pub target_screen_ids: Vec<usize>,
    pub min_price_fen: Option<u64>,
    pub max_price_fen: Option<u64>,
}

impl Mode2Filter {
    /// 规范化过滤条件：去重并剔除无效 0 场次 ID；若最低价大于最高价则自动对调
    pub fn normalized(&self) -> Self {
        let mut screen_ids = Vec::with_capacity(self.target_screen_ids.len());
        for &id in &self.target_screen_ids {
            if id > 0 && !screen_ids.contains(&id) {
                screen_ids.push(id);
            }
        }
        let (min_price_fen, max_price_fen) = match (self.min_price_fen, self.max_price_fen) {
            (Some(min), Some(max)) if min > max => (Some(max), Some(min)),
            other => other,
        };
        Self {
            target_screen_ids: screen_ids,
            min_price_fen,
            max_price_fen,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.target_screen_ids.is_empty()
            && self.min_price_fen.is_none()
            && self.max_price_fen.is_none()
    }

    pub fn has_price_filter(&self) -> bool {
        self.min_price_fen.is_some() || self.max_price_fen.is_some()
    }

    /// 校验场次是否命中（空列表代表不限场次）
    pub fn matches_screen(&self, screen_id: Option<usize>) -> bool {
        if self.target_screen_ids.is_empty() {
            return true;
        }
        screen_id.is_some_and(|id| self.target_screen_ids.contains(&id))
    }

    /// 校验票价（单位：分）是否落在闭区间内；开启票价过滤但票种缺少价格信息时保守跳过
    pub fn matches_price(&self, price_fen: Option<usize>) -> bool {
        if !self.has_price_filter() {
            return true;
        }
        let Some(p) = price_fen.map(|v| v as u64) else {
            return false;
        };
        let norm = self.normalized();
        norm.min_price_fen.map_or(true, |min| p >= min)
            && norm.max_price_fen.map_or(true, |max| p <= max)
    }

    /// 生成面向日志与 UI 状态条的简洁摘要文案
    pub fn summary(&self) -> String {
        let norm = self.normalized();
        let screen_part = if norm.target_screen_ids.is_empty() {
            "全部场次".to_string()
        } else {
            format!("指定 {} 个场次", norm.target_screen_ids.len())
        };
        let price_part = match (norm.min_price_fen, norm.max_price_fen) {
            (None, None) => "票价不限".to_string(),
            (Some(min), Some(max)) if min == max => {
                format!("仅限 ¥{}", format_fen_compact(min))
            }
            (Some(min), Some(max)) => {
                format!("¥{} ~ ¥{}", format_fen_compact(min), format_fen_compact(max))
            }
            (Some(min), None) => format!("¥{} 起", format_fen_compact(min)),
            (None, Some(max)) => format!("¥{} 及以下", format_fen_compact(max)),
        };
        format!("{} · {}", screen_part, price_part)
    }
}

/// 将分格式化为紧凑的元字符串（如 `10800 -> "108"`, `12850 -> "128.5"`, `9995 -> "99.95"`）
pub fn format_fen_compact(fen: u64) -> String {
    let yuan = fen / 100;
    let rem = fen % 100;
    if rem == 0 {
        yuan.to_string()
    } else if rem % 10 == 0 {
        format!("{}.{}", yuan, rem / 10)
    } else {
        format!("{}.{:02}", yuan, rem)
    }
}

/// 纯整数精确解析用户输入的元金额字符串为分（支持全角数字、前导 ¥/￥、最多 2 位小数）
pub fn parse_price_yuan_to_fen(raw: &str) -> Result<Option<u64>, String> {
    let normalized: String = raw
        .chars()
        .map(|c| match c {
            '\u{FF01}'..='\u{FF5E}' => char::from_u32(c as u32 - 0xFEE0).unwrap_or(c),
            '\u{3000}' => ' ',
            _ => c,
        })
        .collect();
    let trimmed = normalized
        .trim()
        .trim_start_matches(['¥', '￥'])
        .trim();
    if trimmed.is_empty() {
        return Ok(None);
    }

    let (int_part, frac_part) = match trimmed.split_once('.') {
        Some((i, f)) => {
            if f.contains('.') {
                return Err("金额格式有误，只能包含一个小数点".to_string());
            }
            (i, Some(f))
        }
        None => (trimmed, None),
    };

    if int_part.is_empty() || !int_part.bytes().all(|b| b.is_ascii_digit()) {
        return Err("请输入有效的非负数字金额（例如 180 或 128.5）".to_string());
    }
    let yuan: u64 = int_part
        .parse()
        .map_err(|_| "输入金额过大，请重新输入".to_string())?;
    if yuan > 1_000_000 {
        return Err("单张票价上限不能超过 1000000 元".to_string());
    }

    let frac_fen: u64 = match frac_part {
        None | Some("") => 0,
        Some(f) => {
            if f.len() > 2 || !f.bytes().all(|b| b.is_ascii_digit()) {
                return Err("金额最多支持两位小数（如 128.5 或 99.90）".to_string());
            }
            let val: u64 = f.parse().map_err(|_| "小数部分格式有误".to_string())?;
            if f.len() == 1 {
                val * 10
            } else {
                val
            }
        }
    };

    yuan.checked_mul(100)
        .and_then(|v| v.checked_add(frac_fen))
        .map(Some)
        .ok_or_else(|| "输入金额溢出，请重新输入".to_string())
}

// 抢票请求
#[derive(Clone, Debug)]
pub struct GrabTicketRequest {
    pub task_id: String,
    pub uid: i64,
    pub project_id: String,
    pub screen_id: String,
    pub ticket_id: String,
    pub count: i16,
    pub buyer_info: Vec<BuyerInfo>,
    pub cookie_manager: Arc<CookieManager>,
    pub biliticket: BilibiliTicket,
    pub grab_mode: u8,
    pub status: TaskStatus,
    pub start_time: Option<Instant>,
    pub is_hot: bool,
    pub local_captcha: LocalCaptcha,
    pub skip_words: Option<Vec<String>>,
    pub mode2_filter: Mode2Filter,
}

#[derive(Clone, Debug)]
pub struct GrabTicketResult {
    pub task_id: String,
    pub uid: i64,
    pub project_id: String,
    pub account_name: String,
    pub success: bool,
    pub message: String,
    pub order_id: Option<String>,
    pub pay_token: Option<String>,
    pub confirm_result: Option<ConfirmTicketResult>,
    pub pay_result: Option<CheckFakeResultData>,
}

// 获取购票人信息
#[derive(Clone, Debug)]
pub struct GetBuyerInfoRequest {
    pub uid: i64,
    pub task_id: String,
    pub cookie_manager: Arc<CookieManager>,
}

#[derive(Clone, Debug)]
pub struct GetBuyerInfoResult {
    pub task_id: String,
    pub uid: i64,
    pub buyer_info: Option<BuyerInfoResponse>,
    pub success: bool,
    pub message: String,
}

// 请求 project_id 票详情
#[derive(Clone, Debug)]
pub struct GetTicketInfoRequest {
    pub uid: i64,
    pub task_id: String,
    pub project_id: String,
    pub cookie_manager: Arc<CookieManager>,
    pub referer_link: String,
    /// 切换日期时复用项目详情，只请求新日期的场次。
    pub calendar_day: Option<(String, Box<TicketInfo>)>,
}

#[derive(Clone, Debug)]
pub struct GetTicketInfoResult {
    pub task_id: String,
    pub uid: i64,
    pub ticket_info: Option<InfoResponse>,
    pub success: bool,
    pub message: String,
}

#[derive(Clone)]
pub struct PushRequest {
    pub title: String,
    pub message: String,
    pub jump_url: Option<String>,
    pub push_config: PushConfig,
    pub push_type: PushType,
}

// 推送类型
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PushType {
    All,
    Bark,
    PushPlus,
    Fangtang,
    Dingtalk,
    WeChat,
    Gotify,
    Smtp,
}

// 推送结果结构体
#[derive(Clone)]
pub struct PushRequestResult {
    pub task_id: String,
    pub success: bool,
    pub message: String,
    pub push_type: PushType,
}

// 获取全部订单信息
pub struct GetAllorderRequest {
    pub task_id: String,
    pub cookie_manager: Arc<CookieManager>,
    pub status: TaskStatus,
    pub cookies: String,
    pub account_id: String,
    pub start_time: Option<Instant>,
    pub page: usize,
    pub page_size: usize,
}

#[derive(Clone)]
pub struct GetAllorderRequestResult {
    pub task_id: String,
    pub account_id: String,
    pub page: usize,
    pub success: bool,
    pub message: String,
    pub order_info: Option<OrderResponse>,
    pub timestamp: Instant,
}

// 从订单列表异步重新拉取待支付订单的扫码支付链接
pub struct FetchOrderPayQrRequest {
    pub task_id: String,
    pub uid: i64,
    pub account_name: String,
    pub order_id: String,
    pub project_name: String,
    pub screen_name: String,
    pub ticket_name: String,
    pub count: usize,
    pub pay_money_fen: i64,
    pub cookie_manager: Arc<CookieManager>,
}

#[derive(Clone, Debug)]
pub struct FetchOrderPayQrResult {
    pub task_id: String,
    pub uid: i64,
    pub account_name: String,
    pub order_id: String,
    pub project_name: String,
    pub screen_name: String,
    pub ticket_name: String,
    pub count: usize,
    pub pay_money_fen: i64,
    pub success: bool,
    pub pay_url: Option<String>,
    pub is_fallback_url: bool,
    pub message: String,
}

pub struct QrCodeLoginRequest {
    pub qrcode_key: String,
    pub qrcode_url: String,
    pub user_agent: Option<String>,
}

pub struct LoginSmsRequest {
    pub phone: String,
    pub client: Client,
    pub custom_config: CustomConfig,
    pub local_captcha: LocalCaptcha,
}

pub struct SubmitLoginSmsRequest {
    pub phone: String,
    pub code: String,
    pub captcha_key: String,
    pub client: Client,
}

#[derive(Clone)]
pub struct TaskQrCodeLoginResult {
    pub task_id: String,
    pub status: crate::login::QrCodeLoginStatus,
    pub cookie: Option<String>,
    pub error: Option<String>,
}

#[derive(Clone)]
pub struct LoginSmsRequestResult {
    pub task_id: String,
    pub phone: String,
    pub success: bool,
    pub message: String,
}

#[derive(Clone)]
pub struct SubmitSmsLoginResult {
    pub task_id: String,
    pub phone: String,
    pub success: bool,
    pub message: String,
    pub cookie: Option<String>,
}

// 异步生成登录二维码
pub struct GenerateQrCodeRequest {
    pub client: Client,
}

#[derive(Clone, Debug)]
pub struct GenerateQrCodeResult {
    pub task_id: String,
    pub success: bool,
    pub qrcode_key: Option<String>,
    pub qrcode_url: Option<String>,
    pub message: String,
}

// 异步添加账号
pub struct AddAccountRequest {
    pub cookie: String,
    pub client: Client,
    pub user_agent: String,
    pub source: String,
}

#[derive(Clone, Debug)]
pub struct AddAccountResult {
    pub task_id: String,
    pub success: bool,
    pub account: Option<Account>,
    pub source: String,
    pub message: String,
}

// 异步退出登录
pub struct SignoutAccountRequest {
    pub account: Account,
}

#[derive(Clone, Debug)]
pub struct SignoutAccountResult {
    pub task_id: String,
    pub uid: i64,
    pub remote_success: bool,
    pub message: String,
}

// 异步添加购票人
pub struct AddBuyerRequest {
    pub uid: i64,
    pub cookie_manager: Arc<CookieManager>,
    pub name: String,
    pub phone: String,
    pub id_type: i32,
    pub id_number: String,
    pub as_default_buyer: bool,
}

#[derive(Clone, Debug)]
pub struct AddBuyerResult {
    pub task_id: String,
    pub uid: i64,
    pub success: bool,
    pub message: String,
}

// 异步拉取策略配置
pub struct FetchPolicyRequest {
    pub client: Client,
    pub app: String,
    pub version: String,
    pub machine_id: String,
}

#[derive(Clone, Debug)]
pub struct FetchPolicyResult {
    pub task_id: String,
    pub success: bool,
    pub raw_response: Option<serde_json::Value>,
    pub error: Option<String>,
}

// 异步拉取图片字节（头像/封面等）
pub struct FetchImageRequest {
    pub key: String,
    pub url: String,
}

#[derive(Clone, Debug)]
pub struct FetchImageResult {
    pub task_id: String,
    pub key: String,
    pub url: String,
    pub bytes: Option<Vec<u8>>,
    pub error: Option<String>,
}

// 异步解析 b23.tv 会员购分享短链接
#[derive(Clone, Debug)]
pub struct ResolveShortUrlRequest {
    pub short_url: String,
}

#[derive(Clone, Debug)]
pub struct ResolveShortUrlResult {
    pub task_id: String,
    pub short_url: String,
    pub success: bool,
    pub project_id: Option<String>,
    pub resolved_url: Option<String>,
    pub message: String,
}

/// 运行中抢票任务的快照，供 UI 渲染（无 `Instant`，可直接跨线程 clone）
#[derive(Clone, Debug)]
pub struct RunningTaskInfo {
    pub task_id: String,
    /// 友好序号，#1 #2 …
    pub seq: u64,
    pub uid: i64,
    pub account_name: String,
    pub project_name: String,
    /// 0 定时 1 直接 2 捡漏
    pub grab_mode: u8,
    pub status: TaskStatus,
    /// 查询时即时算出的已运行秒数
    pub elapsed_secs: u64,
}

/// 已结束抢票任务的近期记录，供 UI 展示执行结果与历史
#[derive(Clone, Debug)]
pub struct RecentTaskInfo {
    pub task_id: String,
    pub uid: i64,
    pub account_name: String,
    pub project_id: String,
    pub project_name: String,
    pub grab_mode: u8,
    pub status: TaskStatus,
    pub message: String,
    pub started_at: std::time::Instant,
    pub finished_at: std::time::Instant,
}

pub trait TaskManager: Send + 'static {
    // 创建新的任务管理器
    fn new() -> Self
    where
        Self: Sized;

    // 提交任务
    fn submit_task(&mut self, request: TaskRequest) -> Result<String, String>;

    // 获取可用结果，返回 TaskResult 枚举
    fn get_results(&mut self) -> Vec<TaskResult>;

    // 取消任务
    fn cancel_task(&mut self, task_id: &str) -> Result<(), String>;

    // 获取任务状态
    fn get_task_status(&self, task_id: &str) -> Option<TaskStatus>;

    // 列出所有正在运行的抢票任务快照
    fn list_running_tasks(&self) -> Vec<RunningTaskInfo>;

    // 列出近期结束的抢票任务记录
    fn list_recent_tasks(&self) -> Vec<RecentTaskInfo>;

    // 清空近期任务记录
    fn clear_recent_tasks(&self);

    // 动态更新全局推送配置
    fn update_push_config(&self, push_config: PushConfig);

    // 取消指定账号 UID 下的所有活动任务，返回取消数量
    fn cancel_tasks_for_uid(&self, uid: i64) -> usize;

    // 关闭任务管理器
    fn shutdown(&mut self);
}

pub const DISCLAIMER_TEXT_ENCODED: &str = "4p2X5pys6aG555uu5a6M5YWo5YWN6LS55byA5rqQ77yM56aB5q2i5ZWG55So5oiW5pS26LS577yM5LuF5L6b5a2m5Lmg5L2/55So77yM6K+35Zyo5LiL6L29MjTlsI/ml7blhoXliKDpmaTvvIzkvb/nlKjmnKzova/ku7bpgKDmiJDnmoTkuIDliIflkI7mnpzor7foh6rooYzmib/mi4U=";

static DISCLAIMER_TEXT: Lazy<String> = Lazy::new(|| {
    let bytes = STANDARD
        .decode(DISCLAIMER_TEXT_ENCODED)
        .unwrap_or_default();
    String::from_utf8(bytes).unwrap_or_else(|_| "本项目免费开源".to_string())
});

#[allow(non_snake_case)]
pub fn TaskManager_debug() -> String {
    DISCLAIMER_TEXT.clone()
}

#[cfg(test)]
mod tests {
    use super::{format_fen_compact, parse_price_yuan_to_fen, Mode2Filter};

    #[test]
    fn price_yuan_parser_and_compact_formatter_are_exact() {
        assert_eq!(parse_price_yuan_to_fen(""), Ok(None));
        assert_eq!(parse_price_yuan_to_fen("   "), Ok(None));
        assert_eq!(parse_price_yuan_to_fen("0"), Ok(Some(0)));
        assert_eq!(parse_price_yuan_to_fen("108"), Ok(Some(10800)));
        assert_eq!(parse_price_yuan_to_fen("¥128.5"), Ok(Some(12850)));
        assert_eq!(parse_price_yuan_to_fen("￥19.99"), Ok(Some(1999)));
        assert_eq!(parse_price_yuan_to_fen("１８０．５０"), Ok(Some(18050)));
        assert!(parse_price_yuan_to_fen("-50").is_err());
        assert!(parse_price_yuan_to_fen("12.345").is_err());
        assert!(parse_price_yuan_to_fen("abc").is_err());
        assert!(parse_price_yuan_to_fen("1.2.3").is_err());

        assert_eq!(format_fen_compact(10800), "108");
        assert_eq!(format_fen_compact(12850), "128.5");
        assert_eq!(format_fen_compact(1999), "19.99");
        assert_eq!(format_fen_compact(5), "0.05");
    }

    #[test]
    fn mode2_filter_normalization_matching_and_summary() {
        let raw = Mode2Filter {
            target_screen_ids: vec![0, 200001, 200001, 200002],
            min_price_fen: Some(38000),
            max_price_fen: Some(10800),
        };
        let norm = raw.normalized();
        assert_eq!(norm.target_screen_ids, vec![200001, 200002]);
        assert_eq!(norm.min_price_fen, Some(10800));
        assert_eq!(norm.max_price_fen, Some(38000));
        assert!(norm.matches_screen(Some(200001)));
        assert!(!norm.matches_screen(Some(200003)));
        assert!(!norm.matches_screen(None));

        // 闭区间边界与缺失价格保护
        assert!(norm.matches_price(Some(10800)));
        assert!(norm.matches_price(Some(22800)));
        assert!(norm.matches_price(Some(38000)));
        assert!(!norm.matches_price(Some(10799)));
        assert!(!norm.matches_price(Some(38001)));
        assert!(!norm.matches_price(None));
        assert_eq!(norm.summary(), "指定 2 个场次 · ¥108 ~ ¥380");

        let exact = Mode2Filter {
            target_screen_ids: vec![],
            min_price_fen: Some(18000),
            max_price_fen: Some(18000),
        };
        assert_eq!(exact.summary(), "全部场次 · 仅限 ¥180");

        let empty = Mode2Filter::default();
        assert!(empty.is_empty());
        assert!(empty.matches_screen(None));
        assert!(empty.matches_price(None));
        assert_eq!(empty.summary(), "全部场次 · 票价不限");
    }
}
