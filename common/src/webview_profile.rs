//! B站 Android 客户端内嵌 WebView 设备画像与动态版本获取模块。
//!
//! 设计目标：
//! 1. 通过官方接口 `https://app.bilibili.com/x/v2/version?mobi_app=android` 拉取最新正式版版本号与 build 号，
//!    结合内存 `OnceCell` + 本地 `cache/bili_app_versions.json`（12 小时 TTL）+ 静态兜底，保证零阻塞启动与离线可用；
//! 2. 内置 90 款 2024–2026 国内主流国行安卓机型的工信部入网型号（`Build.MODEL`）及真实 CSS 逻辑视口分辨率与 DPR；
//! 3. 基于 `(账号标识, 本机 machine_id)` 进行确定性哈希派生：
//!    - 同一台电脑上的同一个账号每次重启保持固定机型、固定屏幕参数与固定 Canvas/WebGL 指纹（防止频繁换机异常）；
//!    - 不同用户、不同账号之间自动分散到不同国行机型、WebView 内核版本与近期 BiliApp 版本，彻底避免全网静态撞库。

use std::collections::HashSet;
use std::path::Path;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use tokio::sync::OnceCell;

pub const BILI_ANDROID_VERSION_API: &str =
    "https://app.bilibili.com/x/v2/version?mobi_app=android";
pub const BILI_APP_PACKAGE_NAME: &str = "tv.danmaku.bili";

const VERSION_CACHE_PATH: &str = "cache/bili_app_versions.json";
const VERSION_CACHE_TTL_SECS: u64 = 12 * 3600;
const VERSION_FETCH_TIMEOUT: Duration = Duration::from_millis(3500);
const MAX_RECENT_VERSIONS: usize = 4;

/// 离线或接口超时情况下的近期 Android 正式版兜底列表（按新到旧排列）
const FALLBACK_APP_VERSIONS: &[(&str, u64)] = &[
    ("9.24.0", 9240300),
    ("9.23.0", 9230300),
    ("9.22.0", 9220300),
    ("9.21.0", 9210300),
];

