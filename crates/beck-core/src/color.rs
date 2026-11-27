use serde::{Deserialize, Serialize};

/// Parsed color with normalized representations (HEX, RGB, HSL, OKLCH) per DESIGN.md Section 4.1 & 6.2.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ParsedColor {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: f32,
    pub hex: String,
    pub rgb: String,
    pub hsl: String,
    pub oklch: String,
}

impl ParsedColor {
    pub fn from_rgba(r: u8, g: u8, b: u8, a: f32) -> Self {
        let a = a.clamp(0.0, 1.0);
        let hex = if (a - 1.0).abs() < 0.004 {
            format!("#{:02X}{:02X}{:02X}", r, g, b)
        } else {
            format!("#{:02X}{:02X}{:02X}{:02X}", r, g, b, (a * 255.0).round() as u8)
        };

        let rgb = if (a - 1.0).abs() < 0.004 {
            format!("rgb({}, {}, {})", r, g, b)
        } else {
            format!("rgba({}, {}, {}, {:.2})", r, g, b, a)
        };

        let (h, s, l) = rgb_to_hsl(r, g, b);
        let hsl = if (a - 1.0).abs() < 0.004 {
            format!("hsl({:.0}, {:.1}%, {:.1}%)", h, s * 100.0, l * 100.0)
        } else {
            format!(
                "hsla({:.0}, {:.1}%, {:.1}%, {:.2})",
                h,
                s * 100.0,
                l * 100.0,
                a
            )
        };

        let (ok_l, ok_c, ok_h) = rgb_to_oklch(r, g, b);
        let oklch = if (a - 1.0).abs() < 0.004 {
            format!("oklch({:.2}% {:.4} {:.1})", ok_l * 100.0, ok_c, ok_h)
        } else {
            format!(
                "oklch({:.2}% {:.4} {:.1} / {:.2})",
                ok_l * 100.0,
                ok_c,
                ok_h,
                a
            )
        };

        Self {
            r,
            g,
            b,
            a,
            hex,
            rgb,
            hsl,
            oklch,
        }
    }
}

/// Detects HEX (#RGB, #RRGGBB, #RRGGBBAA), rgb()/rgba(), and hsl()/hsla() strings.
pub fn parse_color(input: &str) -> Option<ParsedColor> {
    let s = input.trim();
    if s.is_empty() || s.len() > 64 {
        return None;
    }

    if let Some(hex) = s.strip_prefix('#') {
        return parse_hex(hex);
    }

    let lower = s.to_ascii_lowercase();
    if let Some(inner) = lower
        .strip_prefix("rgb(")
        .or_else(|| lower.strip_prefix("rgba("))
        .and_then(|v| v.strip_suffix(')'))
    {
        return parse_rgb_inner(inner);
    }

    if let Some(inner) = lower
        .strip_prefix("hsl(")
        .or_else(|| lower.strip_prefix("hsla("))
        .and_then(|v| v.strip_suffix(')'))
    {
        return parse_hsl_inner(inner);
    }

    None
}

fn parse_hex(hex: &str) -> Option<ParsedColor> {
    if !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    match hex.len() {
        3 => {
            let r = u8::from_str_radix(&hex[0..1], 16).ok()? * 17;
            let g = u8::from_str_radix(&hex[1..2], 16).ok()? * 17;
            let b = u8::from_str_radix(&hex[2..3], 16).ok()? * 17;
            Some(ParsedColor::from_rgba(r, g, b, 1.0))
        }
        6 => {
            let r = u8::from_str_radix(&hex[0..2], 16).ok()?;
            let g = u8::from_str_radix(&hex[2..4], 16).ok()?;
            let b = u8::from_str_radix(&hex[4..6], 16).ok()?;
            Some(ParsedColor::from_rgba(r, g, b, 1.0))
        }
        8 => {
            let r = u8::from_str_radix(&hex[0..2], 16).ok()?;
            let g = u8::from_str_radix(&hex[2..4], 16).ok()?;
            let b = u8::from_str_radix(&hex[4..6], 16).ok()?;
            let a = u8::from_str_radix(&hex[6..8], 16).ok()? as f32 / 255.0;
            Some(ParsedColor::from_rgba(r, g, b, a))
        }
        _ => None,
    }
}

fn split_css_args(inner: &str) -> Vec<&str> {
    inner
        .split(|c: char| c == ',' || c == '/' || c.is_whitespace())
        .filter(|p| !p.is_empty())
        .collect()
}

fn parse_rgb_inner(inner: &str) -> Option<ParsedColor> {
    let parts = split_css_args(inner);
    if parts.len() != 3 && parts.len() != 4 {
        return None;
    }
    let r = parse_u8_channel(parts[0])?;
    let g = parse_u8_channel(parts[1])?;
    let b = parse_u8_channel(parts[2])?;
    let a = if parts.len() == 4 {
        parse_alpha(parts[3])?
    } else {
        1.0
    };
    Some(ParsedColor::from_rgba(r, g, b, a))
}

fn parse_u8_channel(s: &str) -> Option<u8> {
    if let Some(pct) = s.strip_suffix('%') {
        let v: f32 = pct.parse().ok()?;
        if !(0.0..=100.0).contains(&v) {
            return None;
        }
        Some(((v / 100.0) * 255.0).round() as u8)
    } else {
        let v: f32 = s.parse().ok()?;
        if !(0.0..=255.0).contains(&v) {
            return None;
        }
        Some(v.round() as u8)
    }
}

