//! The `curl | sudo bash` installer served at `/install/{token}`.
//!
//! Every interpolated value is single-quoted for the shell. The static parts (systemd unit and
//! default env file) are embedded from `deploy/` so they cannot drift from the repository.

use chrono::{DateTime, Utc};

const TEMPLATE: &str = r##"#!/usr/bin/env bash
# Xray Panel node installer. Generated for a single-use enrollment token (expires @EXPIRES@).
set -euo pipefail

TOKEN=@TOKEN@
ENDPOINTS=@ENDPOINTS@
AGENT_URL_TEMPLATE=@AGENT_URL@
AGENT_SHA256=@AGENT_SHA256@

if [ "$(id -u)" -ne 0 ]; then
  echo "Run as root (for example: curl ... | sudo bash)." >&2
  exit 1
fi
for bin in curl systemctl systemd-run install uname sha256sum mktemp; do
  command -v "$bin" >/dev/null 2>&1 || { echo "Missing required command: $bin" >&2; exit 1; }
done

ARCH="$(uname -m)"
case "$ARCH" in
  x86_64|aarch64) ;;
  *) echo "Unsupported architecture: $ARCH" >&2; exit 1 ;;
esac
AGENT_URL="${AGENT_URL_TEMPLATE//\{arch\}/$ARCH}"

TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT

echo "Downloading the node agent..."
curl -fsSL --proto '=https' --tlsv1.2 -o "$TMP/xray-node-agent" "$AGENT_URL"
if [ -n "$AGENT_SHA256" ]; then
  echo "$AGENT_SHA256  $TMP/xray-node-agent" | sha256sum -c - >/dev/null \
    || { echo "Checksum mismatch for the downloaded agent." >&2; exit 1; }
fi
install -m 0755 "$TMP/xray-node-agent" /usr/local/bin/xray-node-agent

install -d -m 0750 /etc/xray-node-agent
cat > /etc/xray-node-agent/panel-ca.crt <<'XRAY_PANEL_CA'
@CA@
XRAY_PANEL_CA
chmod 0644 /etc/xray-node-agent/panel-ca.crt

if [ ! -f /etc/xray-node-agent/agent.env ]; then
cat > /etc/xray-node-agent/agent.env <<'XRAY_AGENT_ENV'
@ENV@
XRAY_AGENT_ENV
chmod 0600 /etc/xray-node-agent/agent.env
fi

cat > /etc/systemd/system/xray-node-agent.service <<'XRAY_AGENT_UNIT'
@UNIT@
XRAY_AGENT_UNIT
systemctl daemon-reload

echo "Enrolling this node..."
systemd-run --wait --pipe --quiet \
  -p DynamicUser=yes -p StateDirectory=xray-node-agent \
  -p EnvironmentFile=/etc/xray-node-agent/agent.env \
  -p BindReadOnlyPaths=/etc/xray-node-agent/panel-ca.crt \
  /usr/local/bin/xray-node-agent enroll \
    --token "$TOKEN" --endpoint "$ENDPOINTS" --ca-cert-file /etc/xray-node-agent/panel-ca.crt

systemctl enable --now xray-node-agent
echo "Done. The node is enrolled and connecting to the panel."
echo "Next: install the Xray core from the panel (Nodes -> Update Xray core)."
"##;

const UNIT: &str = include_str!("../../../../deploy/systemd/xray-node-agent.service");
const AGENT_ENV: &str = include_str!("../../../../deploy/node-agent.env.example");

pub struct ScriptParams<'a> {
    pub token: &'a str,
    pub endpoints: &'a [String],
    pub ca_pem: &'a str,
    /// May contain `{arch}` (replaced by `uname -m` in the script).
    pub agent_url: &'a str,
    pub agent_sha256: Option<&'a str>,
    pub expires_at: DateTime<Utc>,
}

/// Single-quotes `s` for POSIX shells.
pub fn sh_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', r"'\''"))
}

