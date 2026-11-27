use crate::color::parse_color;
use base64::Engine as _;
use chrono::{DateTime, Local, NaiveDate, NaiveDateTime, TimeZone, Utc};
use md5::{Digest as _, Md5};
use serde::{Deserialize, Serialize};
use sha2::Sha256;
use std::collections::HashMap;
use std::path::Path;

/// Result rendered as the 68px symmetric two-column card at index 0 (DESIGN.md Section 5.5).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CalcResult {
    pub input_normalized: String,
    pub category_label: String,
    pub result_primary: String,
    pub detail_secondary: Option<String>,
    pub warning: Option<String>,
}

/// Offline currency exchange rates relative to 1 USD (loaded/cached in `Caches/beck/rates.json`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExchangeRates {
    pub base: String,
    pub rates: HashMap<String, f64>,
}

impl Default for ExchangeRates {
    fn default() -> Self {
        let mut rates = HashMap::new();
        rates.insert("USD".into(), 1.0);
        rates.insert("CNY".into(), 7.24);
        rates.insert("RMB".into(), 7.24);
        rates.insert("EUR".into(), 0.92);
        rates.insert("GBP".into(), 0.79);
        rates.insert("JPY".into(), 153.5);
        rates.insert("HKD".into(), 7.78);
        rates.insert("TWD".into(), 32.1);
        rates.insert("SGD".into(), 1.34);
        rates.insert("KRW".into(), 1385.0);
        rates.insert("AUD".into(), 1.53);
        rates.insert("CAD".into(), 1.39);
        rates.insert("CHF".into(), 0.88);
        Self {
            base: "USD".into(),
            rates,
        }
    }
}

impl ExchangeRates {
    pub fn load_or_default(path: &Path) -> Self {
        if let Ok(raw) = std::fs::read_to_string(path)
            && let Ok(parsed) = serde_json::from_str::<Self>(&raw)
            && !parsed.rates.is_empty()
        {
            return parsed;
        }
        let defaults = Self::default();
        if let Ok(json) = serde_json::to_string_pretty(&defaults) {
            let _ = std::fs::write(path, json);
        }
        defaults
    }
}

/// Zero-prefix deterministic inline developer calculator chain (<0.3ms budget, zero subprocesses).
pub fn evaluate_inline(query: &str, rates: &ExchangeRates) -> Option<CalcResult> {
    let q = query.trim();
    if q.is_empty() || q.len() > 2048 {
        return None;
    }

    // 1. UUID & Hash & explicit encoders
    if let Some(res) = eval_dev_commands(q) {
        return Some(res);
    }

    // 2. JWT offline decode (3 dot-separated base64url segments)
    if let Some(res) = eval_jwt(q) {
        return Some(res);
    }

    // 3. Color value conversion
    if let Some(color) = parse_color(q) {
        return Some(CalcResult {
            input_normalized: color.hex.clone(),
            category_label: "Color · HEX / RGB / OKLCH".into(),
            result_primary: color.oklch,
            detail_secondary: Some(format!("{} · {}", color.rgb, color.hsl)),
            warning: None,
        });
    }

    // 4. Unix timestamp & date bidirectional
    if let Some(res) = eval_timestamp(q) {
        return Some(res);
    }

    // 5. Base conversion (`0xff to bin`, `255 to hex`, standalone `0xff` / `0b1010`)
    if let Some(res) = eval_base_conversion(q) {
        return Some(res);
    }

    // 6. Currency & physical unit conversions (`100 usd to cny`, `5 km to mi`, `72 f to c`)
    if let Some(res) = eval_unit_or_currency(q, rates) {
        return Some(res);
    }

    // 7. Auto URL decode (contains `%XX`)
    if let Some(res) = eval_auto_url_decode(q) {
        return Some(res);
    }

    // 8. Arithmetic & bitwise expression evaluator
    if let Some(res) = eval_math_expr(q) {
        return Some(res);
    }

    // 9. Auto Base64 decode (valid padded base64 decoding to clean UTF-8)
    eval_auto_base64_decode(q)
}

