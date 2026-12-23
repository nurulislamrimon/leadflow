-- One typed row instead of key/value pairs, so the database enforces valid settings.
CREATE TABLE settings (
    id               INTEGER PRIMARY KEY CHECK (id = 1),
    theme            TEXT NOT NULL DEFAULT 'light' CHECK (theme IN ('light', 'dark', 'system')),
    workspace_name   TEXT NOT NULL DEFAULT 'My workspace',
    owner_name       TEXT NOT NULL DEFAULT '',
    default_currency TEXT NOT NULL DEFAULT 'USD' CHECK (length(default_currency) = 3),
    updated_at       TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
) STRICT;
INSERT INTO settings (id) VALUES (1);

CREATE TABLE audit_logs (
    id          INTEGER PRIMARY KEY AUTOINCREMENT,
    occurred_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    actor_type  TEXT NOT NULL CHECK (actor_type IN ('user', 'agent', 'workflow', 'system')),
    actor_id    TEXT,
    action      TEXT NOT NULL,
    entity_type TEXT,
    entity_id   TEXT,
    detail      TEXT
) STRICT;
CREATE INDEX audit_logs_entity ON audit_logs (entity_type, entity_id, id);

-- The audit trail is append-only.
CREATE TRIGGER audit_logs_no_update BEFORE UPDATE ON audit_logs
BEGIN SELECT RAISE(ABORT, 'audit_logs is append-only'); END;
CREATE TRIGGER audit_logs_no_delete BEFORE DELETE ON audit_logs
BEGIN SELECT RAISE(ABORT, 'audit_logs is append-only'); END;
