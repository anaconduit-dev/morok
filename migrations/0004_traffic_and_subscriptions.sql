-- Daily buckets are UTC calendar days. billed_bytes = (up + down) * node.traffic_multiplier.
CREATE TABLE node_user_traffic_daily (
    node_id        UUID   NOT NULL REFERENCES nodes (id) ON DELETE CASCADE,
    user_id        UUID   NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    day            DATE   NOT NULL,
    uplink_bytes   BIGINT NOT NULL DEFAULT 0,
    downlink_bytes BIGINT NOT NULL DEFAULT 0,
    billed_bytes   BIGINT NOT NULL DEFAULT 0,
    PRIMARY KEY (node_id, user_id, day)
);
CREATE INDEX node_user_traffic_daily_day ON node_user_traffic_daily (day);

-- De-duplication of agent traffic batches (retransmits after a lost ack).
-- The window is part of the key so a re-installed agent that restarts batch ids is not dropped.
CREATE TABLE node_traffic_batches_seen (
    node_id      UUID        NOT NULL REFERENCES nodes (id) ON DELETE CASCADE,
    batch_id     BIGINT      NOT NULL,
    window_start BIGINT      NOT NULL,
    window_end   BIGINT      NOT NULL,
    received_at  TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (node_id, batch_id, window_start, window_end)
);
CREATE INDEX node_traffic_batches_seen_received ON node_traffic_batches_seen (received_at);

CREATE TABLE subscription_settings (
    id                          SMALLINT PRIMARY KEY DEFAULT 1 CHECK (id = 1),
    brand_name                  TEXT    NOT NULL DEFAULT 'Xray Panel',
    support_url                 TEXT,
    app_links                   JSONB   NOT NULL DEFAULT '{}'::jsonb,   -- happ / hiddify / v2rayng install links
    singbox_template            TEXT,                                    -- JSON with routing rules
    mihomo_template             TEXT,                                    -- YAML with routing rules
    profile_update_interval_h   INTEGER NOT NULL DEFAULT 12 CHECK (profile_update_interval_h > 0),
    custom_headers              JSONB   NOT NULL DEFAULT '{}'::jsonb,   -- applied to every VPN-client response
    updated_at                  TIMESTAMPTZ NOT NULL DEFAULT now()
);
INSERT INTO subscription_settings (id) VALUES (1);

CREATE TABLE subscription_ua_rules (
    id          UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    priority    INTEGER NOT NULL DEFAULT 100,                 -- lower first
    match_kind  TEXT    NOT NULL CHECK (match_kind IN ('exact','contains','regex')),
    pattern     TEXT    NOT NULL,
    format      TEXT    NOT NULL CHECK (format IN ('html','base64_uri','mihomo','singbox')),
    template    TEXT,                                          -- optional template override
    headers     JSONB   NOT NULL DEFAULT '{}'::jsonb,         -- extra response headers
    enabled     BOOLEAN NOT NULL DEFAULT TRUE,
    created_at  TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX subscription_ua_rules_priority ON subscription_ua_rules (priority) WHERE enabled;

CREATE TABLE subscription_access_logs (
    id           BIGSERIAL PRIMARY KEY,
    user_id      UUID REFERENCES users (id) ON DELETE SET NULL,
    token_prefix TEXT        NOT NULL,                        -- first chars only, never the full token
    ip           TEXT,
    user_agent   TEXT,
    format       TEXT,
    status_code  INTEGER     NOT NULL,
    created_at   TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX subscription_access_logs_created ON subscription_access_logs (created_at);
CREATE INDEX subscription_access_logs_user ON subscription_access_logs (user_id, created_at);