fn eval_dev_commands(q: &str) -> Option<CalcResult> {
    let lower = q.to_ascii_lowercase();
    if lower == "uuid" || lower == "uuid4" {
        return Some(CalcResult {
            input_normalized: "UUID v4".into(),
            category_label: "Identifier · Random".into(),
            result_primary: uuid::Uuid::new_v4().to_string(),
            detail_secondary: None,
            warning: None,
        });
    }
    if lower == "uuid7" {
        return Some(CalcResult {
            input_normalized: "UUID v7".into(),
            category_label: "Identifier · Time-ordered".into(),
            result_primary: uuid::Uuid::now_v7().to_string(),
            detail_secondary: None,
            warning: None,
        });
    }
    if lower == "now" || lower == "ts" || lower == "timestamp" {
        let now = Utc::now();
        return Some(CalcResult {
            input_normalized: now.with_timezone(&Local).format("%Y-%m-%d %H:%M:%S").to_string(),
            category_label: "Unix Timestamp · Now".into(),
            result_primary: now.timestamp().to_string(),
            detail_secondary: Some(format!("ms: {}", now.timestamp_millis())),
            warning: None,
        });
    }

    let (cmd, rest) = q.split_once(' ')?;
    let arg = rest.trim();
    if arg.is_empty() {
        return None;
    }
    match cmd.to_ascii_lowercase().as_str() {
        "md5" => {
            let mut h = Md5::new();
            h.update(arg.as_bytes());
            Some(CalcResult {
                input_normalized: format!("md5({arg})"),
                category_label: "Hash · MD5".into(),
                result_primary: hex::encode(h.finalize()),
                detail_secondary: None,
                warning: None,
            })
        }
        "sha256" | "sha" => {
            let mut h = Sha256::new();
            h.update(arg.as_bytes());
            Some(CalcResult {
                input_normalized: format!("sha256({arg})"),
                category_label: "Hash · SHA-256".into(),
                result_primary: hex::encode(h.finalize()),
                detail_secondary: None,
                warning: None,
            })
        }
        "blake3" | "b3" => Some(CalcResult {
            input_normalized: format!("blake3({arg})"),
            category_label: "Hash · BLAKE3".into(),
            result_primary: blake3::hash(arg.as_bytes()).to_hex().to_string(),
            detail_secondary: None,
            warning: None,
        }),
        "b64" | "base64" => Some(CalcResult {
            input_normalized: arg.to_string(),
            category_label: "Base64 · Encode".into(),
            result_primary: base64::engine::general_purpose::STANDARD.encode(arg.as_bytes()),
            detail_secondary: None,
            warning: None,
        }),
        "b64d" | "unbase64" => {
            let bytes = base64::engine::general_purpose::STANDARD
                .decode(arg)
                .or_else(|_| base64::engine::general_purpose::URL_SAFE_NO_PAD.decode(arg))
                .ok()?;
            let text = String::from_utf8(bytes).ok()?;
            Some(CalcResult {
                input_normalized: arg.to_string(),
                category_label: "Base64 · Decode".into(),
                result_primary: text,
                detail_secondary: None,
                warning: None,
            })
        }
        "url" | "urlencode" => {
            let encoded = percent_encoding::utf8_percent_encode(
                arg,
                percent_encoding::NON_ALPHANUMERIC,
            )
            .to_string();
            Some(CalcResult {
                input_normalized: arg.to_string(),
                category_label: "URL · Encode".into(),
                result_primary: encoded,
                detail_secondary: None,
                warning: None,
            })
        }
        "urld" | "urldecode" => {
            let decoded = percent_encoding::percent_decode_str(arg)
                .decode_utf8()
                .ok()?
                .to_string();
            Some(CalcResult {
                input_normalized: arg.to_string(),
                category_label: "URL · Decode".into(),
                result_primary: decoded,
                detail_secondary: None,
                warning: None,
            })
        }
        _ => None,
    }
}