/// Android System WebView 常见现代 Chromium 内核四段版本号（WebView `; wv` 默认不启用 UA Reduction）
const WEBVIEW_CHROME_VERSIONS: &[&str] = &[
    "133.0.6943.137",
    "134.0.6998.135",
    "135.0.7049.111",
    "136.0.7103.125",
    "137.0.7151.115",
    "138.0.7204.157",
    "139.0.7258.143",
    "140.0.7312.108",
    "141.0.7367.89",
    "142.0.7420.112",
];

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BiliAppVersion {
    pub version: String,
    pub build: u64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct CachedVersionList {
    fetched_at_sec: u64,
    versions: Vec<BiliAppVersion>,
}

/// 国行安卓手机硬件与 CSS 逻辑视口规格
#[derive(Clone, Copy, Debug)]
pub struct PhoneModelSpec {
    pub brand: &'static str,
    pub marketing_name: &'static str,
    /// 工信部入网型号 / Android `ro.product.model`
    pub model: &'static str,
    /// Android 大版本号（"14" / "15" / "16"）
    pub android_version: &'static str,
    /// Android Build Tag
    pub build_id: &'static str,
    /// CSS 逻辑视口宽度（`window.screen.width` / `window.innerWidth`）
    pub viewport_width: u32,
    /// CSS 逻辑屏幕高度（`window.screen.height`）
    pub viewport_height: u32,
    /// `window.devicePixelRatio * 100`（例如 300 表示 3.0，350 表示 3.5）
    pub dpr_x100: u32,
    /// 状态栏 / 挖孔高度（dp）
    pub notch_height: u32,
}

/// 90 款 2024–2026 中国大陆主流国行手机入网型号池
pub const CN_PHONE_MODELS: &[PhoneModelSpec] = &[
    // ==================== 小米 (Xiaomi 国行) ====================
    PhoneModelSpec { brand: "Xiaomi", marketing_name: "Xiaomi 17 Ultra", model: "2512BPNDAC", android_version: "16", build_id: "BP3A.250905.014", viewport_width: 412, viewport_height: 915, dpr_x100: 350, notch_height: 36 },
    PhoneModelSpec { brand: "Xiaomi", marketing_name: "Xiaomi 17 Ultra Sat", model: "25128PNA1C", android_version: "16", build_id: "BP3A.250905.014", viewport_width: 412, viewport_height: 915, dpr_x100: 350, notch_height: 36 },
    PhoneModelSpec { brand: "Xiaomi", marketing_name: "Xiaomi 17", model: "25098PN5AC", android_version: "16", build_id: "BP2A.250605.031.A2", viewport_width: 393, viewport_height: 873, dpr_x100: 300, notch_height: 34 },
    PhoneModelSpec { brand: "Xiaomi", marketing_name: "Xiaomi 17 Pro", model: "2509FPN0BC", android_version: "16", build_id: "BP2A.250605.031.A2", viewport_width: 412, viewport_height: 915, dpr_x100: 350, notch_height: 36 },
    PhoneModelSpec { brand: "Xiaomi", marketing_name: "Xiaomi 17S", model: "25113PN0EC", android_version: "16", build_id: "BP3A.250905.014", viewport_width: 393, viewport_height: 873, dpr_x100: 300, notch_height: 34 },
    PhoneModelSpec { brand: "Xiaomi", marketing_name: "Xiaomi 15 Ultra Sat", model: "25010PN30C", android_version: "15", build_id: "AQ3A.240912.001", viewport_width: 412, viewport_height: 915, dpr_x100: 350, notch_height: 35 },
    PhoneModelSpec { brand: "Xiaomi", marketing_name: "Xiaomi 15 Ultra", model: "25019PNF3C", android_version: "15", build_id: "AQ3A.240912.001", viewport_width: 412, viewport_height: 915, dpr_x100: 350, notch_height: 35 },
    PhoneModelSpec { brand: "Xiaomi", marketing_name: "Xiaomi 15", model: "24129PN74C", android_version: "15", build_id: "AQ3A.240829.003", viewport_width: 393, viewport_height: 873, dpr_x100: 300, notch_height: 33 },
    PhoneModelSpec { brand: "Xiaomi", marketing_name: "Xiaomi 15 Pro", model: "24101PNB7C", android_version: "15", build_id: "AQ3A.240829.003", viewport_width: 412, viewport_height: 915, dpr_x100: 350, notch_height: 35 },
    PhoneModelSpec { brand: "Xiaomi", marketing_name: "Xiaomi 15 Pro Ti", model: "2410DPN6CC", android_version: "15", build_id: "AQ3A.240829.003", viewport_width: 412, viewport_height: 915, dpr_x100: 350, notch_height: 35 },
    PhoneModelSpec { brand: "Xiaomi", marketing_name: "Xiaomi 14 Ultra", model: "24030PN60C", android_version: "15", build_id: "AP3A.240905.015.A2", viewport_width: 412, viewport_height: 915, dpr_x100: 350, notch_height: 34 },
    PhoneModelSpec { brand: "Xiaomi", marketing_name: "Xiaomi 14", model: "23127PN0CC", android_version: "15", build_id: "AP3A.240905.015.A2", viewport_width: 393, viewport_height: 873, dpr_x100: 300, notch_height: 32 },
    PhoneModelSpec { brand: "Xiaomi", marketing_name: "Xiaomi 14 Pro", model: "23116PN5BC", android_version: "15", build_id: "AP3A.240905.015.A2", viewport_width: 412, viewport_height: 915, dpr_x100: 350, notch_height: 34 },
    PhoneModelSpec { brand: "Xiaomi", marketing_name: "Xiaomi Civi 4 Pro", model: "24053PY09C", android_version: "15", build_id: "AP3A.240905.015.A2", viewport_width: 393, viewport_height: 876, dpr_x100: 300, notch_height: 33 },

    // ==================== REDMI (红米 国行) ====================
    PhoneModelSpec { brand: "REDMI", marketing_name: "REDMI K90 Ultra", model: "2604FRK1EC", android_version: "16", build_id: "BP3A.250905.014", viewport_width: 407, viewport_height: 904, dpr_x100: 300, notch_height: 35 },
    PhoneModelSpec { brand: "REDMI", marketing_name: "REDMI K90", model: "2510DRK44C", android_version: "16", build_id: "BP2A.250605.031.A2", viewport_width: 412, viewport_height: 915, dpr_x100: 350, notch_height: 35 },
    PhoneModelSpec { brand: "REDMI", marketing_name: "REDMI K90 Pro", model: "25102RKBEC", android_version: "16", build_id: "BP2A.250605.031.A2", viewport_width: 412, viewport_height: 915, dpr_x100: 350, notch_height: 35 },
    PhoneModelSpec { brand: "REDMI", marketing_name: "REDMI K80 Ultra", model: "25060RK16C", android_version: "15", build_id: "AQ3A.250107.002", viewport_width: 407, viewport_height: 904, dpr_x100: 300, notch_height: 34 },
    PhoneModelSpec { brand: "REDMI", marketing_name: "REDMI K80", model: "24117RK2CC", android_version: "15", build_id: "AQ3A.240829.003", viewport_width: 412, viewport_height: 915, dpr_x100: 350, notch_height: 34 },
    PhoneModelSpec { brand: "REDMI", marketing_name: "REDMI K80 Variant", model: "24122RKC7C", android_version: "15", build_id: "AQ3A.240829.003", viewport_width: 412, viewport_height: 915, dpr_x100: 350, notch_height: 34 },
    PhoneModelSpec { brand: "REDMI", marketing_name: "REDMI K80 Pro", model: "24127RK2CC", android_version: "15", build_id: "AQ3A.240829.003", viewport_width: 412, viewport_height: 915, dpr_x100: 350, notch_height: 34 },
    PhoneModelSpec { brand: "REDMI", marketing_name: "REDMI Turbo 4 Pro", model: "25053RT47C", android_version: "15", build_id: "AQ3A.250107.002", viewport_width: 407, viewport_height: 904, dpr_x100: 300, notch_height: 34 },
    PhoneModelSpec { brand: "REDMI", marketing_name: "REDMI Turbo 4", model: "24129RT7CC", android_version: "15", build_id: "AQ3A.240912.001", viewport_width: 393, viewport_height: 873, dpr_x100: 300, notch_height: 33 },
    PhoneModelSpec { brand: "REDMI", marketing_name: "Redmi K70 Ultra", model: "2407FRK8EC", android_version: "15", build_id: "AP3A.240905.015.A2", viewport_width: 393, viewport_height: 873, dpr_x100: 300, notch_height: 32 },
    PhoneModelSpec { brand: "REDMI", marketing_name: "Redmi K70", model: "2311DRK48C", android_version: "15", build_id: "AP3A.240905.015.A2", viewport_width: 412, viewport_height: 915, dpr_x100: 350, notch_height: 32 },
    PhoneModelSpec { brand: "REDMI", marketing_name: "Redmi K70 Pro", model: "23113RKC6C", android_version: "15", build_id: "AP3A.240905.015.A2", viewport_width: 412, viewport_height: 915, dpr_x100: 350, notch_height: 32 },
    PhoneModelSpec { brand: "REDMI", marketing_name: "Redmi Note 14 Pro+", model: "24090RA29C", android_version: "14", build_id: "UP1A.231005.007", viewport_width: 393, viewport_height: 873, dpr_x100: 300, notch_height: 30 },
    PhoneModelSpec { brand: "REDMI", marketing_name: "Redmi Note 14 Pro", model: "24094RAD4C", android_version: "14", build_id: "UP1A.231005.007", viewport_width: 393, viewport_height: 873, dpr_x100: 300, notch_height: 30 },

    // ==================== vivo (国行) ====================
    PhoneModelSpec { brand: "vivo", marketing_name: "vivo X300 Ultra", model: "V2548A", android_version: "16", build_id: "BP3A.250905.014", viewport_width: 412, viewport_height: 915, dpr_x100: 350, notch_height: 36 },
    PhoneModelSpec { brand: "vivo", marketing_name: "vivo X300 Ultra Sat", model: "V2547DA", android_version: "16", build_id: "BP3A.250905.014", viewport_width: 412, viewport_height: 915, dpr_x100: 350, notch_height: 36 },
    PhoneModelSpec { brand: "vivo", marketing_name: "vivo X300", model: "V2502A", android_version: "16", build_id: "BP2A.250605.031.A2", viewport_width: 393, viewport_height: 876, dpr_x100: 300, notch_height: 34 },
    PhoneModelSpec { brand: "vivo", marketing_name: "vivo X300 Pro", model: "V2502DA", android_version: "16", build_id: "BP2A.250605.031.A2", viewport_width: 412, viewport_height: 916, dpr_x100: 300, notch_height: 35 },
    PhoneModelSpec { brand: "vivo", marketing_name: "vivo X200 Ultra", model: "V2454A", android_version: "15", build_id: "AP3A.240905.015.A2", viewport_width: 412, viewport_height: 915, dpr_x100: 350, notch_height: 35 },
    PhoneModelSpec { brand: "vivo", marketing_name: "vivo X200 Ultra Sat", model: "V2454DA", android_version: "15", build_id: "AP3A.240905.015.A2", viewport_width: 412, viewport_height: 915, dpr_x100: 350, notch_height: 35 },
    PhoneModelSpec { brand: "vivo", marketing_name: "vivo X200s", model: "V2458A", android_version: "15", build_id: "AP3A.240905.015.A2", viewport_width: 393, viewport_height: 876, dpr_x100: 300, notch_height: 34 },
    PhoneModelSpec { brand: "vivo", marketing_name: "vivo X200", model: "V2415A", android_version: "15", build_id: "AP3A.240905.015.A2", viewport_width: 393, viewport_height: 876, dpr_x100: 300, notch_height: 34 },
    PhoneModelSpec { brand: "vivo", marketing_name: "vivo X200 Pro", model: "V2405A", android_version: "15", build_id: "AP3A.240905.015.A2", viewport_width: 412, viewport_height: 916, dpr_x100: 300, notch_height: 35 },
    PhoneModelSpec { brand: "vivo", marketing_name: "vivo X200 Pro Sat", model: "V2405DA", android_version: "15", build_id: "AP3A.240905.015.A2", viewport_width: 412, viewport_height: 916, dpr_x100: 300, notch_height: 35 },
    PhoneModelSpec { brand: "vivo", marketing_name: "vivo X200 Pro mini", model: "V2419A", android_version: "15", build_id: "AP3A.240905.015.A2", viewport_width: 384, viewport_height: 854, dpr_x100: 300, notch_height: 32 },
    PhoneModelSpec { brand: "vivo", marketing_name: "vivo S30", model: "V2464A", android_version: "15", build_id: "AP3A.240905.015.A2", viewport_width: 393, viewport_height: 876, dpr_x100: 300, notch_height: 32 },
    PhoneModelSpec { brand: "vivo", marketing_name: "vivo X100s", model: "V2359A", android_version: "15", build_id: "AP3A.240905.015.A2", viewport_width: 393, viewport_height: 876, dpr_x100: 300, notch_height: 32 },
    PhoneModelSpec { brand: "vivo", marketing_name: "vivo S20 Pro", model: "V2430A", android_version: "15", build_id: "AP3A.240905.015.A2", viewport_width: 393, viewport_height: 876, dpr_x100: 300, notch_height: 32 },

    // ==================== iQOO (国行) ====================
    PhoneModelSpec { brand: "iQOO", marketing_name: "iQOO 13", model: "V2408A", android_version: "15", build_id: "AP3A.240905.015.A2", viewport_width: 412, viewport_height: 915, dpr_x100: 350, notch_height: 34 },
    PhoneModelSpec { brand: "iQOO", marketing_name: "iQOO Neo10", model: "V2425A", android_version: "15", build_id: "AP3A.240905.015.A2", viewport_width: 393, viewport_height: 876, dpr_x100: 300, notch_height: 33 },
    PhoneModelSpec { brand: "iQOO", marketing_name: "iQOO Neo10 Pro", model: "V2426A", android_version: "15", build_id: "AP3A.240905.015.A2", viewport_width: 393, viewport_height: 876, dpr_x100: 300, notch_height: 33 },
    PhoneModelSpec { brand: "iQOO", marketing_name: "iQOO Z10 Turbo", model: "V2452A", android_version: "15", build_id: "AP3A.240905.015.A2", viewport_width: 393, viewport_height: 876, dpr_x100: 300, notch_height: 32 },
    PhoneModelSpec { brand: "iQOO", marketing_name: "iQOO Z10 Turbo Pro", model: "V2453A", android_version: "15", build_id: "AP3A.240905.015.A2", viewport_width: 393, viewport_height: 876, dpr_x100: 300, notch_height: 32 },
    PhoneModelSpec { brand: "iQOO", marketing_name: "iQOO Z9 Turbo+", model: "V2417A", android_version: "15", build_id: "AP3A.240905.015.A2", viewport_width: 393, viewport_height: 876, dpr_x100: 300, notch_height: 32 },
    PhoneModelSpec { brand: "iQOO", marketing_name: "iQOO 12", model: "V2307A", android_version: "15", build_id: "AP3A.240905.015.A2", viewport_width: 393, viewport_height: 876, dpr_x100: 300, notch_height: 32 },
    PhoneModelSpec { brand: "iQOO", marketing_name: "iQOO 12 Pro", model: "V2329A", android_version: "15", build_id: "AP3A.240905.015.A2", viewport_width: 412, viewport_height: 915, dpr_x100: 350, notch_height: 33 },

    // ==================== OPPO (国行) ====================
    PhoneModelSpec { brand: "OPPO", marketing_name: "OPPO Find X9 Ultra", model: "PMA110", android_version: "16", build_id: "BP3A.250905.014", viewport_width: 412, viewport_height: 915, dpr_x100: 350, notch_height: 36 },
    PhoneModelSpec { brand: "OPPO", marketing_name: "OPPO Find X9", model: "PLJ110", android_version: "16", build_id: "BP2A.250605.031.A2", viewport_width: 393, viewport_height: 876, dpr_x100: 300, notch_height: 34 },
    PhoneModelSpec { brand: "OPPO", marketing_name: "OPPO Find X9 Pro", model: "PLG110", android_version: "16", build_id: "BP2A.250605.031.A2", viewport_width: 412, viewport_height: 916, dpr_x100: 300, notch_height: 35 },
    PhoneModelSpec { brand: "OPPO", marketing_name: "OPPO Find X9 Pro Sat", model: "PLG120", android_version: "16", build_id: "BP2A.250605.031.A2", viewport_width: 412, viewport_height: 916, dpr_x100: 300, notch_height: 35 },
    PhoneModelSpec { brand: "OPPO", marketing_name: "OPPO Find X8 Ultra", model: "PKJ110", android_version: "15", build_id: "AP3A.240617.008", viewport_width: 412, viewport_height: 915, dpr_x100: 350, notch_height: 35 },
    PhoneModelSpec { brand: "OPPO", marketing_name: "OPPO Find X8 Ultra Sat", model: "PKU110", android_version: "15", build_id: "AP3A.240617.008", viewport_width: 412, viewport_height: 915, dpr_x100: 350, notch_height: 35 },
    PhoneModelSpec { brand: "OPPO", marketing_name: "OPPO Find X8s", model: "PKT110", android_version: "15", build_id: "AP3A.240617.008", viewport_width: 384, viewport_height: 854, dpr_x100: 300, notch_height: 33 },
    PhoneModelSpec { brand: "OPPO", marketing_name: "OPPO Find X8s+", model: "PLB110", android_version: "15", build_id: "AP3A.240617.008", viewport_width: 393, viewport_height: 876, dpr_x100: 300, notch_height: 34 },
    PhoneModelSpec { brand: "OPPO", marketing_name: "OPPO Find X8", model: "PKB110", android_version: "15", build_id: "AP3A.240617.008", viewport_width: 393, viewport_height: 876, dpr_x100: 300, notch_height: 34 },
    PhoneModelSpec { brand: "OPPO", marketing_name: "OPPO Find X8 Pro", model: "PKC110", android_version: "15", build_id: "AP3A.240617.008", viewport_width: 412, viewport_height: 916, dpr_x100: 300, notch_height: 35 },
    PhoneModelSpec { brand: "OPPO", marketing_name: "OPPO Reno14", model: "PLA110", android_version: "15", build_id: "AP3A.240617.008", viewport_width: 393, viewport_height: 876, dpr_x100: 300, notch_height: 33 },
    PhoneModelSpec { brand: "OPPO", marketing_name: "OPPO Reno13", model: "PKM110", android_version: "15", build_id: "AP3A.240617.008", viewport_width: 393, viewport_height: 876, dpr_x100: 300, notch_height: 33 },
    PhoneModelSpec { brand: "OPPO", marketing_name: "OPPO Reno13 Pro", model: "PKK110", android_version: "15", build_id: "AP3A.240617.008", viewport_width: 412, viewport_height: 916, dpr_x100: 300, notch_height: 34 },
    PhoneModelSpec { brand: "OPPO", marketing_name: "OPPO Find X7", model: "PHZ110", android_version: "15", build_id: "AP3A.240617.008", viewport_width: 412, viewport_height: 916, dpr_x100: 300, notch_height: 34 },

    // ==================== 一加 & 真我 (OnePlus & realme 国行) ====================
    PhoneModelSpec { brand: "OnePlus", marketing_name: "OnePlus 15", model: "PLK110", android_version: "16", build_id: "BP2A.250605.031.A2", viewport_width: 412, viewport_height: 915, dpr_x100: 350, notch_height: 36 },
    PhoneModelSpec { brand: "OnePlus", marketing_name: "OnePlus 15T", model: "PLZ110", android_version: "16", build_id: "BP3A.250905.014", viewport_width: 384, viewport_height: 854, dpr_x100: 300, notch_height: 33 },
    PhoneModelSpec { brand: "OnePlus", marketing_name: "OnePlus 13", model: "PJZ110", android_version: "15", build_id: "AP3A.240617.008", viewport_width: 412, viewport_height: 915, dpr_x100: 350, notch_height: 35 },
    PhoneModelSpec { brand: "OnePlus", marketing_name: "OnePlus 13T", model: "PKX110", android_version: "15", build_id: "AP3A.240617.008", viewport_width: 384, viewport_height: 854, dpr_x100: 300, notch_height: 33 },
    PhoneModelSpec { brand: "OnePlus", marketing_name: "OnePlus Ace 5 Ultra", model: "PLC110", android_version: "15", build_id: "AP3A.240617.008", viewport_width: 412, viewport_height: 916, dpr_x100: 300, notch_height: 34 },
    PhoneModelSpec { brand: "OnePlus", marketing_name: "OnePlus Ace 5", model: "PKG110", android_version: "15", build_id: "AP3A.240617.008", viewport_width: 412, viewport_height: 916, dpr_x100: 300, notch_height: 34 },
    PhoneModelSpec { brand: "OnePlus", marketing_name: "OnePlus Ace 5 Pro", model: "PKR110", android_version: "15", build_id: "AP3A.240617.008", viewport_width: 412, viewport_height: 916, dpr_x100: 300, notch_height: 34 },
    PhoneModelSpec { brand: "OnePlus", marketing_name: "OnePlus 12", model: "PJD110", android_version: "15", build_id: "AP3A.240617.008", viewport_width: 412, viewport_height: 915, dpr_x100: 350, notch_height: 34 },
    PhoneModelSpec { brand: "OnePlus", marketing_name: "OnePlus Ace 3 Pro", model: "PJX110", android_version: "15", build_id: "AP3A.240617.008", viewport_width: 412, viewport_height: 916, dpr_x100: 300, notch_height: 34 },
    PhoneModelSpec { brand: "realme", marketing_name: "realme GT7 Pro", model: "RMX5010", android_version: "15", build_id: "AP3A.240617.008", viewport_width: 412, viewport_height: 916, dpr_x100: 300, notch_height: 34 },
    PhoneModelSpec { brand: "realme", marketing_name: "realme GT7 Speed", model: "RMX5090", android_version: "15", build_id: "AP3A.240617.008", viewport_width: 412, viewport_height: 916, dpr_x100: 300, notch_height: 34 },
    PhoneModelSpec { brand: "realme", marketing_name: "realme Neo7", model: "RMX5060", android_version: "15", build_id: "AP3A.240617.008", viewport_width: 412, viewport_height: 916, dpr_x100: 300, notch_height: 33 },
    PhoneModelSpec { brand: "realme", marketing_name: "realme GT Neo6", model: "RMX3852", android_version: "14", build_id: "UKQ1.230924.001", viewport_width: 412, viewport_height: 916, dpr_x100: 300, notch_height: 32 },

    // ==================== 荣耀 & 三星国行 (Honor & Samsung China) ====================
    PhoneModelSpec { brand: "Honor", marketing_name: "Honor Magic8", model: "BKQ-AN00", android_version: "16", build_id: "BP2A.250605.031.A2", viewport_width: 412, viewport_height: 915, dpr_x100: 300, notch_height: 35 },
    PhoneModelSpec { brand: "Honor", marketing_name: "Honor Magic8 Pro", model: "BKQ-AN80", android_version: "16", build_id: "BP2A.250605.031.A2", viewport_width: 412, viewport_height: 916, dpr_x100: 300, notch_height: 36 },
    PhoneModelSpec { brand: "Honor", marketing_name: "Honor Magic8 Ultra", model: "BKQ-AN20", android_version: "16", build_id: "BP3A.250905.014", viewport_width: 412, viewport_height: 916, dpr_x100: 300, notch_height: 36 },
    PhoneModelSpec { brand: "Honor", marketing_name: "Honor Magic7", model: "PTP-AN00", android_version: "15", build_id: "AP3A.240905.015.A2", viewport_width: 412, viewport_height: 915, dpr_x100: 300, notch_height: 35 },
    PhoneModelSpec { brand: "Honor", marketing_name: "Honor Magic7 Pro", model: "PTP-AN10", android_version: "15", build_id: "AP3A.240905.015.A2", viewport_width: 412, viewport_height: 916, dpr_x100: 300, notch_height: 36 },
    PhoneModelSpec { brand: "Honor", marketing_name: "Honor Magic7 Pro Sat", model: "PTP-AN20", android_version: "15", build_id: "AP3A.240905.015.A2", viewport_width: 412, viewport_height: 916, dpr_x100: 300, notch_height: 36 },
    PhoneModelSpec { brand: "Honor", marketing_name: "Honor 400", model: "DNN-AN00", android_version: "15", build_id: "AP3A.240905.015.A2", viewport_width: 393, viewport_height: 873, dpr_x100: 300, notch_height: 33 },
    PhoneModelSpec { brand: "Honor", marketing_name: "Honor 400 Pro", model: "DNP-AN00", android_version: "15", build_id: "AP3A.240905.015.A2", viewport_width: 412, viewport_height: 915, dpr_x100: 300, notch_height: 34 },
    PhoneModelSpec { brand: "Honor", marketing_name: "Honor GT", model: "AMG-AN00", android_version: "15", build_id: "AP3A.240905.015.A2", viewport_width: 393, viewport_height: 873, dpr_x100: 300, notch_height: 33 },
    PhoneModelSpec { brand: "Honor", marketing_name: "Honor 300 Pro", model: "AMP-AN00", android_version: "15", build_id: "AP3A.240905.015.A2", viewport_width: 412, viewport_height: 915, dpr_x100: 300, notch_height: 34 },
    PhoneModelSpec { brand: "Honor", marketing_name: "Honor 200 Pro", model: "ELP-AN00", android_version: "14", build_id: "UP1A.231005.007", viewport_width: 412, viewport_height: 915, dpr_x100: 300, notch_height: 33 },
    PhoneModelSpec { brand: "Honor", marketing_name: "Honor Magic6", model: "BVL-AN00", android_version: "15", build_id: "AP3A.240905.015.A2", viewport_width: 412, viewport_height: 915, dpr_x100: 300, notch_height: 34 },
    PhoneModelSpec { brand: "Honor", marketing_name: "Honor Magic6 Pro", model: "BVL-AN16", android_version: "15", build_id: "AP3A.240905.015.A2", viewport_width: 412, viewport_height: 916, dpr_x100: 300, notch_height: 35 },
    PhoneModelSpec { brand: "Samsung", marketing_name: "Galaxy S25 Ultra CN", model: "SM-S9380", android_version: "15", build_id: "AP3A.240905.015.A2", viewport_width: 412, viewport_height: 891, dpr_x100: 350, notch_height: 32 },
    PhoneModelSpec { brand: "Samsung", marketing_name: "Galaxy S25+ CN", model: "SM-S9360", android_version: "15", build_id: "AP3A.240905.015.A2", viewport_width: 384, viewport_height: 832, dpr_x100: 375, notch_height: 30 },
    PhoneModelSpec { brand: "Samsung", marketing_name: "Galaxy S25 CN", model: "SM-S9310", android_version: "15", build_id: "AP3A.240905.015.A2", viewport_width: 360, viewport_height: 780, dpr_x100: 300, notch_height: 28 },
    PhoneModelSpec { brand: "Samsung", marketing_name: "Galaxy S24 Ultra CN", model: "SM-S9280", android_version: "15", build_id: "AP3A.240905.015.A2", viewport_width: 412, viewport_height: 891, dpr_x100: 350, notch_height: 32 },
];

/// 单账号绑定的完整 BiliApp Android WebView 设备画像
#[derive(Clone, Debug)]
pub struct WebViewDeviceProfile {
    pub brand: &'static str,
    pub marketing_name: &'static str,
    pub model: &'static str,
    pub android_version: &'static str,
    pub build_id: &'static str,
    pub chrome_version: &'static str,
    pub app_version: String,
    pub app_build: u64,
    /// `window.screen.width` / `window.innerWidth`（CSS 逻辑像素）
    pub viewport_width: u32,
    /// `window.screen.height`（CSS 逻辑像素）
    pub viewport_height: u32,
    /// `window.innerHeight`（扣除系统状态栏与导航栏后的 WebView 可视区逻辑高度）
    pub inner_height: u32,
    pub device_pixel_ratio: f64,
    pub notch_height: u32,
    /// 标准 BiliApp 内嵌 Android WebView User-Agent
    pub user_agent: String,
    /// Cookie `screenInfo`（格式：`<width>*<height>*24`）
    pub screen_info: String,
    /// 稳定派生的 32 位十六进制 Canvas 指纹
    pub canvas_fp: String,
    /// 稳定派生的 32 位十六进制 WebGL 指纹
    pub webgl_fp: String,
}

impl WebViewDeviceProfile {
    /// 根据账号标识（如 `DedeUserID` 或 UID）与本机盐值确定性构造设备画像
    pub fn for_account(
        account_seed: &str,
        machine_salt: &str,
        versions: &[BiliAppVersion],
    ) -> Self {
        let normalized_seed = {
            let trimmed = account_seed.trim();
            if trimmed.is_empty() {
                "default"
            } else {
                trimmed
            }
        };
        let digest = sha256_bytes(&format!(
            "biliticket-wv-profile-v1:{}:{}",
            machine_salt.trim(),
            normalized_seed
        ));

        let model_idx = (u64_from_slice(&digest[0..8]) as usize) % CN_PHONE_MODELS.len();
        let chrome_idx =
            (u64_from_slice(&digest[8..16]) as usize) % WEBVIEW_CHROME_VERSIONS.len();
        let nav_bar_extra = 40 + ((digest[16] as u32) % 13); // 40..=52 dp

        let available_versions = if versions.is_empty() {
            fallback_bili_app_versions()
        } else {
            versions.to_vec()
        };
        let app_ver = pick_weighted_version(&available_versions, digest[17]);

        let spec = &CN_PHONE_MODELS[model_idx];
        let chrome_version = WEBVIEW_CHROME_VERSIONS[chrome_idx];
        let inset = (spec.notch_height + nav_bar_extra).min(spec.viewport_height / 4);
        let inner_height = spec.viewport_height.saturating_sub(inset).max(640);
        let device_pixel_ratio = (spec.dpr_x100 as f64) / 100.0;

        let user_agent = format!(
            "Mozilla/5.0 (Linux; Android {android}; {model} Build/{build_id}; wv) AppleWebKit/537.36 (KHTML, like Gecko) Version/4.0 Chrome/{chrome} Mobile Safari/537.36 BiliApp/{app_build} mobi_app/android isNotchWindow/1 NotchHeight={notch} mallVersion/{app_build} mVersion/312 disable_rcmd/0 magent/BILI_H5_ANDROID_{android}_{app_ver}_{app_build}",
            android = spec.android_version,
            model = spec.model,
            build_id = spec.build_id,
            chrome = chrome_version,
            app_build = app_ver.build,
            notch = spec.notch_height,
            app_ver = app_ver.version,
        );
        let screen_info = format!("{}*{}*24", spec.viewport_width, spec.viewport_height);

        let canvas_fp = hex_32_from_tag("canvas-v1", machine_salt, normalized_seed);
        let webgl_fp = hex_32_from_tag("webgl-v1", machine_salt, normalized_seed);

        Self {
            brand: spec.brand,
            marketing_name: spec.marketing_name,
            model: spec.model,
            android_version: spec.android_version,
            build_id: spec.build_id,
            chrome_version,
            app_version: app_ver.version,
            app_build: app_ver.build,
            viewport_width: spec.viewport_width,
            viewport_height: spec.viewport_height,
            inner_height,
            device_pixel_ratio,
            notch_height: spec.notch_height,
            user_agent,
            screen_info,
            canvas_fp,
            webgl_fp,
        }
    }

    /// 使用本机 `machine_id` 为默认（未登录态）生成稳定的 WebView 画像
    pub fn default_for_current_machine() -> Self {
        let salt = crate::machine_id::get_machine_id_ob();
        let versions = cached_or_fallback_bili_app_versions();
        Self::for_account("default", &salt, &versions)
    }

    /// 使用当前生效的 User-Agent（默认画像 UA 或用户手动开启的自定义 UA）计算匹配的 `feSign`
    pub fn compute_fe_sign_for_ua(&self, active_ua: &str) -> String {
        let ua = if active_ua.trim().is_empty() {
            self.user_agent.as_str()
        } else {
            active_ua.trim()
        };
        crate::fe_sign::get_fe_sign_with_screen(
            ua,
            &self.screen_info,
            &self.canvas_fp,
            &self.webgl_fp,
        )
    }
}

/// 判断给定 User-Agent 是否属于 B站 Android App 内嵌 WebView 形态
/// （用于决定是否附加 `X-Requested-With: tv.danmaku.bili` 等 WebView 专属请求头）
pub fn is_bili_android_webview_ua(ua: &str) -> bool {
    let trimmed = ua.trim();
    trimmed.contains("BiliApp/")
        || trimmed.contains("; wv)")
        || trimmed.contains("mobi_app/android")
}

/// 构造会员购项目详情页在 App WebView 内的真实 URL（供 `Referer` 与 `prepare` 阶段 `CToken` 使用）
pub fn build_project_detail_webview_url(project_id: &str) -> String {
    let clean_id = project_id.trim();
    format!(
        "https://show.bilibili.com/platform/detail.html?id={}&msource=bilibiliapp",
        clean_id
    )
}

/// 构造会员购确认订单页在 App WebView 内的真实 URL（供 `confirmInfo`/`createV2` 阶段 `Referer` 与 `CToken` 使用）
pub fn build_confirm_order_webview_url(project_id: &str) -> String {
    let clean_id = project_id.trim();
    format!(
        "https://show.bilibili.com/platform/confirmOrder.html?id={}&msource=bilibiliapp",
        clean_id
    )
}

pub fn fallback_bili_app_versions() -> Vec<BiliAppVersion> {
    FALLBACK_APP_VERSIONS
        .iter()
        .map(|&(v, b)| BiliAppVersion {
            version: v.to_string(),
            build: b,
        })
        .collect()
}

fn is_safe_version_token(s: &str) -> bool {
    let trimmed = s.trim();
    !trimmed.is_empty()
        && trimmed.len() <= 24
        && trimmed.contains('.')
        && !trimmed.starts_with('.')
        && !trimmed.ends_with('.')
        && trimmed.chars().all(|c| c.is_ascii_digit() || c == '.')
}

/// 解析 `https://app.bilibili.com/x/v2/version?mobi_app=android` 返回的 JSON
pub fn parse_version_api_response(raw_json: &str) -> Result<Vec<BiliAppVersion>, String> {
    let val: Value =
        serde_json::from_str(raw_json).map_err(|e| format!("解析版本接口 JSON 失败: {}", e))?;

    let code = val.get("code").and_then(|v| v.as_i64()).unwrap_or(-1);
    if code != 0 {
        return Err(format!("版本接口返回非 0 状态码: {}", code));
    }

    let arr = val
        .get("data")
        .and_then(|v| v.as_array())
        .ok_or_else(|| "版本接口缺少 data 数组".to_string())?;

    let mut candidates: Vec<(i64, BiliAppVersion)> = Vec::new();
    for item in arr {
        let plat = item.get("plat").and_then(|v| v.as_i64()).unwrap_or(0);
        if plat != 0 {
            continue;
        }
        let Some(build) = item.get("build").and_then(|v| v.as_u64()) else {
            continue;
        };
        if build < 8_000_000 {
            continue;
        }
        let Some(ver_raw) = item.get("version").and_then(|v| v.as_str()) else {
            continue;
        };
        let ver_trimmed = ver_raw.trim();
        if !is_safe_version_token(ver_trimmed) {
            continue;
        }
        let ptime = item.get("ptime").and_then(|v| v.as_i64()).unwrap_or(0);
        candidates.push((
            ptime,
            BiliAppVersion {
                version: ver_trimmed.to_string(),
                build,
            },
        ));
    }

    // 按发布时间戳与 build 号降序排列，去重后取前 MAX_RECENT_VERSIONS 个最新正式版本
    candidates.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| b.1.build.cmp(&a.1.build)));

    let mut seen_builds = HashSet::new();
    let mut out = Vec::with_capacity(MAX_RECENT_VERSIONS);
    for (_, ver) in candidates {
        if seen_builds.insert(ver.build) {
            out.push(ver);
            if out.len() >= MAX_RECENT_VERSIONS {
                break;
            }
        }
    }

    if out.is_empty() {
        return Err("版本接口未返回任何有效的 Android 版本记录".to_string());
    }

    Ok(out)
}

