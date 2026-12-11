use serde::de::DeserializeOwned;
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::Value;

fn deserialize_object_or_default<'de, D, T>(deserializer: D) -> Result<T, D::Error>
where
    T: Default + DeserializeOwned,
    D: Deserializer<'de>,
{
    let val = Option::<Value>::deserialize(deserializer)?;
    match val {
        Some(Value::Object(map)) => Ok(serde_json::from_value(Value::Object(map)).unwrap_or_default()),
        _ => Ok(T::default()),
    }
}

fn deserialize_vec_or_default<'de, D, T>(deserializer: D) -> Result<Vec<T>, D::Error>
where
    T: DeserializeOwned,
    D: Deserializer<'de>,
{
    let val = Option::<Value>::deserialize(deserializer)?;
    let Some(Value::Array(items)) = val else {
        return Ok(Vec::new());
    };
    let mut out = Vec::with_capacity(items.len());
    for (idx, item) in items.into_iter().enumerate() {
        match serde_json::from_value::<T>(item) {
            Ok(parsed) => out.push(parsed),
            Err(err) => {
                log::warn!("跳过无法解析的第 {} 条订单记录: {}", idx, err);
            }
        }
    }
    Ok(out)
}

fn parse_str_to_i64(raw: &str) -> i64 {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return 0;
    }
    if let Ok(v) = trimmed.parse::<i64>() {
        return v;
    }
    if let Ok(v) = trimmed.parse::<f64>() {
        if v.is_finite() {
            return v as i64;
        }
    }
    0
}

fn deserialize_i64_flexible<'de, D>(deserializer: D) -> Result<i64, D::Error>
where
    D: Deserializer<'de>,
{
    struct FlexibleI64Visitor;

    impl<'de> serde::de::Visitor<'de> for FlexibleI64Visitor {
        type Value = i64;

        fn expecting(&self, formatter: &mut std::fmt::Formatter) -> std::fmt::Result {
            formatter.write_str("an integer, numeric/empty string, float, or null")
        }

        fn visit_i64<E>(self, value: i64) -> Result<Self::Value, E> {
            Ok(value)
        }

        fn visit_u64<E>(self, value: u64) -> Result<Self::Value, E> {
            Ok(value.min(i64::MAX as u64) as i64)
        }

        fn visit_f64<E>(self, value: f64) -> Result<Self::Value, E> {
            Ok(if value.is_finite() { value as i64 } else { 0 })
        }

        fn visit_str<E>(self, value: &str) -> Result<Self::Value, E> {
            Ok(parse_str_to_i64(value))
        }

        fn visit_string<E>(self, value: String) -> Result<Self::Value, E> {
            Ok(parse_str_to_i64(&value))
        }

        fn visit_bool<E>(self, value: bool) -> Result<Self::Value, E> {
            Ok(i64::from(value))
        }

        fn visit_unit<E>(self) -> Result<Self::Value, E> {
            Ok(0)
        }

        fn visit_none<E>(self) -> Result<Self::Value, E> {
            Ok(0)
        }
    }

    deserializer.deserialize_any(FlexibleI64Visitor)
}

fn deserialize_i32_flexible<'de, D>(deserializer: D) -> Result<i32, D::Error>
where
    D: Deserializer<'de>,
{
    let val = deserialize_i64_flexible(deserializer)?;
    Ok(val.clamp(i32::MIN as i64, i32::MAX as i64) as i32)
}