fn eval_jwt(q: &str) -> Option<CalcResult> {
    if q.contains(char::is_whitespace) {
        return None;
    }
    let parts: Vec<&str> = q.split('.').collect();
    if parts.len() != 3 || parts[0].len() < 8 || parts[1].len() < 8 {
        return None;
    }
    let header_bytes = base64::engine::general_purpose::URL_SAFE_NO_PAD
        .decode(parts[0])
        .ok()?;
    let payload_bytes = base64::engine::general_purpose::URL_SAFE_NO_PAD
        .decode(parts[1])
        .ok()?;
    let header: serde_json::Value = serde_json::from_slice(&header_bytes).ok()?;
    let payload: serde_json::Value = serde_json::from_slice(&payload_bytes).ok()?;
    let alg = header
        .get("alg")
        .and_then(|v| v.as_str())
        .unwrap_or("JWT");

    let mut warning = None;
    let mut exp_note = String::new();
    if let Some(exp) = payload.get("exp").and_then(|v| v.as_i64()) {
        let now = Utc::now().timestamp();
        let dt = DateTime::from_timestamp(exp, 0)
            .map(|d| d.with_timezone(&Local).format("%Y-%m-%d %H:%M").to_string())
            .unwrap_or_else(|| exp.to_string());
        if exp < now {
            warning = Some(format!("EXPIRED ({dt})"));
            exp_note = format!("EXPIRED · {dt}");
        } else {
            exp_note = format!("Valid until {dt}");
        }
    }

    let compact = serde_json::to_string(&payload).ok()?;
    let sub = payload
        .get("sub")
        .and_then(|v| v.as_str())
        .map(|s| format!("sub={s}"))
        .unwrap_or_else(|| compact.chars().take(48).collect());

    Some(CalcResult {
        input_normalized: format!("JWT · {alg}"),
        category_label: if exp_note.is_empty() {
            "JWT · Decoded".into()
        } else {
            format!("JWT · {exp_note}")
        },
        result_primary: sub,
        detail_secondary: Some(compact),
        warning,
    })
}

fn eval_timestamp(q: &str) -> Option<CalcResult> {
    if q.bytes().all(|b| b.is_ascii_digit()) {
        if q.len() == 10
            && let Ok(secs) = q.parse::<i64>()
            && (946_684_800..=4_102_444_800).contains(&secs)
            && let Some(dt) = DateTime::from_timestamp(secs, 0)
        {
            let local = dt.with_timezone(&Local);
            return Some(CalcResult {
                input_normalized: q.to_string(),
                category_label: "Unix Timestamp · Seconds".into(),
                result_primary: local.format("%Y-%m-%d %H:%M:%S").to_string(),
                detail_secondary: Some(dt.to_rfc3339()),
                warning: None,
            });
        }
        if q.len() == 13
            && let Ok(ms) = q.parse::<i64>()
            && let Some(dt) = DateTime::from_timestamp_millis(ms)
        {
            let local = dt.with_timezone(&Local);
            return Some(CalcResult {
                input_normalized: q.to_string(),
                category_label: "Unix Timestamp · Milliseconds".into(),
                result_primary: local.format("%Y-%m-%d %H:%M:%S%.3f").to_string(),
                detail_secondary: Some(dt.to_rfc3339()),
                warning: None,
            });
        }
    }

    // ISO date or datetime -> Unix timestamp
    if let Ok(dt) = DateTime::parse_from_rfc3339(q) {
        return Some(CalcResult {
            input_normalized: q.to_string(),
            category_label: "ISO Date → Unix Timestamp".into(),
            result_primary: dt.timestamp().to_string(),
            detail_secondary: Some(format!("ms: {}", dt.timestamp_millis())),
            warning: None,
        });
    }
    if let Ok(ndt) = NaiveDateTime::parse_from_str(q, "%Y-%m-%d %H:%M:%S")
        && let Some(local) = Local.from_local_datetime(&ndt).single()
    {
        return Some(CalcResult {
            input_normalized: q.to_string(),
            category_label: "Local Time → Unix Timestamp".into(),
            result_primary: local.timestamp().to_string(),
            detail_secondary: Some(format!("ms: {}", local.timestamp_millis())),
            warning: None,
        });
    }
    if let Ok(nd) = NaiveDate::parse_from_str(q, "%Y-%m-%d")
        && let Some(ndt) = nd.and_hms_opt(0, 0, 0)
        && let Some(local) = Local.from_local_datetime(&ndt).single()
    {
        return Some(CalcResult {
            input_normalized: q.to_string(),
            category_label: "Date → Unix Timestamp".into(),
            result_primary: local.timestamp().to_string(),
            detail_secondary: Some(format!("ms: {}", local.timestamp_millis())),
            warning: None,
        });
    }
    None
}

