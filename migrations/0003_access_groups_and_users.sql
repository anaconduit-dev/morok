CREATE TABLE access_groups (
    id          UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    name        TEXT NOT NULL UNIQUE CHECK (length(name) BETWEEN 1 AND 64),
    description TEXT,
    created_at  TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE TABLE access_group_inbounds (
    group_id   UUID NOT NULL REFERENCES access_groups (id) ON DELETE CASCADE,
    inbound_id UUID NOT NULL REFERENCES node_inbounds (id) ON DELETE CASCADE,
    PRIMARY KEY (group_id, inbound_id)
);
CREATE INDEX access_group_inbounds_inbound ON access_group_inbounds (inbound_id);

CREATE TABLE users (
    id                  UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    username            TEXT   NOT NULL UNIQUE CHECK (length(username) BETWEEN 1 AND 64),
    -- Xray "email" identifier; also the key of traffic counters
    xray_email          TEXT   NOT NULL UNIQUE GENERATED ALWAYS AS ('u-' || replace(id::text, '-', '')) STORED,
    vless_uuid          UUID   NOT NULL UNIQUE DEFAULT gen_random_uuid(),   -- vless/vmess id
    credential_secret   TEXT   NOT NULL,                                    -- sealed; trojan/shadowsocks password
    flow                TEXT   NOT NULL DEFAULT 'xtls-rprx-vision',
    sub_token           TEXT   NOT NULL UNIQUE,
    telegram_id         BIGINT,
    traffic_limit_bytes BIGINT NOT NULL DEFAULT 0 CHECK (traffic_limit_bytes >= 0),  -- 0 = unlimited
    used_bytes          BIGINT NOT NULL DEFAULT 0 CHECK (used_bytes >= 0),
    traffic_reset_at    TIMESTAMPTZ,
    max_devices         INTEGER NOT NULL DEFAULT 0 CHECK (max_devices >= 0),        -- 0 = unlimited
    expire_at           TIMESTAMPTZ,                                                -- UTC, NULL = never
    status              TEXT   NOT NULL DEFAULT 'active'
                        CHECK (status IN ('active','disabled','expired','traffic_exceeded')),
    note                TEXT,
    created_at          TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at          TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX users_status ON users (status);
CREATE INDEX users_expire_at ON users (expire_at) WHERE expire_at IS NOT NULL;
CREATE INDEX users_telegram_id ON users (telegram_id) WHERE telegram_id IS NOT NULL;

CREATE TABLE user_access_groups (
    user_id  UUID NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    group_id UUID NOT NULL REFERENCES access_groups (id) ON DELETE CASCADE,
    PRIMARY KEY (user_id, group_id)
);
CREATE INDEX user_access_groups_group ON user_access_groups (group_id);