static RECENT_APP_VERSIONS_CELL: OnceCell<Vec<BiliAppVersion>> = OnceCell::const_new();

fn now_unix_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

fn load_disk_cached_versions(require_fresh: bool) -> Option<Vec<BiliAppVersion>> {
    let content = std::fs::read_to_string(VERSION_CACHE_PATH).ok()?;
    let cached: CachedVersionList = serde_json::from_str(&content).ok()?;
    let valid: Vec<BiliAppVersion> = cached
        .versions
        .into_iter()
        .filter(|v| v.build >= 8_000_000 && is_safe_version_token(&v.version))
        .take(MAX_RECENT_VERSIONS)
        .collect();
    if valid.is_empty() {
        return None;
    }
    if require_fresh {
        let age = now_unix_secs().saturating_sub(cached.fetched_at_sec);
        if age > VERSION_CACHE_TTL_SECS {
            return None;
        }
    }
    Some(valid)
}

fn save_disk_cached_versions(versions: &[BiliAppVersion]) {
    let cache_path = Path::new(VERSION_CACHE_PATH);
    if let Some(parent) = cache_path.parent() {
        if std::fs::create_dir_all(parent).is_err() {
            return;
        }
    }
    let payload = CachedVersionList {
        fetched_at_sec: now_unix_secs(),
        versions: versions.to_vec(),
    };
    let Ok(json) = serde_json::to_string_pretty(&payload) else {
        return;
    };
    let tmp_path = cache_path.with_extension("json.tmp");
    if std::fs::write(&tmp_path, json).is_ok() {
        if std::fs::rename(&tmp_path, cache_path).is_err() {
            let _ = std::fs::remove_file(&tmp_path);
        }
    }
}

