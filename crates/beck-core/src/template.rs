use crate::platform_api::HarvestedContext;
use chrono::{Duration, Local};
use std::collections::HashMap;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RenderedTemplate {
    pub text: String,
    /// Number of Left Arrow keystrokes needed after injection to place caret at `{{cursor}}`.
    pub cursor_left_steps: usize,
}

/// Extracts ordered unique manual parameter slot names from a template.
/// Built-in variables (`clipboard`, `selection`, `date`, `cursor`, `input`) are excluded.
pub fn extract_arg_slots(template: &str) -> Vec<String> {
    let mut slots = Vec::new();
    let mut rest = template;
    while let Some(start) = rest.find("{{") {
        let after = &rest[start + 2..];
        let Some(end) = after.find("}}") else {
            break;
        };
        let token = after[..end].trim();
        rest = &after[end + 2..];

        if let Some(arg_name) = token.strip_prefix("arg:") {
            let name = arg_name.trim().to_string();
            if !name.is_empty() && !slots.contains(&name) {
                slots.push(name);
            }
        } else if !is_builtin_placeholder(token) && !token.is_empty() {
            let name = token.to_string();
            if !slots.contains(&name) {
                slots.push(name);
            }
        }
    }
    slots
}

fn is_builtin_placeholder(token: &str) -> bool {
    token == "clipboard"
        || token == "selection"
        || token == "cursor"
        || token == "input"
        || token == "date"
        || token.starts_with("date:")
}

/// Expands all built-in and manual placeholders, returning rendered text + cursor offset.
pub fn render_template(
    template: &str,
    ctx: &HarvestedContext,
    manual_args: &HashMap<String, String>,
    input_override: Option<&str>,
) -> RenderedTemplate {
    let mut out = String::with_capacity(template.len() + 32);
    let mut cursor_char_pos: Option<usize> = None;
    let mut rest = template;

    while let Some(start) = rest.find("{{") {
        out.push_str(&rest[..start]);
        let after = &rest[start + 2..];
        let Some(end) = after.find("}}") else {
            out.push_str("{{");
            rest = after;
            break;
        };
        let token = after[..end].trim();
        rest = &after[end + 2..];

        match token {
            "cursor" => {
                if cursor_char_pos.is_none() {
                    cursor_char_pos = Some(out.chars().count());
                }
            }
            "clipboard" => {
                if let Some(ref cb) = ctx.clipboard_text {
                    out.push_str(cb);
                }
            }
            "selection" => {
                if let Some(ref sel) = ctx.selected_text {
                    out.push_str(sel);
                }
            }
            "input" => {
                if let Some(inp) = input_override {
                    out.push_str(inp);
                } else if let Some(ref sel) = ctx.selected_text {
                    out.push_str(sel);
                } else if let Some(ref cb) = ctx.clipboard_text {
                    out.push_str(cb);
                }
            }
            "date" => {
                out.push_str(&Local::now().format("%Y-%m-%d").to_string());
            }
            _ if token.starts_with("date:") => {
                out.push_str(&render_date_placeholder(&token[5..]));
            }
            _ => {
                let key = token.strip_prefix("arg:").unwrap_or(token).trim();
                if let Some(val) = manual_args.get(key) {
                    out.push_str(val);
                }
            }
        }
    }
    out.push_str(rest);

    let total_chars = out.chars().count();
    let cursor_left_steps = cursor_char_pos
        .map(|pos| total_chars.saturating_sub(pos))
        .unwrap_or(0);

    RenderedTemplate {
        text: out,
        cursor_left_steps,
    }
}

/// Supports `{{date:%Y-%m-%d}}`, `{{date:+1d:%Y-%m-%d}}`, `{{date:-2h:%H:%M}}`.
fn render_date_placeholder(spec: &str) -> String {
    let mut dt = Local::now();
    let fmt = if spec.starts_with('+') || spec.starts_with('-') {
        let (offset_str, rest_fmt) = match spec.split_once(':') {
            Some((o, f)) => (o.trim(), f.trim()),
            None => (spec.trim(), "%Y-%m-%d"),
        };
        if let Some(delta) = parse_date_offset(offset_str) {
            dt += delta;
        }
        rest_fmt
    } else {
        spec.trim()
    };
    let fmt = if fmt.is_empty() { "%Y-%m-%d" } else { fmt };
    dt.format(fmt).to_string()
}

fn parse_date_offset(s: &str) -> Option<Duration> {
    let sign = if s.starts_with('-') { -1 } else { 1 };
    let body = s.trim_start_matches(&['+', '-'][..]);
    if body.len() < 2 {
        return None;
    }
    let unit = body.chars().last()?;
    let n: i64 = body[..body.len() - 1].parse().ok()?;
    let val = n * sign;
    match unit {
        'd' | 'D' => Some(Duration::days(val)),
        'h' | 'H' => Some(Duration::hours(val)),
        'm' | 'M' => Some(Duration::minutes(val)),
        'w' | 'W' => Some(Duration::weeks(val)),
        's' | 'S' => Some(Duration::seconds(val)),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_slots_and_computes_cursor_backtrack() {
        let tpl = "```{{lang}}\n{{cursor}}\n```";
        assert_eq!(extract_arg_slots(tpl), vec!["lang"]);

        let mut args = HashMap::new();
        args.insert("lang".into(), "rust".into());
        let ctx = HarvestedContext {
            clipboard_text: Some("CLIP".into()),
            selected_text: Some("SEL".into()),
            ..Default::default()
        };
        let rendered = render_template(tpl, &ctx, &args, None);
        assert_eq!(rendered.text, "```rust\n\n```");
        assert_eq!(rendered.cursor_left_steps, 4); // "\n```"

        let date_res = render_template("{{date:+1d:%Y-%m-%d}} {{clipboard}}", &ctx, &args, None);
        assert!(date_res.text.ends_with(" CLIP"));
        assert_eq!(date_res.text.len(), 15);
    }
}
