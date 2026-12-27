CREATE TABLE node_inbounds (
    id                UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    node_id           UUID    NOT NULL REFERENCES nodes (id) ON DELETE CASCADE,
    tag               TEXT    NOT NULL CHECK (tag ~ '^[A-Za-z0-9._-]{1,64}$'),
    protocol          TEXT    NOT NULL CHECK (protocol IN ('vless','vmess','trojan','shadowsocks')),
    listen_addr       TEXT    NOT NULL DEFAULT '0.0.0.0',
    listen_port       INTEGER NOT NULL CHECK (listen_port BETWEEN 1 AND 65535),
    -- xray_common::types::inbound_settings::TransportSettings / StreamSecurity (Reality key sealed)
    transport         JSONB   NOT NULL DEFAULT '{"kind":"tcp"}'::jsonb,
    security          JSONB   NOT NULL DEFAULT '{"kind":"none"}'::jsonb,
    protocol_settings JSONB   NOT NULL DEFAULT '{}'::jsonb,
    sniffing          BOOLEAN NOT NULL DEFAULT TRUE,
    -- address clients/cascades use (bridges, CDN, port forwarding); default: node host / listen_port
    public_host       TEXT,
    public_port       INTEGER CHECK (public_port BETWEEN 1 AND 65535),
    remark            TEXT,
    enabled           BOOLEAN NOT NULL DEFAULT TRUE,
    created_at        TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at        TIMESTAMPTZ NOT NULL DEFAULT now(),
    UNIQUE (node_id, tag),
    UNIQUE (node_id, listen_port)
);

CREATE TABLE node_outbounds (
    id                UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    node_id           UUID NOT NULL REFERENCES nodes (id) ON DELETE CASCADE,
    tag               TEXT NOT NULL CHECK (tag ~ '^[A-Za-z0-9._-]{1,64}$'),
    kind              TEXT NOT NULL CHECK (kind IN ('freedom','blackhole','proxy','cascade')),
    -- proxy: raw xray outbound (without tag); cascade: credentials {"id"|"password","flow","method"}
    settings          JSONB NOT NULL DEFAULT '{}'::jsonb,
    -- cascade: the inbound (usually on another node) this outbound connects to
    target_inbound_id UUID REFERENCES node_inbounds (id) ON DELETE RESTRICT,
    enabled           BOOLEAN NOT NULL DEFAULT TRUE,
    created_at        TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at        TIMESTAMPTZ NOT NULL DEFAULT now(),
    UNIQUE (node_id, tag),
    CHECK ((kind = 'cascade') = (target_inbound_id IS NOT NULL))
);
CREATE INDEX node_outbounds_target ON node_outbounds (target_inbound_id);

-- History of compiled base configs; revision is monotonic per node.
CREATE TABLE node_config_revisions (
    node_id     UUID        NOT NULL REFERENCES nodes (id) ON DELETE CASCADE,
    revision    BIGINT      NOT NULL,
    sha256      TEXT        NOT NULL,
    config_json TEXT        NOT NULL,
    created_at  TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (node_id, revision)
);