async fn fetch_remote_bili_app_versions() -> Result<Vec<BiliAppVersion>, String> {
    let client = reqwest::Client::builder()
        .user_agent("Mozilla/5.0 BiliDroid/9.24.0 (bbcallen@gmail.com)")
        .connect_timeout(Duration::from_secs(2))
        .timeout(VERSION_FETCH_TIMEOUT)
        .build()
        .map_err(|e| format!("构建版本检查客户端失败: {}", e))?;

    let resp = client
        .get(BILI_ANDROID_VERSION_API)
        .send()
        .await
        .map_err(|e| format!("请求 B站 Android 版本接口失败: {}", e))?;

    if !resp.status().is_success() {
        return Err(format!("B站 Android 版本接口返回 HTTP {}", resp.status()));
    }

    let text = resp
        .text()
        .await
        .map_err(|e| format!("读取 B站版本接口响应失败: {}", e))?;

    parse_version_api_response(&text)
}

/// 异步获取近期最新 B站 Android 客户端版本列表（进程内仅拉取一次，带 12h 本地缓存与离线兜底）
pub async fn get_recent_bili_app_versions() -> Vec<BiliAppVersion> {
    RECENT_APP_VERSIONS_CELL
        .get_or_init(|| async {
            if let Some(fresh) = load_disk_cached_versions(true) {
                log::debug!(
                    "使用本地缓存的 B站 Android 最新版本: {} ({})",
                    fresh[0].version,
                    fresh[0].build
                );
                return fresh;
            }

            match fetch_remote_bili_app_versions().await {
                Ok(remote) => {
                    log::info!(
                        "已同步 B站 Android 最新客户端版本: {} (build {})",
                        remote[0].version,
                        remote[0].build
                    );
                    save_disk_cached_versions(&remote);
                    remote
                }
                Err(err) => {
                    if let Some(stale) = load_disk_cached_versions(false) {
                        log::warn!(
                            "拉取 B站版本接口失败 ({})，回退使用历史本地缓存版本 {} ({})",
                            err,
                            stale[0].version,
                            stale[0].build
                        );
                        stale
                    } else {
                        let fb = fallback_bili_app_versions();
                        log::warn!(
                            "拉取 B站版本接口失败 ({})，回退使用内置版本 {} ({})",
                            err,
                            fb[0].version,
                            fb[0].build
                        );
                        fb
                    }
                }
            }
        })
        .await
        .clone()
}

