//! ClearURLs, as Gravecord ports Vencord's plugin (`src/plugins/clearURLs`,
//! GPL-3.0-or-later): the ClearURLs project's rules (`ClearURLs/Rules`,
//! `data.min.json`, LGPL-3.0), bundled as `assets/plugins/clearurls-rules.json`,
//! take tracking parameters out of the links in a message as it's sent or
//! edited, after `links::without_tracking`'s own short list.
//!
//! Nothing is compiled until a sent link still has a query: most messages
//! never pay for the rules, and a session pays once.
//!
//! As the ClearURLs extension tests them, a rule matches a whole parameter
//! name (`^rule$`); Vencord tests it anywhere, so Amazon's `th` also took
//! `width` and `depth`.

use std::{borrow::Cow, sync::OnceLock};

use regex::{Regex, RegexBuilder};

const RULES_JSON: &str = include_str!("../../../assets/plugins/clearurls-rules.json");

struct Provider {
    url_pattern: Regex,
    exceptions: Vec<Regex>,
    rules: Vec<Regex>,
    raw_rules: Vec<Regex>,
}

fn compile(pattern: &str) -> Option<Regex> {
    RegexBuilder::new(pattern)
        .case_insensitive(true)
        .build()
        .ok()
}

fn list(provider: &serde_json::Value, field: &str, anchored: bool) -> Vec<Regex> {
    let Some(rules) = provider.get(field).and_then(serde_json::Value::as_array) else {
        return Vec::new();
    };
    rules
        .iter()
        .filter_map(serde_json::Value::as_str)
        .filter_map(|rule| {
            if anchored {
                compile(&format!("^(?:{rule})$"))
            } else {
                compile(rule)
            }
        })
        .collect()
}

fn providers() -> &'static [Provider] {
    static PROVIDERS: OnceLock<Vec<Provider>> = OnceLock::new();
    PROVIDERS.get_or_init(|| {
        let Ok(data) = serde_json::from_str::<serde_json::Value>(RULES_JSON) else {
            return Vec::new();
        };
        let Some(providers) = data.get("providers").and_then(|value| value.as_object()) else {
            return Vec::new();
        };
        providers
            .values()
            .filter_map(|provider| {
                Some(Provider {
                    url_pattern: compile(provider.get("urlPattern")?.as_str()?)?,
                    exceptions: list(provider, "exceptions", false),
                    rules: list(provider, "rules", true),
                    raw_rules: list(provider, "rawRules", false),
                })
            })
            .collect()
    })
}

/// `link` as it's sent: `None` when no rule takes anything out.
fn clean_url(link: &str) -> Option<String> {
    let mut url = url::Url::parse(link).ok()?;
    url.query_pairs().next()?;
    let mut changed = false;
    for provider in providers() {
        let href = url.as_str();
        if !provider.url_pattern.is_match(href)
            || provider.exceptions.iter().any(|exception| exception.is_match(href))
        {
            continue;
        }
        let pairs: Vec<(String, String)> = url
            .query_pairs()
            .map(|(key, value)| (key.into_owned(), value.into_owned()))
            .collect();
        let kept: Vec<&(String, String)> = pairs
            .iter()
            .filter(|(key, _)| !provider.rules.iter().any(|rule| rule.is_match(key)))
            .collect();
        if kept.len() != pairs.len() {
            changed = true;
            if kept.is_empty() {
                url.set_query(None);
            } else {
                url.query_pairs_mut()
                    .clear()
                    .extend_pairs(kept.iter().map(|(key, value)| (key, value)));
            }
        }
        // A raw rule takes its first match out of the whole address.
        let mut cleaned = Cow::Borrowed(url.as_str());
        for raw in &provider.raw_rules {
            if let Some(range) = raw.find(&cleaned).map(|found| found.range()) {
                cleaned.to_mut().replace_range(range, "");
            }
        }
        if let Cow::Owned(cleaned) = cleaned
            && let Ok(parsed) = url::Url::parse(&cleaned)
        {
            url = parsed;
            changed = true;
        }
    }
    changed.then(|| url.into())
}

/// `text` with every link cleaned by the rules; borrowed when no link has
/// a query, so the rules aren't read.
pub fn clean(text: &str) -> Cow<'_, str> {
    static LINK: OnceLock<Regex> = OnceLock::new();
    if !(text.contains("http://") || text.contains("https://")) || !text.contains('?') {
        return Cow::Borrowed(text);
    }
    let link = LINK.get_or_init(|| {
        Regex::new(r#"https?://[^\s<]+[^<.,:;"'>)|\]\s]"#).expect("the link pattern compiles")
    });
    let mut out = String::new();
    let mut copied = 0;
    for found in link.find_iter(text) {
        if !found.as_str().contains('?') {
            continue;
        }
        let Some(clean) = clean_url(found.as_str()) else {
            continue;
        };
        out.push_str(&text[copied..found.start()]);
        out.push_str(&clean);
        copied = found.end();
    }
    if copied == 0 {
        return Cow::Borrowed(text);
    }
    out.push_str(&text[copied..]);
    Cow::Owned(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_bundled_provider_compiles() {
        let data: serde_json::Value = serde_json::from_str(RULES_JSON).unwrap();
        let count = data["providers"].as_object().unwrap().len();
        assert!(count > 150, "{count} providers");
        assert_eq!(providers().len(), count, "a provider's pattern did not compile");
    }

    #[test]
    fn tracking_parameters_go_and_the_rest_stay() {
        assert_eq!(
            clean("see https://www.amazon.com/dp/B0?ref_=nav now"),
            "see https://www.amazon.com/dp/B0 now"
        );
        assert_eq!(
            clean("https://example.com/page?id=7&utm_source=news"),
            "https://example.com/page?id=7"
        );
    }

    #[test]
    fn text_without_tracked_links_is_borrowed() {
        for text in [
            "no links here?",
            "https://example.com",
            "https://example.com/a?b=1",
            "https://example.com/?q=%20x+y",
        ] {
            assert!(matches!(clean(text), Cow::Borrowed(_)), "{text}");
        }
    }
}
