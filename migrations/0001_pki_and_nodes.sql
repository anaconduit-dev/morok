-- Internal PKI: one root CA (singleton) and the panel's gRPC server certificate(s).
CREATE TABLE pki_root_ca (
    id         SMALLINT PRIMARY KEY DEFAULT 1 CHECK (id = 1),
    cert_pem   TEXT        NOT NULL,
    key_enc    TEXT        NOT NULL,            -- AES-256-GCM sealed with APP_MASTER_KEY
    not_after  TIMESTAMPTZ NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE TABLE pki_server_certs (
    id         UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    cert_pem   TEXT        NOT NULL,
    key_enc    TEXT        NOT NULL,
    sans       TEXT[]      NOT NULL,            -- sorted, "dns:host" / "ip:1.2.3.4"
    serial_hex TEXT        NOT NULL,
    not_after  TIMESTAMPTZ NOT NULL,
    active     BOOLEAN     NOT NULL DEFAULT TRUE,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE UNIQUE INDEX pki_server_certs_one_active ON pki_server_certs ((active)) WHERE active;

CREATE TABLE nodes (
    id                     UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    name                   TEXT             NOT NULL UNIQUE CHECK (length(name) BETWEEN 1 AND 64),
    status                 TEXT             NOT NULL DEFAULT 'pending'
                           CHECK (status IN ('pending','online','offline','degraded','revoked')),
    traffic_multiplier     DOUBLE PRECISION NOT NULL DEFAULT 1.0 CHECK (traffic_multiplier > 0),
    cert_serial            TEXT,                -- hex serial of the currently valid node certificate
    cert_not_after         TIMESTAMPTZ,
    is_cert_revoked        BOOLEAN          NOT NULL DEFAULT FALSE,
    routing_config         JSONB            NOT NULL DEFAULT '[]'::jsonb,
    api_port               INTEGER          NOT NULL DEFAULT 10085 CHECK (api_port BETWEEN 1 AND 65535),
    -- latest published base config revision / revision the agent confirmed
    config_version         BIGINT           NOT NULL DEFAULT 0,
    applied_config_version BIGINT           NOT NULL DEFAULT 0,
    last_config_error      TEXT,
    -- strictly monotonic per-node counter for UserDelta
    user_sequence          BIGINT           NOT NULL DEFAULT 0,
    hostname               TEXT,
    os                     TEXT,
    arch                   TEXT,
    agent_version          TEXT,
    xray_version           TEXT,
    last_seen_at           TIMESTAMPTZ,
    created_at             TIMESTAMPTZ      NOT NULL DEFAULT now(),
    updated_at             TIMESTAMPTZ      NOT NULL DEFAULT now()
);

-- One-time enrollment tokens; only the SHA-256 of the token is stored.
CREATE TABLE node_enrollment_tokens (
    id         UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    node_id    UUID        NOT NULL REFERENCES nodes (id) ON DELETE CASCADE,
    token_hash TEXT        NOT NULL UNIQUE,
    expires_at TIMESTAMPTZ NOT NULL,
    used_at    TIMESTAMPTZ,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX node_enrollment_tokens_node ON node_enrollment_tokens (node_id);
