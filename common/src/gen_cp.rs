use std::collections::HashMap;
use std::time::{SystemTime, UNIX_EPOCH};

use base64;
use base64::engine::general_purpose::STANDARD;
use base64::Engine;
use rand::{thread_rng, Rng};

use crate::webview_profile::{
    build_confirm_order_webview_url, build_project_detail_webview_url, WebViewDeviceProfile,
};

pub struct EncodeData {
    pub ua: String,
    pub href: String,
    pub device_pixel_ratio: f64,
    pub scroll_x: i32,
    pub scroll_y: i32,
    pub inner_width: i32,
    pub inner_height: i32,
    pub outer_width: i32,
    pub outer_height: i32,
    pub screen_x: i32,
    pub screen_y: i32,
    pub screen_width: i32,
    pub screen_height: i32,
    pub avail_width: i32,
    pub avail_height: i32,
    pub history_length: i32,
}

impl EncodeData {
    /// 默认按移动端 WebView CSS 逻辑像素构造（避免桌面端 1600×800 与移动端触屏坐标冲突）
    pub fn new(ua: String, href: String) -> Self {
        let mut rng = thread_rng();
        let presets: [(i32, i32, i32, f64); 4] = [
            (393, 873, 801, 3.0),
            (412, 915, 841, 3.5),
            (393, 876, 804, 3.0),
            (384, 854, 784, 3.0),
        ];
        let (sw, sh, ih, dpr) = presets[rng.gen_range(0..presets.len())];
        EncodeData {
            ua,
            href,
            device_pixel_ratio: dpr,
            scroll_x: 0,
            scroll_y: 0,
            inner_width: sw,
            inner_height: ih,
            outer_width: sw,
            outer_height: ih,
            screen_x: 0,
            screen_y: 0,
            screen_width: sw,
            screen_height: sh,
            avail_width: sw,
            avail_height: sh,
            history_length: rng.gen_range(1..4),
        }
    }

    /// 由账号绑定的 `WebViewDeviceProfile` 同源派生，确保 `screenInfo`、`CToken` 与 `clickPosition` 尺寸完全一致
    pub fn from_webview_profile(
        profile: &WebViewDeviceProfile,
        ua: String,
        href: String,
        history_length: i32,
    ) -> Self {
        let sw = profile.viewport_width as i32;
        let sh = profile.viewport_height as i32;
        let ih = profile.inner_height as i32;
        EncodeData {
            ua,
            href,
            device_pixel_ratio: profile.device_pixel_ratio,
            scroll_x: 0,
            scroll_y: 0,
            inner_width: sw,
            inner_height: ih,
            outer_width: sw,
            outer_height: ih,
            screen_x: 0,
            screen_y: 0,
            screen_width: sw,
            screen_height: sh,
            avail_width: sw,
            avail_height: sh,
            history_length: history_length.max(1),
        }
    }

    pub fn encode(&self, index: usize) -> i32 {
        let now_ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis();
        let v = self.device_pixel_ratio * 10.0;

        let arr: [i32; 16] = [
            self.scroll_x,                        // 0
            self.scroll_y,                        // 1
            self.inner_width,                     // 2
            self.inner_height,                    // 3
            self.outer_width,                     // 4
            self.outer_height,                    // 5
            self.screen_x,                        // 6
            self.screen_y,                        // 7
            self.screen_width,                    // 8
            self.screen_height,                   // 9
            self.avail_width,                     // 10
            self.history_length,                  // 11
            self.ua.len() as i32,                 // 12
            self.href.len() as i32,               // 13
            if v == 0.0 { 10 } else { v as i32 }, // 14
            (now_ms % 256) as i32,                // 15
        ];

        (arr[index % 16] + arr[(3 * index) % 16] + 17 * index as i32) & 255
    }
}

// ============================================================
// CTokenField: 内部字段结构，存储 encode 后的各字段值
// ============================================================
#[derive(Clone)]
struct CTokenField {
    h: i32,      // encode(1)
    f: i32,      // 点击次数
    y: i32,      // encode(4)
    b: i32,      // 页面切换次数
    z: i32,      // encode(3)
    q: i32,      // encode(2)
    v: i32,      // openWindow / beforeunload 次数
    k: i32,      // encode(5)
    g: i32,      // 页面停留时间(秒)
    u: i32,      // 请求时间间隔(秒)
    w: i32,      // encode(6)
    j: i32,      // encode(7)
    x: i32,      // encode(8)
    dollar: i32, // encode(9)
    z_big: i32,  // encode(10)
    ee: i32,     // encode(11)
}