/// 同步无阻塞获取近期 B站 Android 客户端版本列表（内存 -> 本地缓存 -> 内置兜底，绝不阻塞 UI 线程）
pub fn cached_or_fallback_bili_app_versions() -> Vec<BiliAppVersion> {
    if let Some(in_mem) = RECENT_APP_VERSIONS_CELL.get() {
        return in_mem.clone();
    }
    load_disk_cached_versions(false).unwrap_or_else(fallback_bili_app_versions)
}

fn pick_weighted_version(versions: &[BiliAppVersion], selector_byte: u8) -> BiliAppVersion {
    // 真实自动更新分布：55% 最新版，25% 次新版，12% 前第2版，8% 前第3版
    let bucket = (selector_byte as u32) % 100;
    let preferred_idx = if bucket < 55 {
        0
    } else if bucket < 80 {
        1
    } else if bucket < 92 {
        2
    } else {
        3
    };
    versions[preferred_idx.min(versions.len() - 1)].clone()
}

fn sha256_bytes(input: &str) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update(input.as_bytes());
    let out = hasher.finalize();
    let mut buf = [0u8; 32];
    buf.copy_from_slice(&out);
    buf
}

fn u64_from_slice(bytes: &[u8]) -> u64 {
    let mut arr = [0u8; 8];
    arr.copy_from_slice(&bytes[..8]);
    u64::from_le_bytes(arr)
}