fn eval_base_conversion(q: &str) -> Option<CalcResult> {
    let lower = q.to_ascii_lowercase();
    if let Some((lhs, rhs)) = lower.split_once(" to ").or_else(|| lower.split_once(" in ")) {
        let lhs = lhs.trim();
        let rhs = rhs.trim();
        if matches!(rhs, "hex" | "bin" | "oct" | "dec") {
            let val = parse_int_literal(lhs)?;
            let (label, out) = match rhs {
                "hex" => ("Base Conversion · Hexadecimal", format!("0x{:X}", val)),
                "bin" => ("Base Conversion · Binary", format!("0b{:b}", val)),
                "oct" => ("Base Conversion · Octal", format!("0o{:o}", val)),
                _ => ("Base Conversion · Decimal", format!("{val}")),
            };
            return Some(CalcResult {
                input_normalized: lhs.to_string(),
                category_label: label.into(),
                result_primary: out,
                detail_secondary: Some(format!("dec: {val} · hex: 0x{val:X}")),
                warning: None,
            });
        }
    }

    // Standalone 0x... or 0b... or 0o...
    if (lower.starts_with("0x") || lower.starts_with("0b") || lower.starts_with("0o"))
        && !lower.contains(' ')
        && let Some(val) = parse_int_literal(&lower)
    {
        let label = if lower.starts_with("0x") {
            "Hexadecimal → Decimal"
        } else if lower.starts_with("0b") {
            "Binary → Decimal"
        } else {
            "Octal → Decimal"
        };
        return Some(CalcResult {
            input_normalized: q.to_string(),
            category_label: label.into(),
            result_primary: val.to_string(),
            detail_secondary: Some(format!("0x{:X} · 0b{:b}", val, val)),
            warning: None,
        });
    }
    None
}

fn parse_int_literal(s: &str) -> Option<i128> {
    let s = s.trim().replace('_', "");
    if let Some(hex) = s.strip_prefix("0x").or_else(|| s.strip_prefix("0X")) {
        i128::from_str_radix(hex, 16).ok()
    } else if let Some(bin) = s.strip_prefix("0b").or_else(|| s.strip_prefix("0B")) {
        i128::from_str_radix(bin, 2).ok()
    } else if let Some(oct) = s.strip_prefix("0o").or_else(|| s.strip_prefix("0O")) {
        i128::from_str_radix(oct, 8).ok()
    } else {
        s.parse::<i128>().ok()
    }
}

fn eval_unit_or_currency(q: &str, rates: &ExchangeRates) -> Option<CalcResult> {
    let lower = q.to_ascii_lowercase();
    let (lhs, to_unit_raw) = lower
        .split_once(" to ")
        .or_else(|| lower.split_once(" in "))?;
    let to_unit = to_unit_raw.trim();
    let (val, from_unit) = split_number_and_unit(lhs.trim())?;

    // Currency check
    let fu = from_unit.to_ascii_uppercase();
    let tu = to_unit.to_ascii_uppercase();
    if let (Some(&r_from), Some(&r_to)) = (rates.rates.get(&fu), rates.rates.get(&tu)) {
        let converted = (val / r_from) * r_to;
        return Some(CalcResult {
            input_normalized: format!("{} {}", format_float(val), fu),
            category_label: "Currency · Offline Rate".into(),
            result_primary: format!("{:.2} {}", converted, tu),
            detail_secondary: Some(format!("1 {fu} ≈ {:.4} {tu}", r_to / r_from)),
            warning: None,
        });
    }

    // Temperature
    if let Some(out) = convert_temperature(val, from_unit, to_unit) {
        return Some(CalcResult {
            input_normalized: format!("{} °{}", format_float(val), from_unit.to_ascii_uppercase()),
            category_label: "Unit · Temperature".into(),
            result_primary: format!("{} °{}", format_float(out), to_unit.to_ascii_uppercase()),
            detail_secondary: None,
            warning: None,
        });
    }

    // Linear physical units
    if let Some((cat, converted, target_label)) = convert_linear_unit(val, from_unit, to_unit) {
        return Some(CalcResult {
            input_normalized: format!("{} {}", format_float(val), from_unit),
            category_label: format!("Unit · {cat}"),
            result_primary: format!("{} {}", format_float(converted), target_label),
            detail_secondary: None,
            warning: None,
        });
    }

    None
}

fn split_number_and_unit(s: &str) -> Option<(f64, &str)> {
    let idx = s
        .find(|c: char| !c.is_ascii_digit() && c != '.' && c != '-' && c != '+')
        .unwrap_or(s.len());
    if idx == 0 || idx == s.len() {
        return None;
    }
    let val = s[..idx].trim().parse::<f64>().ok()?;
    let unit = s[idx..].trim();
    if unit.is_empty() {
        return None;
    }
    Some((val, unit))
}

