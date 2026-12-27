//! Which format a client gets: explicit User-Agent rules first, then built-in detection.

use super::model::UaRule;
use regex::RegexBuilder;
use xray_common::types::ClientFormat;

const MIHOMO: &[&str] = &["mihomo", "clash", "flclash", "stash"];
const SINGBOX: &[&str] = &["sing-box", "singbox", "hiddify"];
/// Clients whose UA starts with a short product token (`SFA/1.8.0`).
const SINGBOX_PREFIX: &[&str] = &["sfa/", "sfi/", "sfm/", "sft/"];
const URI_CLIENTS: &[&str] = &[
    "happ",
    "v2rayng",
    "v2rayn",
    "streisand",
    "shadowrocket",
    "nekobox",
    "nekoray",
    "v2box",
    "foxray",
];

/// Built-in auto-detection from `User-Agent` and `Accept`.
pub fn detect_format(user_agent: &str, accept: &str) -> ClientFormat {
    let ua = user_agent.to_ascii_lowercase();
    if MIHOMO.iter().any(|n| ua.contains(n)) {
        return ClientFormat::Mihomo;
    }
    if SINGBOX.iter().any(|n| ua.contains(n)) || SINGBOX_PREFIX.iter().any(|p| ua.starts_with(p)) {
        return ClientFormat::Singbox;
    }
    if URI_CLIENTS.iter().any(|n| ua.contains(n)) {
        return ClientFormat::Base64Uri;
    }
    if accept.to_ascii_lowercase().contains("text/html") {
        return ClientFormat::Html;
    }
    ClientFormat::Base64Uri
}

pub fn rule_matches(rule: &UaRule, user_agent: &str) -> bool {
    match rule.match_kind.as_str() {
        "exact" => user_agent.eq_ignore_ascii_case(&rule.pattern),
        "contains" => user_agent
            .to_ascii_lowercase()
            .contains(&rule.pattern.to_ascii_lowercase()),
        "regex" => RegexBuilder::new(&rule.pattern)
            .case_insensitive(true)
            .size_limit(1 << 20)
            .build()
            .is_ok_and(|re| re.is_match(user_agent)),
        _ => false,
    }
}

/// `rules` must already be ordered by priority.
pub fn first_matching<'a>(rules: &'a [UaRule], user_agent: &str) -> Option<&'a UaRule> {
    rules.iter().find(|r| rule_matches(r, user_agent))
}

/// Used when saving a rule.
pub fn validate_pattern(kind: &str, pattern: &str) -> Result<(), String> {
    if pattern.is_empty() || pattern.len() > 200 {
        return Err("pattern must be 1-200 characters".into());
    }
    match kind {
        "exact" | "contains" => Ok(()),
        "regex" => RegexBuilder::new(pattern)
            .size_limit(1 << 20)
            .build()
            .map(|_| ())
            .map_err(|e| format!("invalid regular expression: {e}")),
        other => Err(format!(
            "match_kind must be exact, contains or regex (got {other:?})"
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Map;
    use uuid::Uuid;

    fn rule(kind: &str, pattern: &str, format: ClientFormat) -> UaRule {
        UaRule {
            id: Uuid::new_v4(),
            priority: 100,
            match_kind: kind.into(),
            pattern: pattern.into(),
            format,
            template: None,
            headers: Map::new(),
        }
    }

    #[test]
    fn builtin_detection() {
        let d = |ua: &str, accept: &str| detect_format(ua, accept);
        assert_eq!(d("clash.meta/1.18", "*/*"), ClientFormat::Mihomo);
        assert_eq!(d("FlClash/0.8.0 clash-verge", "*/*"), ClientFormat::Mihomo);
        assert_eq!(d("mihomo/1.19", ""), ClientFormat::Mihomo);
        assert_eq!(d("sing-box 1.10.1", ""), ClientFormat::Singbox);
        assert_eq!(d("SFA/1.9.0 (build 1)", ""), ClientFormat::Singbox);
        assert_eq!(d("HiddifyNext/2.0.5", ""), ClientFormat::Singbox);
        assert_eq!(d("Happ/1.5.0/ios", "*/*"), ClientFormat::Base64Uri);
        assert_eq!(d("v2rayNG/1.8.5", "*/*"), ClientFormat::Base64Uri);
        assert_eq!(
            d("Shadowrocket/2070 CFNetwork/1494", "*/*"),
            ClientFormat::Base64Uri
        );
        assert_eq!(
            d(
                "Mozilla/5.0 (X11; Linux)",
                "text/html,application/xhtml+xml"
            ),
            ClientFormat::Html
        );
        assert_eq!(d("curl/8.5.0", "*/*"), ClientFormat::Base64Uri);
        // A browser UA must not be mistaken for a short product token.
        assert_eq!(d("Mozilla/5.0 transfi", "text/html"), ClientFormat::Html);
    }

    #[test]
    fn rules_match_in_all_modes() {
        assert!(rule_matches(
            &rule("exact", "HAPP/1.0", ClientFormat::Base64Uri),
            "happ/1.0"
        ));
        assert!(!rule_matches(
            &rule("exact", "happ", ClientFormat::Base64Uri),
            "happ/1.0"
        ));
        assert!(rule_matches(
            &rule("contains", "MyClient", ClientFormat::Mihomo),
            "x myclient/2"
        ));
        assert!(rule_matches(
            &rule("regex", r"^my(client|app)/\d+", ClientFormat::Singbox),
            "MyApp/12"
        ));
        assert!(
            !rule_matches(&rule("regex", "(unclosed", ClientFormat::Singbox), "x"),
            "bad regex never matches"
        );
        assert!(!rule_matches(&rule("weird", "x", ClientFormat::Html), "x"));
    }

    #[test]
    fn first_rule_wins() {
        let rules = vec![
            rule("contains", "happ", ClientFormat::Singbox),
            rule("contains", "happ", ClientFormat::Mihomo),
        ];
        assert_eq!(
            first_matching(&rules, "Happ/1").unwrap().format,
            ClientFormat::Singbox
        );
        assert!(first_matching(&rules, "other").is_none());
    }

    #[test]
    fn pattern_validation() {
        assert!(validate_pattern("regex", "^a+$").is_ok());
        assert!(validate_pattern("regex", "(").is_err());
        assert!(validate_pattern("contains", "").is_err());
        assert!(validate_pattern("nope", "x").is_err());
        assert!(validate_pattern("exact", &"x".repeat(201)).is_err());
    }
}