/// `enr_` + 48 lowercase hex characters.
pub fn is_valid_token_shape(token: &str) -> bool {
    token.len() == 52
        && token.starts_with("enr_")
        && token[4..]
            .chars()
            .all(|c| c.is_ascii_digit() || ('a'..='f').contains(&c))
}

pub fn render(p: &ScriptParams<'_>) -> String {
    TEMPLATE
        .replace("@EXPIRES@", &p.expires_at.to_rfc3339())
        .replace("@TOKEN@", &sh_quote(p.token))
        .replace("@ENDPOINTS@", &sh_quote(&p.endpoints.join(",")))
        .replace("@AGENT_URL@", &sh_quote(p.agent_url))
        .replace("@AGENT_SHA256@", &sh_quote(p.agent_sha256.unwrap_or("")))
        .replace("@CA@", p.ca_pem.trim())
        .replace("@ENV@", AGENT_ENV.trim_end())
        .replace("@UNIT@", UNIT.trim_end())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn params<'a>(token: &'a str, endpoints: &'a [String]) -> ScriptParams<'a> {
        ScriptParams {
            token,
            endpoints,
            ca_pem: "-----BEGIN CERTIFICATE-----\nAAAA\n-----END CERTIFICATE-----",
            agent_url: "https://dl.example.com/xray-node-agent-{arch}",
            agent_sha256: None,
            expires_at: Utc::now(),
        }
    }

    #[test]
    fn quoting_neutralises_shell_metacharacters() {
        assert_eq!(sh_quote("abc"), "'abc'");
        assert_eq!(sh_quote("a'b"), r"'a'\''b'");
        assert_eq!(sh_quote("$(rm -rf /); `x`"), "'$(rm -rf /); `x`'");
    }

    #[test]
    fn token_shape() {
        let ok = format!("enr_{}", "0123456789abcdef".repeat(3));
        assert!(is_valid_token_shape(&ok));
        assert!(!is_valid_token_shape("enr_short"));
        assert!(!is_valid_token_shape(&format!("enr_{}", "G".repeat(48))));
        assert!(!is_valid_token_shape(&format!("xxx_{}", "a".repeat(48))));
    }

    #[test]
    fn rendered_script_is_complete_and_quoted() {
        let token = format!("enr_{}", "ab".repeat(24));
        let endpoints = vec![
            "panel.example.com:443".to_owned(),
            "203.0.113.5:443".to_owned(),
        ];
        let script = render(&params(&token, &endpoints));

        assert!(script.starts_with("#!/usr/bin/env bash"));
        assert!(script.contains(&format!("TOKEN='{token}'")));
        assert!(script.contains("ENDPOINTS='panel.example.com:443,203.0.113.5:443'"));
        assert!(
            script.contains("AGENT_URL_TEMPLATE='https://dl.example.com/xray-node-agent-{arch}'")
        );
        assert!(script.contains("AGENT_SHA256=''"));
        assert!(script.contains("-----BEGIN CERTIFICATE-----\nAAAA"));
        assert!(
            script.contains("ExecStart=/usr/local/bin/xray-node-agent run"),
            "unit is embedded"
        );
        assert!(script.contains("NODE_DATA_DIR"), "env example is embedded");
        for placeholder in [
            "@TOKEN@",
            "@ENDPOINTS@",
            "@AGENT_URL@",
            "@AGENT_SHA256@",
            "@CA@",
            "@ENV@",
            "@UNIT@",
            "@EXPIRES@",
        ] {
            assert!(
                !script.contains(placeholder),
                "{placeholder} left in script"
            );
        }
    }

    #[test]
    fn checksum_is_embedded_when_configured() {
        let token = format!("enr_{}", "ab".repeat(24));
        let mut p = params(&token, &[]);
        p.agent_sha256 = Some("ff".repeat(32).leak());
        assert!(render(&p).contains(&format!("AGENT_SHA256='{}'", "ff".repeat(32))));
    }
}
