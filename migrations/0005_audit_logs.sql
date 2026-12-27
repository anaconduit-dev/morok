CREATE TABLE audit_logs (
    id          BIGSERIAL PRIMARY KEY,
    at          TIMESTAMPTZ NOT NULL DEFAULT now(),
    actor       TEXT        NOT NULL,        -- admin user name, "system", or "node:<id>"
    action      TEXT        NOT NULL,        -- e.g. node.create, node.cert.revoke, user.delete
    entity_type TEXT        NOT NULL,
    entity_id   TEXT,
    details     JSONB       NOT NULL DEFAULT '{}'::jsonb
);
CREATE INDEX audit_logs_at ON audit_logs (at DESC);
CREATE INDEX audit_logs_entity ON audit_logs (entity_type, entity_id);
