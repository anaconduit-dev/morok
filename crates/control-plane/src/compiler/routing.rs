use super::models::{CompileError, RoutingRule};
use serde_json::{json, Value};
use std::collections::HashSet;

/// API rule first, then admin rules in order. Anything unmatched goes to the first outbound
/// (`direct`).
pub fn build(
    rules: &[RoutingRule],
    inbound_tags: &HashSet<&str>,
    outbound_tags: &HashSet<&str>,
) -> Result<Vec<Value>, CompileError> {
    let mut out = vec![json!({ "type": "field", "inboundTag": ["api-in"], "outboundTag": "api" })];
    for rule in rules {
        if !outbound_tags.contains(rule.outbound_tag.as_str()) {
            return Err(CompileError::UnknownOutbound(rule.outbound_tag.clone()));
        }
        if let Some(bad) = rule
            .inbound_tag
            .iter()
            .find(|t| !inbound_tags.contains(t.as_str()))
        {
            return Err(CompileError::UnknownInbound(bad.clone()));
        }
        let mut obj = json!({ "type": "field", "outboundTag": rule.outbound_tag });
        if !rule.inbound_tag.is_empty() {
            obj["inboundTag"] = json!(rule.inbound_tag);
        }
        if !rule.domain.is_empty() {
            obj["domain"] = json!(rule.domain);
        }
        if !rule.ip.is_empty() {
            obj["ip"] = json!(rule.ip);
        }
        out.push(obj);
    }
    Ok(out)
}
