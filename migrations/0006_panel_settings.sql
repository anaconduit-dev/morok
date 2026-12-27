-- Panel-wide settings edited from the admin UI (one row).
CREATE TABLE panel_settings (
    id                SMALLINT PRIMARY KEY DEFAULT 1 CHECK (id = 1),
    -- Public path of subscription links: https://<SUB_BASE_URL>/<sub_path>/<token>
    sub_path          TEXT   NOT NULL DEFAULT 's',
    -- Previous paths that keep working so links already handed out do not break.
    sub_legacy_paths  TEXT[] NOT NULL DEFAULT '{}',
    updated_at        TIMESTAMPTZ NOT NULL DEFAULT now()
);
INSERT INTO panel_settings (id) VALUES (1);