impl CTokenField {
    fn from_encode_data(ecdata: &EncodeData) -> Self {
        CTokenField {
            h: ecdata.encode(1),
            f: 0,
            y: ecdata.encode(4),
            b: 0,
            z: ecdata.encode(3),
            q: ecdata.encode(2),
            v: 0,
            k: ecdata.encode(5),
            g: 0,
            u: 0,
            w: ecdata.encode(6),
            j: ecdata.encode(7),
            x: ecdata.encode(8),
            dollar: ecdata.encode(9),
            z_big: ecdata.encode(10),
            ee: ecdata.encode(11),
        }
    }

    fn encode(&self) -> String {
        let mut buf = [0u8; 16];

        let mut field_map: HashMap<usize, (i32, usize)> = HashMap::new();
        field_map.insert(0, (self.h, 1));
        field_map.insert(1, (self.f, 1));
        field_map.insert(2, (self.q, 1));
        field_map.insert(3, (self.b, 1));
        field_map.insert(4, (self.z, 1));
        field_map.insert(5, (self.y, 1));
        field_map.insert(6, (self.v, 1));
        field_map.insert(7, (self.k, 1));
        field_map.insert(8, (self.g, 2));
        field_map.insert(10, (self.u, 2));
        field_map.insert(12, (self.w, 1));
        field_map.insert(13, (self.j, 1));
        field_map.insert(14, (self.x, 1));
        field_map.insert(15, (self.dollar, 1));

        let mut i: usize = 0;
        while i < 16 {
            if let Some(&(data, length)) = field_map.get(&i) {
                if length == 1 {
                    let val = if data > 255 { 255 } else { data };
                    buf[i] = val as u8;
                    i += 1;
                } else {
                    let val = if data > 65535 { 65535 } else { data };
                    buf[i] = ((val >> 8) & 0xFF) as u8;
                    buf[i + 1] = (val & 0xFF) as u8;
                    i += 2;
                }
            } else {
                let fallback = if self.z_big & 4 != 0 { self.q } else { self.ee };
                let val = if fallback > 255 { 255 } else { fallback };
                buf[i] = val as u8;
                i += 1;
            }
        }

        let mut result = [0u8; 32];
        for i in 0..16 {
            result[i * 2] = buf[i];
            result[i * 2 + 1] = 0x00;
        }

        STANDARD.encode(&result)
    }
}

pub struct CTokenGenerator {
    prepare_field: CTokenField,
    create_field: CTokenField,
    when_gen: SystemTime,
    last_submit: SystemTime,
    base_timer: i32,
}

impl CTokenGenerator {
    pub fn new(
        _ticket_collection_t: i64,
        _time_offset: i64,
        _stay_time: i32,
        ua: Option<String>,
    ) -> Self {
        Self::with_webview_profile(ua, None, None)
    }

