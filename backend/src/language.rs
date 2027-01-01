//! Language resolution and validation.
//!
//! The app owns every translation catalog and renders
//! every display string. The backend keeps only the
//! supported language list and the resolution rules:
//! the user language preference, the settings answer,
//! and the email language need them. Resolution order:
//! an explicit choice stored in a cookie, the
//! browser's Accept-Language, English.

pub const SUPPORTED_LANGS: [&str; 6] = ["en", "it", "es", "fr", "de", "pt"];

pub fn lang_supported(lang: &str) -> bool {
    SUPPORTED_LANGS.contains(&lang)
}

/// The best supported language of an Accept-Language
/// header, or "" when it names none of them.
pub fn accept_language(header: &str) -> String {
    let mut prefs: Vec<(String, f64)> = Vec::new();
    for part in header.split(',') {
        let part = part.trim();
        if part.is_empty() {
            continue;
        }
        let (tag, q) = match part.split_once(';') {
            Some((tag, params)) => {
                let mut q = 1.0;
                for param in params.split(';') {
                    let param = param.trim();
                    if let Some(v) = param.strip_prefix("q=")
                        && let Ok(parsed) = v.parse::<f64>()
                    {
                        q = parsed;
                    }
                }
                (tag.trim(), q)
            }
            None => (part, 1.0),
        };
        let primary = tag.split('-').next().unwrap_or("").to_lowercase();
        if lang_supported(&primary) {
            prefs.push((primary, q));
        }
    }
    prefs.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
    prefs
        .into_iter()
        .next()
        .map(|(lang, _)| lang)
        .unwrap_or_default()
}

/// Resolve the language of a request from its lang
/// cookie value and its Accept-Language header.
pub fn lang_for(cookie_lang: Option<&str>, accept: Option<&str>) -> String {
    if let Some(value) = cookie_lang
        && lang_supported(value)
    {
        return value.to_string();
    }
    if let Some(header) = accept {
        let lang = accept_language(header);
        if !lang.is_empty() {
            return lang;
        }
    }
    "en".to_string()
}

/// The explicit choice stored in the cookie, or "auto"
/// when detection is in charge.
pub fn lang_choice(cookie_lang: Option<&str>) -> String {
    match cookie_lang {
        Some(value) if lang_supported(value) => value.to_string(),
        _ => "auto".to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accept_language_prefers_higher_q() {
        assert_eq!(accept_language("fr;q=0.8, it;q=0.9"), "it");
        assert_eq!(accept_language("fr-CA, fr;q=0.8, it;q=0.9"), "fr");
        assert_eq!(accept_language("xx, yy;q=0.5"), "");
        assert_eq!(accept_language(""), "");
    }

    #[test]
    fn lang_resolution_order() {
        assert_eq!(lang_for(Some("de"), Some("it")), "de");
        assert_eq!(lang_for(Some("xx"), Some("it")), "it");
        assert_eq!(lang_for(None, None), "en");
        assert_eq!(lang_choice(Some("pt")), "pt");
        assert_eq!(lang_choice(None), "auto");
    }

    #[test]
    fn accept_language_param_edges() {
        assert_eq!(accept_language("en;q=abc"), "en");
        assert_eq!(accept_language("it;level=1"), "it");
        assert_eq!(accept_language(" , en"), "en");
    }

    #[test]
    fn lang_fallbacks_reach_english() {
        assert_eq!(lang_for(Some("xx"), None), "en");
        assert_eq!(lang_for(None, Some("xx")), "en");
        assert_eq!(lang_for(None, Some("de")), "de");
        assert_eq!(lang_choice(Some("xx")), "auto");
    }

    #[test]
    fn supported_langs_are_the_six_catalogs() {
        for lang in SUPPORTED_LANGS {
            assert!(lang_supported(lang));
        }
        assert!(!lang_supported("xx"));
        assert!(!lang_supported("auto"));
    }
}