fn hex_32_from_tag(tag: &str, salt: &str, seed: &str) -> String {
    let digest = sha256_bytes(&format!("biliticket-{}:{}:{}", tag, salt.trim(), seed));
    hex::encode(&digest[..16])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cn_phone_models_catalog_has_unique_valid_models_and_viewports() {
        assert!(
            CN_PHONE_MODELS.len() >= 85,
            "expected rich CN phone catalog, got {}",
            CN_PHONE_MODELS.len()
        );

        let mut seen_models = HashSet::new();
        for spec in CN_PHONE_MODELS {
            assert!(!spec.model.is_empty());
            assert!(
                seen_models.insert(spec.model),
                "duplicate phone model code in catalog: {}",
                spec.model
            );
            assert!(
                (360..=430).contains(&spec.viewport_width),
                "unexpected mobile CSS width {} for {}",
                spec.viewport_width,
                spec.model
            );
            assert!(
                (760..=940).contains(&spec.viewport_height),
                "unexpected mobile CSS height {} for {}",
                spec.viewport_height,
                spec.model
            );
            assert!((250..=400).contains(&spec.dpr_x100));
            assert!(matches!(spec.android_version, "14" | "15" | "16"));
        }
    }

    #[test]
    fn parse_version_api_response_filters_sorts_and_sanitizes() {
        let sample = r#"{
            "code": 0,
            "message": "OK",
            "ttl": 1,
            "data": [
                {"plat": 1, "version": "9.99.0", "build": 9990000, "ptime": 1900000000},
                {"plat": 0, "version": "9.22.0", "build": 9220300, "ptime": 1796188938},
                {"plat": 0, "version": "9.24.0", "build": 9240300, "ptime": 1797402970},
                {"plat": 0, "version": "9.24.0", "build": 9240300, "ptime": 1797402970},
                {"plat": 0, "version": "9.23.0\r\ninjected", "build": 9230300, "ptime": 1796797359},
                {"plat": 0, "version": "2.4.2", "build": 0, "ptime": 1393862400}
            ]
        }"#;

        let parsed = parse_version_api_response(sample).expect("should parse valid versions");
        assert_eq!(parsed.len(), 2);
        assert_eq!(parsed[0].version, "9.24.0");
        assert_eq!(parsed[0].build, 9240300);
        assert_eq!(parsed[1].version, "9.22.0");
        assert_eq!(parsed[1].build, 9220300);
    }

    #[test]
    fn deterministic_profile_is_stable_per_account_and_distinct_across_accounts() {
        let versions = fallback_bili_app_versions();
        let p1_a = WebViewDeviceProfile::for_account("100001", "machine_alpha", &versions);
        let p1_b = WebViewDeviceProfile::for_account("100001", "machine_alpha", &versions);
        let p2 = WebViewDeviceProfile::for_account("100002", "machine_alpha", &versions);
        let p1_other_pc = WebViewDeviceProfile::for_account("100001", "machine_beta", &versions);

        // 同一电脑 + 同一账号必须完全稳定
        assert_eq!(p1_a.user_agent, p1_b.user_agent);
        assert_eq!(p1_a.screen_info, p1_b.screen_info);
        assert_eq!(p1_a.canvas_fp, p1_b.canvas_fp);
        assert_eq!(p1_a.webgl_fp, p1_b.webgl_fp);

        // 不同账号 / 不同机器派生不同指纹
        assert_ne!(p1_a.canvas_fp, p2.canvas_fp);
        assert_ne!(p1_a.canvas_fp, p1_other_pc.canvas_fp);

        // UA 必须符合合法 HTTP HeaderValue 且具备 WebView 与 BiliApp 核心标记
        assert!(reqwest::header::HeaderValue::from_str(&p1_a.user_agent).is_ok());
        assert!(is_bili_android_webview_ua(&p1_a.user_agent));
        assert!(p1_a.user_agent.contains("; wv)"));
        assert!(p1_a.user_agent.contains("BiliApp/"));
        assert!(p1_a.user_agent.contains("magent/BILI_H5_ANDROID_"));
        assert!(p1_a.inner_height < p1_a.viewport_height);

        // 桌面 PC UA 不会被误判为 Android WebView UA
        let pc_ua = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/134.0.0.0 Safari/537.36";
        assert!(!is_bili_android_webview_ua(pc_ua));
    }
}
