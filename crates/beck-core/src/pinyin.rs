use pinyin::ToPinyin;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShuangpinScheme {
    Xiaohe,
    Microsoft,
    None,
}

impl ShuangpinScheme {
    pub fn from_config(s: &str) -> Self {
        match s.to_ascii_lowercase().as_str() {
            "microsoft" | "ms" => Self::Microsoft,
            "none" | "off" => Self::None,
            _ => Self::Xiaohe,
        }
    }
}

/// Precomputed searchable forms: raw + full pinyin + initials + shuangpin (DESIGN.md Section 3.1).
#[derive(Debug, Clone, Default)]
pub struct SearchIndexText {
    pub raw: String,
    pub full_pinyin: String,
    pub initials: String,
    pub shuangpin: String,
}

impl SearchIndexText {
    pub fn build(input: &str, scheme: ShuangpinScheme) -> Self {
        let raw = input.to_string();
        if input.is_ascii() {
            return Self {
                raw,
                full_pinyin: String::new(),
                initials: String::new(),
                shuangpin: String::new(),
            };
        }

        let mut full = String::with_capacity(input.len() * 2);
        let mut initials = String::with_capacity(input.len());
        let mut shuangpin = String::with_capacity(input.len() * 2);

        for ch in input.chars() {
            if let Some(py) = ch.to_pinyin() {
                let plain = py.plain();
                full.push_str(plain);
                if let Some(first) = plain.chars().next() {
                    initials.push(first);
                }
                if scheme != ShuangpinScheme::None {
                    shuangpin.push_str(&syllable_to_shuangpin(plain, scheme));
                }
            } else if ch.is_alphanumeric() {
                let lc = ch.to_ascii_lowercase();
                full.push(lc);
                initials.push(lc);
                if scheme != ShuangpinScheme::None {
                    shuangpin.push(lc);
                }
            }
        }

        Self {
            raw,
            full_pinyin: full,
            initials,
            shuangpin,
        }
    }
}

/// Converts a plain pinyin syllable (no tone) into Xiaohe or Microsoft Shuangpin 2-letter code.
pub fn syllable_to_shuangpin(syllable: &str, scheme: ShuangpinScheme) -> String {
    let s = syllable.to_ascii_lowercase();
    if s.is_empty() {
        return String::new();
    }

    // Zero-initial syllables
    match s.as_str() {
        "a" => return "aa".into(),
        "o" => return "oo".into(),
        "e" => return "ee".into(),
        "ai" => return if scheme == ShuangpinScheme::Xiaohe { "ai".into() } else { "ol".into() },
        "an" => return if scheme == ShuangpinScheme::Xiaohe { "an".into() } else { "oj".into() },
        "ang" => return if scheme == ShuangpinScheme::Xiaohe { "ah".into() } else { "oh".into() },
        "ao" => return if scheme == ShuangpinScheme::Xiaohe { "ao".into() } else { "ok".into() },
        "ei" => return if scheme == ShuangpinScheme::Xiaohe { "ei".into() } else { "oz".into() },
        "en" => return if scheme == ShuangpinScheme::Xiaohe { "en".into() } else { "of".into() },
        "eng" => return if scheme == ShuangpinScheme::Xiaohe { "eg".into() } else { "og".into() },
        "er" => return if scheme == ShuangpinScheme::Xiaohe { "er".into() } else { "or".into() },
        "ou" => return if scheme == ShuangpinScheme::Xiaohe { "ou".into() } else { "ob".into() },
        _ => {}
    }

    let (init_key, final_part) = if let Some(rest) = s.strip_prefix("zh") {
        ('v', rest)
    } else if let Some(rest) = s.strip_prefix("ch") {
        ('i', rest)
    } else if let Some(rest) = s.strip_prefix("sh") {
        ('u', rest)
    } else {
        let mut chars = s.chars();
        let first = chars.next().unwrap_or('a');
        (first, chars.as_str())
    };

    let final_key = match scheme {
        ShuangpinScheme::Xiaohe => xiaohe_final(final_part),
        ShuangpinScheme::Microsoft => microsoft_final(final_part),
        ShuangpinScheme::None => return s,
    };

    let mut out = String::with_capacity(2);
    out.push(init_key);
    out.push(final_key);
    out
}

fn xiaohe_final(f: &str) -> char {
    match f {
        "a" => 'a',
        "o" | "uo" => 'o',
        "e" => 'e',
        "i" => 'i',
        "u" => 'u',
        "v" | "ui" => 'v',
        "iu" => 'q',
        "ei" => 'w',
        "uan" => 'r',
        "ue" | "ve" => 't',
        "un" => 'y',
        "ie" => 'p',
        "ong" | "iong" => 's',
        "ai" => 'd',
        "en" => 'f',
        "eng" => 'g',
        "ang" => 'h',
        "an" => 'j',
        "uai" | "ing" => 'k',
        "uang" | "iang" => 'l',
        "ou" => 'z',
        "ia" | "ua" => 'x',
        "ao" => 'c',
        "in" => 'b',
        "iao" => 'n',
        "ian" => 'm',
        _ => f.chars().next().unwrap_or('a'),
    }
}

fn microsoft_final(f: &str) -> char {
    match f {
        "a" => 'a',
        "o" | "uo" => 'o',
        "e" => 'e',
        "i" => 'i',
        "u" => 'u',
        "ui" => 'v',
        "iu" => 'q',
        "ia" | "ua" => 'w',
        "uan" | "er" => 'r',
        "ue" | "ve" => 't',
        "uai" | "v" => 'y',
        "un" => 'p',
        "ong" | "iong" => 's',
        "uang" | "iang" => 'd',
        "en" => 'f',
        "eng" => 'g',
        "ang" => 'h',
        "an" => 'j',
        "ao" => 'k',
        "ai" => 'l',
        "ei" => 'z',
        "ie" => 'x',
        "iao" => 'c',
        "ou" => 'b',
        "in" => 'n',
        "ian" => 'm',
        "ing" => ';',
        _ => f.chars().next().unwrap_or('a'),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_full_initials_and_xiaohe_shuangpin() {
        let idx = SearchIndexText::build("微信", ShuangpinScheme::Xiaohe);
        assert_eq!(idx.full_pinyin, "weixin");
        assert_eq!(idx.initials, "wx");
        assert_eq!(idx.shuangpin, "wwxb");
    }
}