fn convert_temperature(val: f64, from: &str, to: &str) -> Option<f64> {
    let c = match from {
        "c" | "°c" | "celsius" => val,
        "f" | "°f" | "fahrenheit" => (val - 32.0) * 5.0 / 9.0,
        "k" | "kelvin" => val - 273.15,
        _ => return None,
    };
    match to {
        "c" | "°c" | "celsius" => Some(c),
        "f" | "°f" | "fahrenheit" => Some(c * 9.0 / 5.0 + 32.0),
        "k" | "kelvin" => Some(c + 273.15),
        _ => None,
    }
}

fn convert_linear_unit(val: f64, from: &str, to: &str) -> Option<(&'static str, f64, &'static str)> {
    // Length (meters)
    let len = |u: &str| -> Option<(f64, &'static str)> {
        match u {
            "mm" => Some((0.001, "mm")),
            "cm" => Some((0.01, "cm")),
            "m" | "meter" | "meters" => Some((1.0, "m")),
            "km" => Some((1000.0, "km")),
            "in" | "inch" | "inches" => Some((0.0254, "in")),
            "ft" | "foot" | "feet" => Some((0.3048, "ft")),
            "yd" => Some((0.9144, "yd")),
            "mi" | "mile" | "miles" => Some((1609.344, "mi")),
            _ => None,
        }
    };
    if let (Some((f, _)), Some((t, label))) = (len(from), len(to)) {
        return Some(("Length", val * f / t, label));
    }

    // Mass (grams)
    let mass = |u: &str| -> Option<(f64, &'static str)> {
        match u {
            "mg" => Some((0.001, "mg")),
            "g" => Some((1.0, "g")),
            "kg" => Some((1000.0, "kg")),
            "oz" => Some((28.349523125, "oz")),
            "lb" | "lbs" => Some((453.59237, "lb")),
            _ => None,
        }
    };
    if let (Some((f, _)), Some((t, label))) = (mass(from), mass(to)) {
        return Some(("Mass", val * f / t, label));
    }

    // Data size (bytes, binary)
    let data = |u: &str| -> Option<(f64, &'static str)> {
        match u {
            "b" | "byte" | "bytes" => Some((1.0, "B")),
            "kb" | "kib" => Some((1024.0, "KB")),
            "mb" | "mib" => Some((1024.0 * 1024.0, "MB")),
            "gb" | "gib" => Some((1024.0 * 1024.0 * 1024.0, "GB")),
            "tb" | "tib" => Some((1024.0_f64.powi(4), "TB")),
            _ => None,
        }
    };
    if let (Some((f, _)), Some((t, label))) = (data(from), data(to)) {
        return Some(("Data Size", val * f / t, label));
    }

    // Duration (seconds)
    let dur = |u: &str| -> Option<(f64, &'static str)> {
        match u {
            "ms" => Some((0.001, "ms")),
            "s" | "sec" | "secs" => Some((1.0, "s")),
            "min" | "mins" => Some((60.0, "min")),
            "h" | "hr" | "hrs" | "hour" | "hours" => Some((3600.0, "h")),
            "d" | "day" | "days" => Some((86400.0, "d")),
            _ => None,
        }
    };
    if let (Some((f, _)), Some((t, label))) = (dur(from), dur(to)) {
        return Some(("Duration", val * f / t, label));
    }

    None
}

fn eval_auto_url_decode(q: &str) -> Option<CalcResult> {
    if !q.contains('%') || q.contains(' ') {
        return None;
    }
    let bytes = q.as_bytes();
    let has_valid_pct = bytes.windows(3).any(|w| {
        w[0] == b'%' && w[1].is_ascii_hexdigit() && w[2].is_ascii_hexdigit()
    });
    if !has_valid_pct {
        return None;
    }
    let decoded = percent_encoding::percent_decode_str(q)
        .decode_utf8()
        .ok()?
        .to_string();
    if decoded == q {
        return None;
    }
    Some(CalcResult {
        input_normalized: q.chars().take(40).collect(),
        category_label: "URL · Auto Decode".into(),
        result_primary: decoded,
        detail_secondary: None,
        warning: None,
    })
}