fn deserialize_string_or_number<'de, D>(deserializer: D) -> Result<String, D::Error>
where
    D: Deserializer<'de>,
{
    struct StringOrNumberVisitor;

    impl<'de> serde::de::Visitor<'de> for StringOrNumberVisitor {
        type Value = String;

        fn expecting(&self, formatter: &mut std::fmt::Formatter) -> std::fmt::Result {
            formatter.write_str("a string, number, bool, or null")
        }

        fn visit_str<E>(self, value: &str) -> Result<Self::Value, E> {
            Ok(value.to_string())
        }

        fn visit_string<E>(self, value: String) -> Result<Self::Value, E> {
            Ok(value)
        }

        fn visit_i64<E>(self, value: i64) -> Result<Self::Value, E> {
            Ok(value.to_string())
        }

        fn visit_u64<E>(self, value: u64) -> Result<Self::Value, E> {
            Ok(value.to_string())
        }

        fn visit_i128<E>(self, value: i128) -> Result<Self::Value, E> {
            Ok(value.to_string())
        }

        fn visit_u128<E>(self, value: u128) -> Result<Self::Value, E> {
            Ok(value.to_string())
        }

        fn visit_f64<E>(self, value: f64) -> Result<Self::Value, E> {
            if value.is_finite() {
                Ok(value.to_string())
            } else {
                Ok(String::new())
            }
        }

        fn visit_bool<E>(self, value: bool) -> Result<Self::Value, E> {
            Ok(value.to_string())
        }

        fn visit_unit<E>(self) -> Result<Self::Value, E> {
            Ok(String::new())
        }

        fn visit_none<E>(self) -> Result<Self::Value, E> {
            Ok(String::new())
        }
    }

    deserializer.deserialize_any(StringOrNumberVisitor)
}

fn deserialize_opt_string_flexible<'de, D>(deserializer: D) -> Result<Option<String>, D::Error>
where
    D: Deserializer<'de>,
{
    let s = deserialize_string_or_number(deserializer)?;
    if s.trim().is_empty() {
        Ok(None)
    } else {
        Ok(Some(s))
    }
}

#[derive(Debug, Default, Deserialize, Serialize, Clone)]
#[serde(default)]
pub struct OrderResponse {
    #[serde(default, deserialize_with = "deserialize_i32_flexible")]
    pub errno: i32,
    #[serde(default, deserialize_with = "deserialize_i32_flexible")]
    pub errtag: i32,
    #[serde(default, deserialize_with = "deserialize_string_or_number")]
    pub msg: String,
    #[serde(default, deserialize_with = "deserialize_object_or_default")]
    pub data: OrderData,
}

#[derive(Debug, Default, Deserialize, Serialize, Clone)]
#[serde(default)]
pub struct OrderData {
    #[serde(default, deserialize_with = "deserialize_i32_flexible")]
    pub total: i32,
    #[serde(default, deserialize_with = "deserialize_vec_or_default")]
    pub list: Vec<Order>,
}

#[derive(Debug, Default, Deserialize, Serialize, Clone)]
#[serde(default)]
pub struct Order {
    #[serde(default, deserialize_with = "deserialize_string_or_number")]
    pub order_id: String,
    #[serde(default, deserialize_with = "deserialize_i32_flexible")]
    pub order_type: i32,
    #[serde(default, deserialize_with = "deserialize_i64_flexible")]
    pub item_id: i64,
    #[serde(default, deserialize_with = "deserialize_object_or_default")]
    pub item_info: ItemInfo,
    #[serde(default, deserialize_with = "deserialize_i64_flexible")]
    pub total_money: i64,
    #[serde(default, deserialize_with = "deserialize_i32_flexible")]
    pub count: i32,
    #[serde(default, deserialize_with = "deserialize_i64_flexible")]
    pub pay_money: i64,
    #[serde(default, deserialize_with = "deserialize_opt_string_flexible")]
    pub pay_channel: Option<String>,
    #[serde(default, deserialize_with = "deserialize_i32_flexible")]
    pub status: i32,
    #[serde(default, deserialize_with = "deserialize_i32_flexible")]
    pub sub_status: i32,
    #[serde(default, deserialize_with = "deserialize_string_or_number")]
    pub ctime: String,
    #[serde(default, deserialize_with = "deserialize_object_or_default")]
    pub img: ImageInfo,
    #[serde(default, deserialize_with = "deserialize_string_or_number")]
    pub sub_status_name: String,
}

