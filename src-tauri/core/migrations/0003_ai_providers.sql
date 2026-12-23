-- API keys are not here. They live in the operating system's credential store,
-- under the provider's id; has_key only records that one was saved.
CREATE TABLE providers (
    id              TEXT PRIMARY KEY,
    name            TEXT NOT NULL COLLATE NOCASE UNIQUE CHECK (name <> ''),
    kind            TEXT NOT NULL CHECK (kind IN
                    ('openai', 'anthropic', 'gemini', 'deepseek', 'openrouter', 'ollama', 'compatible')),
    base_url        TEXT NOT NULL,
    has_key         INTEGER NOT NULL DEFAULT 0 CHECK (has_key IN (0, 1)),
    timeout_secs    INTEGER NOT NULL DEFAULT 120 CHECK (timeout_secs BETWEEN 5 AND 900),
    enabled         INTEGER NOT NULL DEFAULT 1 CHECK (enabled IN (0, 1)),
    last_checked_at TEXT,
    last_error      TEXT, -- null after a successful check
    created_at      TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
) STRICT;

CREATE TABLE models (
    id                   TEXT PRIMARY KEY,
    provider_id          TEXT NOT NULL REFERENCES providers (id) ON DELETE CASCADE,
    model                TEXT NOT NULL CHECK (model <> ''), -- the provider's own identifier
    name                 TEXT NOT NULL,
    supports_tools       INTEGER NOT NULL DEFAULT 1 CHECK (supports_tools IN (0, 1)),
    supports_structured  INTEGER NOT NULL DEFAULT 1 CHECK (supports_structured IN (0, 1)),
    supports_streaming   INTEGER NOT NULL DEFAULT 1 CHECK (supports_streaming IN (0, 1)),
    supports_temperature INTEGER NOT NULL DEFAULT 1 CHECK (supports_temperature IN (0, 1)),
    context_window       INTEGER CHECK (context_window > 0),
    max_output_tokens    INTEGER CHECK (max_output_tokens > 0),
    -- Millionths of a US dollar per million tokens. Null means unknown, never free.
    input_price          INTEGER CHECK (input_price >= 0),
    cached_input_price   INTEGER CHECK (cached_input_price >= 0),
    output_price         INTEGER CHECK (output_price >= 0),
    fallback_model_id    TEXT REFERENCES models (id) ON DELETE SET NULL CHECK (fallback_model_id <> id),
    is_default           INTEGER NOT NULL DEFAULT 0 CHECK (is_default IN (0, 1)),
    UNIQUE (provider_id, model)
) STRICT;
CREATE UNIQUE INDEX models_one_default ON models (is_default) WHERE is_default = 1;
CREATE INDEX models_fallback ON models (fallback_model_id) WHERE fallback_model_id IS NOT NULL;

-- One row per request sent, including failed ones. Names and cost are copied so
-- history stays correct when a provider is removed or a price changes.
CREATE TABLE ai_usage (
    id                  INTEGER PRIMARY KEY,
    occurred_at         TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    provider_id         TEXT REFERENCES providers (id) ON DELETE SET NULL,
    provider_name       TEXT NOT NULL,
    model               TEXT NOT NULL,
    purpose             TEXT NOT NULL,
    status              TEXT NOT NULL, -- 'ok' or an error code
    input_tokens        INTEGER NOT NULL DEFAULT 0, -- includes cached_input_tokens
    cached_input_tokens INTEGER NOT NULL DEFAULT 0,
    output_tokens       INTEGER NOT NULL DEFAULT 0,
    cost_micros         INTEGER, -- millionths of a US dollar; null when the price is unknown
    duration_ms         INTEGER NOT NULL
) STRICT;
CREATE INDEX ai_usage_time ON ai_usage (occurred_at);
CREATE INDEX ai_usage_provider ON ai_usage (provider_id) WHERE provider_id IS NOT NULL;