fn eval_auto_base64_decode(q: &str) -> Option<CalcResult> {
    if q.len() < 8 || q.len() % 4 != 0 || !q.ends_with('=') || q.contains(' ') {
        return None;
    }
    let decoded = base64::engine::general_purpose::STANDARD.decode(q).ok()?;
    let text = String::from_utf8(decoded).ok()?;
    if text.is_empty() || !text.chars().all(|c| !c.is_control() || c == '\n' || c == '\t') {
        return None;
    }
    Some(CalcResult {
        input_normalized: q.chars().take(36).collect(),
        category_label: "Base64 · Auto Decode".into(),
        result_primary: text,
        detail_secondary: None,
        warning: None,
    })
}

// --- Deterministic Recursive-Descent Arithmetic & Bitwise Evaluator ---

#[derive(Debug, Clone, PartialEq)]
enum Tok {
    Num(f64),
    Ident(String),
    Plus,
    Minus,
    Star,
    Slash,
    Percent,
    Power,
    BitAnd,
    BitOr,
    BitXor,
    BitNot,
    Shl,
    Shr,
    LParen,
    RParen,
}

fn eval_math_expr(q: &str) -> Option<CalcResult> {
    // Require at least one operator or function call so plain numbers/words don't trigger calc.
    let has_op = q.bytes().any(|b| {
        matches!(
            b,
            b'+' | b'-' | b'*' | b'/' | b'%' | b'^' | b'&' | b'|' | b'~' | b'<' | b'>' | b'('
        )
    });
    if !has_op {
        return None;
    }
    let tokens = tokenize_math(q)?;
    if tokens.len() < 2 {
        return None;
    }
    let mut parser = MathParser { tokens: &tokens, pos: 0 };
    let val = parser.parse_bitor()?;
    if parser.pos != parser.tokens.len() || !val.is_finite() {
        return None;
    }

    let formatted = format_float(val);
    let detail = if val.fract().abs() < 1e-12 && val >= 0.0 && val <= (u64::MAX as f64) {
        let iv = val as u64;
        if q.contains('&') || q.contains('|') || q.contains("<<") || q.contains(">>") || q.contains("0x") {
            Some(format!("0x{:X} · 0b{:b}", iv, iv))
        } else {
            None
        }
    } else {
        None
    };

    Some(CalcResult {
        input_normalized: q.to_string(),
        category_label: "Calculator".into(),
        result_primary: formatted,
        detail_secondary: detail,
        warning: None,
    })
}

fn tokenize_math(s: &str) -> Option<Vec<Tok>> {
    let bytes = s.as_bytes();
    let mut i = 0;
    let mut out = Vec::new();
    while i < bytes.len() {
        let b = bytes[i];
        if b.is_ascii_whitespace() {
            i += 1;
            continue;
        }
        match b {
            b'+' => {
                out.push(Tok::Plus);
                i += 1;
            }
            b'-' => {
                out.push(Tok::Minus);
                i += 1;
            }
            b'*' => {
                if i + 1 < bytes.len() && bytes[i + 1] == b'*' {
                    out.push(Tok::Power);
                    i += 2;
                } else {
                    out.push(Tok::Star);
                    i += 1;
                }
            }
            b'/' => {
                out.push(Tok::Slash);
                i += 1;
            }
            b'%' => {
                out.push(Tok::Percent);
                i += 1;
            }
            b'&' => {
                out.push(Tok::BitAnd);
                i += 1;
            }
            b'|' => {
                out.push(Tok::BitOr);
                i += 1;
            }
            b'^' => {
                out.push(Tok::BitXor);
                i += 1;
            }
            b'~' => {
                out.push(Tok::BitNot);
                i += 1;
            }
            b'<' if i + 1 < bytes.len() && bytes[i + 1] == b'<' => {
                out.push(Tok::Shl);
                i += 2;
            }
            b'>' if i + 1 < bytes.len() && bytes[i + 1] == b'>' => {
                out.push(Tok::Shr);
                i += 2;
            }
            b'(' => {
                out.push(Tok::LParen);
                i += 1;
            }
            b')' => {
                out.push(Tok::RParen);
                i += 1;
            }
            b'0'..=b'9' | b'.' => {
                let start = i;
                if b == b'0' && i + 1 < bytes.len() && matches!(bytes[i + 1], b'x' | b'X' | b'b' | b'B' | b'o' | b'O') {
                    i += 2;
                    while i < bytes.len() && (bytes[i].is_ascii_hexdigit() || bytes[i] == b'_') {
                        i += 1;
                    }
                    let lit = &s[start..i];
                    let v = parse_int_literal(lit)?;
                    out.push(Tok::Num(v as f64));
                } else {
                    while i < bytes.len() && (bytes[i].is_ascii_digit() || bytes[i] == b'.' || bytes[i] == b'_') {
                        i += 1;
                    }
                    let lit = s[start..i].replace('_', "");
                    let v = lit.parse::<f64>().ok()?;
                    out.push(Tok::Num(v));
                }
            }
            b'a'..=b'z' | b'A'..=b'Z' => {
                let start = i;
                while i < bytes.len() && bytes[i].is_ascii_alphanumeric() {
                    i += 1;
                }
                out.push(Tok::Ident(s[start..i].to_ascii_lowercase()));
            }
            _ => return None,
        }
    }
    Some(out)
}