#[derive(Debug, Default, Deserialize, Serialize, Clone)]
#[serde(default)]
pub struct ItemInfo {
    #[serde(default, deserialize_with = "deserialize_string_or_number")]
    pub name: String,
    #[serde(default, deserialize_with = "deserialize_opt_string_flexible")]
    pub image: Option<String>,
    #[serde(default, deserialize_with = "deserialize_string_or_number")]
    pub screen_id: String,
    #[serde(default, deserialize_with = "deserialize_string_or_number")]
    pub screen_name: String,
    #[serde(
        default,
        alias = "ticket_name",
        alias = "desc",
        deserialize_with = "deserialize_string_or_number"
    )]
    pub sku_name: String,
    #[serde(default, deserialize_with = "deserialize_string_or_number")]
    pub screen_start_time: String,
    #[serde(default, deserialize_with = "deserialize_string_or_number")]
    pub screen_end_time: String,
}

#[derive(Debug, Default, Deserialize, Serialize, Clone)]
#[serde(default)]
pub struct ImageInfo {
    #[serde(default, deserialize_with = "deserialize_string_or_number")]
    pub url: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deserializes_null_list_and_integer_order_id() {
        let null_list_json = r#"{"errno": 0, "msg": "", "data": {"total": 0, "list": null}}"#;
        let resp: OrderResponse =
            serde_json::from_str(null_list_json).expect("null list should deserialize");
        assert!(resp.data.list.is_empty());

        let int_order_json = r#"{
            "errno": 0,
            "data": {
                "total": 1,
                "list": [
                    {
                        "order_id": 123456789012345,
                        "item_id": 999,
                        "item_info": {
                            "name": "BW2026",
                            "screen_id": 54321
                        },
                        "pay_money": 12800
                    }
                ]
            }
        }"#;
        let resp2: OrderResponse =
            serde_json::from_str(int_order_json).expect("integer order_id should deserialize");
        assert_eq!(resp2.data.list.len(), 1);
        assert_eq!(resp2.data.list[0].order_id, "123456789012345");
        assert_eq!(resp2.data.list[0].item_info.screen_id, "54321");
        assert_eq!(resp2.data.list[0].pay_money, 12800);
        assert!(resp2.data.list[0].img.url.is_empty());
    }

    #[test]
    fn deserializes_empty_strings_numeric_strings_and_nulls_without_failing() {
        // 复现线上报错：invalid type: string "", expected i64
        let messy_json = r#"{
            "errno": "0",
            "errtag": "",
            "msg": null,
            "data": {
                "total": "2",
                "list": [
                    {
                        "order_id": "202612110001",
                        "order_type": "",
                        "item_id": "",
                        "item_info": {
                            "name": "测试漫展",
                            "image": "",
                            "screen_id": "",
                            "screen_name": "Day1",
                            "screen_start_time": 1733900000,
                            "screen_end_time": null
                        },
                        "total_money": "",
                        "count": "2",
                        "pay_money": "19800",
                        "pay_channel": "",
                        "status": "1",
                        "sub_status": "",
                        "ctime": 1733890000,
                        "img": "",
                        "sub_status_name": "待支付"
                    },
                    {
                        "order_id": 202612110002,
                        "item_id": null,
                        "item_info": null,
                        "total_money": null,
                        "pay_money": "",
                        "count": null,
                        "status": null,
                        "sub_status": null,
                        "img": null,
                        "sub_status_name": null
                    }
                ]
            }
        }"#;

        let resp: OrderResponse =
            serde_json::from_str(messy_json).expect("empty strings & nulls should deserialize");
        assert_eq!(resp.errno, 0);
        assert_eq!(resp.data.total, 2);
        assert_eq!(resp.data.list.len(), 2);

        let first = &resp.data.list[0];
        assert_eq!(first.order_id, "202612110001");
        assert_eq!(first.item_id, 0);
        assert_eq!(first.total_money, 0);
        assert_eq!(first.pay_money, 19800);
        assert_eq!(first.count, 2);
        assert_eq!(first.status, 1);
        assert_eq!(first.pay_channel, None);
        assert_eq!(first.item_info.image, None);
        assert_eq!(first.item_info.screen_start_time, "1733900000");
        assert!(first.img.url.is_empty());

        let second = &resp.data.list[1];
        assert_eq!(second.order_id, "202612110002");
        assert_eq!(second.item_id, 0);
        assert_eq!(second.pay_money, 0);
        assert_eq!(second.status, 0);
    }
}