fn parse_alpha(s: &str) -> Option<f32> {
    if let Some(pct) = s.strip_suffix('%') {
        let v: f32 = pct.parse().ok()?;
        Some((v / 100.0).clamp(0.0, 1.0))
    } else {
        let v: f32 = s.parse().ok()?;
        Some(v.clamp(0.0, 1.0))
    }
}

fn parse_hsl_inner(inner: &str) -> Option<ParsedColor> {
    let parts = split_css_args(inner);
    if parts.len() != 3 && parts.len() != 4 {
        return None;
    }
    let h: f32 = parts[0].trim_end_matches("deg").parse().ok()?;
    let s: f32 = parts[1].strip_suffix('%')?.parse::<f32>().ok()? / 100.0;
    let l: f32 = parts[2].strip_suffix('%')?.parse::<f32>().ok()? / 100.0;
    let a = if parts.len() == 4 {
        parse_alpha(parts[3])?
    } else {
        1.0
    };
    let (r, g, b) = hsl_to_rgb(h.rem_euclid(360.0), s.clamp(0.0, 1.0), l.clamp(0.0, 1.0));
    Some(ParsedColor::from_rgba(r, g, b, a))
}

fn rgb_to_hsl(r: u8, g: u8, b: u8) -> (f32, f32, f32) {
    let rf = r as f32 / 255.0;
    let gf = g as f32 / 255.0;
    let bf = b as f32 / 255.0;
    let max = rf.max(gf).max(bf);
    let min = rf.min(gf).min(bf);
    let l = (max + min) * 0.5;
    let d = max - min;
    if d.abs() < 1e-6 {
        return (0.0, 0.0, l);
    }
    let s = if l > 0.5 {
        d / (2.0 - max - min)
    } else {
        d / (max + min)
    };
    let h = if (max - rf).abs() < 1e-6 {
        ((gf - bf) / d + if gf < bf { 6.0 } else { 0.0 }) * 60.0
    } else if (max - gf).abs() < 1e-6 {
        ((bf - rf) / d + 2.0) * 60.0
    } else {
        ((rf - gf) / d + 4.0) * 60.0
    };
    (h.rem_euclid(360.0), s, l)
}

fn hsl_to_rgb(h: f32, s: f32, l: f32) -> (u8, u8, u8) {
    let c = (1.0 - (2.0 * l - 1.0).abs()) * s;
    let x = c * (1.0 - ((h / 60.0) % 2.0 - 1.0).abs());
    let m = l - c * 0.5;
    let (r1, g1, b1) = match h {
        h if h < 60.0 => (c, x, 0.0),
        h if h < 120.0 => (x, c, 0.0),
        h if h < 180.0 => (0.0, c, x),
        h if h < 240.0 => (0.0, x, c),
        h if h < 300.0 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    (
        ((r1 + m) * 255.0).round() as u8,
        ((g1 + m) * 255.0).round() as u8,
        ((b1 + m) * 255.0).round() as u8,
    )
}

fn srgb_to_linear(c: f64) -> f64 {
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

/// Standard Bjorn Ottosson sRGB -> OKLCH conversion.
fn rgb_to_oklch(r: u8, g: u8, b: u8) -> (f64, f64, f64) {
    let lr = srgb_to_linear(r as f64 / 255.0);
    let lg = srgb_to_linear(g as f64 / 255.0);
    let lb = srgb_to_linear(b as f64 / 255.0);

    let l = (0.4122214708 * lr + 0.5363325363 * lg + 0.0514459929 * lb).cbrt();
    let m = (0.2119034982 * lr + 0.6806995451 * lg + 0.1073969566 * lb).cbrt();
    let s = (0.0883024619 * lr + 0.2817188376 * lg + 0.6299787005 * lb).cbrt();

    let ok_l = 0.2104542553 * l + 0.7936177850 * m - 0.0040720468 * s;
    let ok_a = 1.9779984951 * l - 2.4285922050 * m + 0.4505937099 * s;
    let ok_b = 0.0259040371 * l + 0.7827717662 * m - 0.8086757660 * s;

    let c = (ok_a * ok_a + ok_b * ok_b).sqrt();
    let mut h = ok_b.atan2(ok_a).to_degrees();
    if h < 0.0 {
        h += 360.0;
    }
    if c < 1e-5 {
        h = 0.0;
    }
    (ok_l.clamp(0.0, 1.0), c, h)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_hex_rgb_hsl_and_produces_oklch() {
        let c1 = parse_color("#ff6b6b").unwrap();
        assert_eq!(c1.hex, "#FF6B6B");
        assert_eq!(c1.rgb, "rgb(255, 107, 107)");
        assert!(c1.oklch.starts_with("oklch("));

        let c2 = parse_color("rgb(255, 107, 107)").unwrap();
        assert_eq!(c2.hex, "#FF6B6B");

        let c3 = parse_color("hsl(0, 100%, 71%)").unwrap();
        assert_eq!(c3.r, 255);
        assert!(parse_color("not a color").is_none());
    }
}