struct MathParser<'a> {
    tokens: &'a [Tok],
    pos: usize,
}

impl<'a> MathParser<'a> {
    fn peek(&self) -> Option<&Tok> {
        self.tokens.get(self.pos)
    }

    fn parse_bitor(&mut self) -> Option<f64> {
        let mut lhs = self.parse_bitxor()?;
        while self.peek() == Some(&Tok::BitOr) {
            self.pos += 1;
            let rhs = self.parse_bitxor()?;
            lhs = ((lhs as i64) | (rhs as i64)) as f64;
        }
        Some(lhs)
    }

    fn parse_bitxor(&mut self) -> Option<f64> {
        let mut lhs = self.parse_bitand()?;
        while self.peek() == Some(&Tok::BitXor) {
            self.pos += 1;
            let rhs = self.parse_bitand()?;
            lhs = ((lhs as i64) ^ (rhs as i64)) as f64;
        }
        Some(lhs)
    }

    fn parse_bitand(&mut self) -> Option<f64> {
        let mut lhs = self.parse_shift()?;
        while self.peek() == Some(&Tok::BitAnd) {
            self.pos += 1;
            let rhs = self.parse_shift()?;
            lhs = ((lhs as i64) & (rhs as i64)) as f64;
        }
        Some(lhs)
    }

    fn parse_shift(&mut self) -> Option<f64> {
        let mut lhs = self.parse_add()?;
        loop {
            match self.peek() {
                Some(Tok::Shl) => {
                    self.pos += 1;
                    let rhs = self.parse_add()?;
                    lhs = (lhs as i64).wrapping_shl(rhs as u32) as f64;
                }
                Some(Tok::Shr) => {
                    self.pos += 1;
                    let rhs = self.parse_add()?;
                    lhs = (lhs as i64).wrapping_shr(rhs as u32) as f64;
                }
                _ => break,
            }
        }
        Some(lhs)
    }

    fn parse_add(&mut self) -> Option<f64> {
        let mut lhs = self.parse_mul()?;
        loop {
            match self.peek() {
                Some(Tok::Plus) => {
                    self.pos += 1;
                    lhs += self.parse_mul()?;
                }
                Some(Tok::Minus) => {
                    self.pos += 1;
                    lhs -= self.parse_mul()?;
                }
                _ => break,
            }
        }
        Some(lhs)
    }

    fn parse_mul(&mut self) -> Option<f64> {
        let mut lhs = self.parse_pow()?;
        loop {
            match self.peek() {
                Some(Tok::Star) => {
                    self.pos += 1;
                    lhs *= self.parse_pow()?;
                }
                Some(Tok::Slash) => {
                    self.pos += 1;
                    let r = self.parse_pow()?;
                    if r == 0.0 {
                        return None;
                    }
                    lhs /= r;
                }
                Some(Tok::Percent) => {
                    self.pos += 1;
                    let r = self.parse_pow()?;
                    if r == 0.0 {
                        return None;
                    }
                    lhs %= r;
                }
                _ => break,
            }
        }
        Some(lhs)
    }

    fn parse_pow(&mut self) -> Option<f64> {
        let base = self.parse_unary()?;
        if self.peek() == Some(&Tok::Power) {
            self.pos += 1;
            let exp = self.parse_pow()?;
            return Some(base.powf(exp));
        }
        Some(base)
    }

