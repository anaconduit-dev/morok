-- Desired user set for this node; the source of truth used to restore Xray after a restart.
CREATE TABLE users (
    inbound_tag TEXT NOT NULL,
    email       TEXT NOT NULL,
    data        BLOB NOT NULL,          -- prost-encoded xrayctl.v1.XrayUser
    PRIMARY KEY (inbound_tag, email)
) WITHOUT ROWID;

-- Small key/value state: last_sequence_id, config_revision, config_sha256.
CREATE TABLE state (
    key   TEXT PRIMARY KEY,
    value TEXT NOT NULL
) WITHOUT ROWID;

-- Traffic deltas not yet acknowledged by the panel. AUTOINCREMENT => ids are never reused,
-- so (node_id, batch_id) is a safe de-duplication key on the panel.
CREATE TABLE traffic_batches (
    id           INTEGER PRIMARY KEY AUTOINCREMENT,
    window_start INTEGER NOT NULL,
    window_end   INTEGER NOT NULL,
    entries      TEXT    NOT NULL       -- JSON: [{"email","up","down"}]
);
