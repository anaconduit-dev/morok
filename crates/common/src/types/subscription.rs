string_enum! {
    /// Output format of `/s/{sub_token}`; also the target of `subscription_ua_rules`.
    pub enum ClientFormat {
        /// Browser landing page with QR code.
        Html => "html",
        /// Base64 list of share URIs (Happ, v2rayNG, Streisand, Shadowrocket).
        Base64Uri => "base64_uri",
        /// Mihomo / Clash / FlClash YAML.
        Mihomo => "mihomo",
        /// sing-box / SFA / SFI / Hiddify JSON.
        Singbox => "singbox",
    }
}