    fn parse_unary(&mut self) -> Option<f64> {
        match self.peek() {
            Some(Tok::Minus) => {
                self.pos += 1;
                Some(-self.parse_unary()?)
            }
            Some(Tok::Plus) => {
                self.pos += 1;
                self.parse_unary()
            }
            Some(Tok::BitNot) => {
                self.pos += 1;
                Some((!(self.parse_unary()? as i64)) as f64)
            }
            _ => self.parse_primary(),
        }
    }

    fn parse_primary(&mut self) -> Option<f64> {
        match self.peek()?.clone() {
            Tok::Num(v) => {
                self.pos += 1;
                Some(v)
            }
            Tok::LParen => {
                self.pos += 1;
                let v = self.parse_bitor()?;
                if self.peek() != Some(&Tok::RParen) {
                    return None;
                }
                self.pos += 1;
                Some(v)
            }
            Tok::Ident(name) => {
                self.pos += 1;
                match name.as_str() {
                    "pi" => Some(std::f64::consts::PI),
                    "e" => Some(std::f64::consts::E),
                    fn_name => {
                        if self.peek() != Some(&Tok::LParen) {
                            return None;
                        }
                        self.pos += 1;
                        let arg = self.parse_bitor()?;
                        if self.peek() != Some(&Tok::RParen) {
                            return None;
                        }
                        self.pos += 1;
                        match fn_name {
                            "sqrt" => Some(arg.sqrt()),
                            "abs" => Some(arg.abs()),
                            "sin" => Some(arg.sin()),
                            "cos" => Some(arg.cos()),
                            "tan" => Some(arg.tan()),
                            "ln" => Some(arg.ln()),
                            "log" | "log10" => Some(arg.log10()),
                            "log2" => Some(arg.log2()),
                            "round" => Some(arg.round()),
                            "floor" => Some(arg.floor()),
                            "ceil" => Some(arg.ceil()),
                            _ => None,
                        }
                    }
                }
            }
            _ => None,
        }
    }
}

fn format_float(v: f64) -> String {
    if (v - v.round()).abs() < 1e-10 && v.abs() < 1e15 {
        format!("{}", v.round() as i64)
    } else {
        let s = format!("{:.6}", v);
        s.trim_end_matches('0').trim_end_matches('.').to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Instant;

    #[test]
    fn inline_calc_covers_all_developer_tools_under_budget() {
        let rates = ExchangeRates::default();
        // Warm up one-time OS local timezone table before benchmarking steady-state latency
        let _ = Local::now();
        let start = Instant::now();

        assert_eq!(evaluate_inline("(12 + 8) * 3", &rates).unwrap().result_primary, "60");
        assert_eq!(evaluate_inline("1 << 10", &rates).unwrap().result_primary, "1024");
        assert_eq!(evaluate_inline("0xff to bin", &rates).unwrap().result_primary, "0b11111111");
        assert_eq!(evaluate_inline("100 usd to cny", &rates).unwrap().result_primary, "724.00 CNY");
        assert_eq!(evaluate_inline("16 gb to mb", &rates).unwrap().result_primary, "16384 MB");
        assert_eq!(evaluate_inline("32 f to c", &rates).unwrap().result_primary, "0 °C");
        assert!(evaluate_inline("1700000000", &rates).unwrap().category_label.contains("Seconds"));
        assert_eq!(evaluate_inline("b64 hello", &rates).unwrap().result_primary, "aGVsbG8=");
        assert_eq!(evaluate_inline("aGVsbG8=", &rates).unwrap().result_primary, "hello");
        assert_eq!(evaluate_inline("uuid", &rates).unwrap().result_primary.len(), 36);
        assert_eq!(evaluate_inline("sha256 abc", &rates).unwrap().result_primary.len(), 64);

        // Expired JWT test
        let h = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(r#"{"alg":"HS256","typ":"JWT"}"#);
        let p = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(r#"{"sub":"u1","exp":1000000000}"#);
        let jwt = format!("{h}.{p}.sig");
        let jwt_res = evaluate_inline(&jwt, &rates).unwrap();
        assert!(jwt_res.warning.as_deref().unwrap_or("").contains("EXPIRED"));

        let elapsed = start.elapsed();
        let budget_ms = if cfg!(debug_assertions) { 100 } else { 5 };
        assert!(elapsed.as_millis() < budget_ms, "calc suite took {:?}", elapsed);
    }
}
