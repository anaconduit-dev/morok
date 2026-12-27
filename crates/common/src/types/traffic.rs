//! Parsing of Xray stat counter names.

use crate::consts::USER_STAT_PREFIX;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    Uplink,
    Downlink,
}

/// Parses `user>>>{email}>>>traffic>>>uplink|downlink`.
pub fn parse_user_traffic_stat(name: &str) -> Option<(&str, Direction)> {
    let mut parts = name.split(">>>");
    if parts.next()? != "user" {
        return None;
    }
    let email = parts.next().filter(|e| !e.is_empty())?;
    if parts.next()? != "traffic" {
        return None;
    }
    let direction = match parts.next()? {
        "uplink" => Direction::Uplink,
        "downlink" => Direction::Downlink,
        _ => return None,
    };
    parts.next().is_none().then_some((email, direction))
}

/// Counter name for one user/direction, e.g. for `GetStats`.
pub fn user_traffic_stat_name(email: &str, direction: Direction) -> String {
    let dir = match direction {
        Direction::Uplink => "uplink",
        Direction::Downlink => "downlink",
    };
    format!("{USER_STAT_PREFIX}{email}>>>traffic>>>{dir}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse() {
        assert_eq!(
            parse_user_traffic_stat("user>>>u-1>>>traffic>>>uplink"),
            Some(("u-1", Direction::Uplink))
        );
        assert_eq!(
            parse_user_traffic_stat("user>>>a@b.c>>>traffic>>>downlink"),
            Some(("a@b.c", Direction::Downlink))
        );
        assert_eq!(
            parse_user_traffic_stat("inbound>>>x>>>traffic>>>uplink"),
            None
        );
        assert_eq!(
            parse_user_traffic_stat("user>>>u>>>traffic>>>sideways"),
            None
        );
        assert_eq!(
            parse_user_traffic_stat("user>>>u>>>traffic>>>uplink>>>x"),
            None
        );
        assert_eq!(parse_user_traffic_stat("user>>>>>>traffic>>>uplink"), None);
    }

    #[test]
    fn name_round_trip() {
        let n = user_traffic_stat_name("u-9", Direction::Downlink);
        assert_eq!(
            parse_user_traffic_stat(&n),
            Some(("u-9", Direction::Downlink))
        );
    }
}