    /// 结合账号 `WebViewDeviceProfile` 与具体 `project_id` 构造双阶段（详情页 prepare / 确认页 createV2）CToken 生成器
    pub fn with_webview_profile(
        ua: Option<String>,
        profile: Option<&WebViewDeviceProfile>,
        project_id: Option<&str>,
    ) -> Self {
        let mut rng = thread_rng();
        let resolved_ua = ua
            .filter(|s| !s.trim().is_empty())
            .or_else(|| profile.map(|p| p.user_agent.clone()))
            .unwrap_or_else(|| WebViewDeviceProfile::default_for_current_machine().user_agent);

        let clean_pid = project_id.map(str::trim).filter(|s| !s.is_empty());
        let detail_href = match clean_pid {
            Some(pid) => build_project_detail_webview_url(pid),
            None => "https://show.bilibili.com/platform/detail.html?msource=bilibiliapp".to_string(),
        };
        let confirm_href = match clean_pid {
            Some(pid) => build_confirm_order_webview_url(pid),
            None => {
                "https://show.bilibili.com/platform/confirmOrder.html?msource=bilibiliapp"
                    .to_string()
            }
        };

        let base_history = rng.gen_range(1..4);
        let (prepare_ecdata, create_ecdata) = match profile {
            Some(prof) => (
                EncodeData::from_webview_profile(
                    prof,
                    resolved_ua.clone(),
                    detail_href,
                    base_history,
                ),
                EncodeData::from_webview_profile(
                    prof,
                    resolved_ua,
                    confirm_href,
                    base_history + 1,
                ),
            ),
            None => {
                let mut prep = EncodeData::new(resolved_ua.clone(), detail_href);
                prep.history_length = base_history;
                let mut crt = EncodeData {
                    ua: resolved_ua,
                    href: confirm_href,
                    device_pixel_ratio: prep.device_pixel_ratio,
                    scroll_x: 0,
                    scroll_y: 0,
                    inner_width: prep.inner_width,
                    inner_height: prep.inner_height,
                    outer_width: prep.outer_width,
                    outer_height: prep.outer_height,
                    screen_x: 0,
                    screen_y: 0,
                    screen_width: prep.screen_width,
                    screen_height: prep.screen_height,
                    avail_width: prep.avail_width,
                    avail_height: prep.avail_height,
                    history_length: base_history + 1,
                };
                let _ = &mut crt;
                (prep, crt)
            }
        };

        CTokenGenerator {
            prepare_field: CTokenField::from_encode_data(&prepare_ecdata),
            create_field: CTokenField::from_encode_data(&create_ecdata),
            when_gen: SystemTime::now(),
            last_submit: SystemTime::now(),
            base_timer: rng.gen_range(10..101),
        }
    }

    pub fn generate_ctoken(&mut self, is_create_v2: bool) -> String {
        let mut rng = thread_rng();
        let elapsed = SystemTime::now()
            .duration_since(self.when_gen)
            .unwrap_or_default()
            .as_secs() as i32;

        let active_field = if is_create_v2 {
            self.create_field.f = rng.gen_range(1..3); // touchend 点击 1~2
            self.create_field.b = rng.gen_range(0..2); // visibilitychange 0~1
            self.create_field.v = rng.gen_range(10..51); // byte6 = beforeunload 10~50
            self.create_field.g = self.base_timer + elapsed;
            self.create_field.u = elapsed;
            &self.create_field
        } else {
            self.prepare_field.f = 0;
            self.prepare_field.b = 0;
            self.prepare_field.v = rng.gen_range(1..4); // byte6 = openWindow 1~3
            self.prepare_field.g = self.base_timer + elapsed;
            self.prepare_field.u = 0;
            &self.prepare_field
        };

        self.last_submit = SystemTime::now();
        log::debug!(
            "生成 CToken (create={}), f(touch): {}, b(vis): {}, v(byte6): {}, g(timer): {}, u(diff): {}",
            is_create_v2,
            active_field.f,
            active_field.b,
            active_field.v,
            active_field.g,
            active_field.u
        );
        let ctoken = active_field.encode();
        log::debug!("总ctoken: {}", ctoken);
        ctoken
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::webview_profile::fallback_bili_app_versions;

    #[test]
    fn encode_data_from_webview_profile_uses_consistent_mobile_css_dimensions() {
        let prof = WebViewDeviceProfile::for_account(
            "100088",
            "test_salt",
            &fallback_bili_app_versions(),
        );
        let href = build_confirm_order_webview_url("98765");
        let ec = EncodeData::from_webview_profile(&prof, prof.user_agent.clone(), href, 2);

        assert_eq!(ec.screen_width, prof.viewport_width as i32);
        assert_eq!(ec.screen_height, prof.viewport_height as i32);
        assert_eq!(ec.inner_width, prof.viewport_width as i32);
        assert_eq!(ec.inner_height, prof.inner_height as i32);
        assert!(ec.inner_height < ec.screen_height);
        assert!(ec.screen_width <= 430);

        let mut gen = CTokenGenerator::with_webview_profile(
            Some(prof.user_agent.clone()),
            Some(&prof),
            Some("98765"),
        );
        let prep_tok = gen.generate_ctoken(false);
        let create_tok = gen.generate_ctoken(true);
        assert_eq!(STANDARD.decode(&prep_tok).unwrap().len(), 32);
        assert_eq!(STANDARD.decode(&create_tok).unwrap().len(), 32);
    }
}
