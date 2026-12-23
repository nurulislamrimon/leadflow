CREATE TABLE lead_sources (
    id   TEXT PRIMARY KEY,
    name TEXT NOT NULL COLLATE NOCASE UNIQUE
) STRICT;

CREATE TABLE companies (
    id            TEXT PRIMARY KEY,
    name          TEXT NOT NULL CHECK (name <> ''),
    website       TEXT,
    domain        TEXT, -- normalised host of website, used for duplicate detection
    industry      TEXT,
    size          TEXT,
    location      TEXT,
    description   TEXT,
    opportunities TEXT,
    linkedin_url  TEXT,
    x_url         TEXT,
    facebook_url  TEXT,
    created_at    TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    updated_at    TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
) STRICT;
CREATE INDEX companies_name ON companies (name COLLATE NOCASE);
CREATE INDEX companies_domain ON companies (domain) WHERE domain IS NOT NULL;
CREATE INDEX companies_created ON companies (created_at);

CREATE TABLE contacts (
    id           TEXT PRIMARY KEY,
    name         TEXT NOT NULL CHECK (name <> ''),
    email        TEXT COLLATE NOCASE, -- not unique: shared inboxes such as info@ are legitimate
    phone        TEXT,
    job_title    TEXT,
    company_id   TEXT REFERENCES companies (id) ON DELETE SET NULL,
    linkedin_url TEXT,
    website      TEXT,
    location     TEXT,
    source_id    TEXT REFERENCES lead_sources (id) ON DELETE SET NULL,
    status       TEXT NOT NULL DEFAULT 'active'
                 CHECK (status IN ('active', 'inactive', 'do_not_contact')),
    created_at   TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    updated_at   TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
) STRICT;
CREATE INDEX contacts_name ON contacts (name COLLATE NOCASE);
CREATE INDEX contacts_email ON contacts (email) WHERE email IS NOT NULL;
CREATE INDEX contacts_company ON contacts (company_id);
CREATE INDEX contacts_source ON contacts (source_id);
CREATE INDEX contacts_created ON contacts (created_at);

CREATE TABLE pipelines (
    id         TEXT PRIMARY KEY,
    name       TEXT NOT NULL,
    is_default INTEGER NOT NULL DEFAULT 0 CHECK (is_default IN (0, 1))
) STRICT;
CREATE UNIQUE INDEX pipelines_one_default ON pipelines (is_default) WHERE is_default = 1;

CREATE TABLE pipeline_stages (
    id          TEXT PRIMARY KEY,
    pipeline_id TEXT NOT NULL REFERENCES pipelines (id) ON DELETE CASCADE,
    name        TEXT NOT NULL CHECK (name <> ''),
    position    INTEGER NOT NULL,
    kind        TEXT NOT NULL DEFAULT 'open' CHECK (kind IN ('open', 'won', 'lost')),
    probability INTEGER NOT NULL DEFAULT 0 CHECK (probability BETWEEN 0 AND 100)
) STRICT;
CREATE INDEX pipeline_stages_order ON pipeline_stages (pipeline_id, position);

CREATE TABLE leads (
    id                  TEXT PRIMARY KEY,
    name                TEXT NOT NULL CHECK (name <> ''),
    contact_id          TEXT REFERENCES contacts (id) ON DELETE SET NULL,
    company_id          TEXT REFERENCES companies (id) ON DELETE SET NULL,
    source_id           TEXT REFERENCES lead_sources (id) ON DELETE SET NULL,
    pipeline_id         TEXT REFERENCES pipelines (id) ON DELETE SET NULL,
    status              TEXT NOT NULL DEFAULT 'new'
                        CHECK (status IN ('new', 'researching', 'qualified', 'unqualified', 'converted')),
    score               INTEGER CHECK (score BETWEEN 0 AND 100),
    priority            TEXT NOT NULL DEFAULT 'medium' CHECK (priority IN ('low', 'medium', 'high')),
    research            TEXT,
    last_interaction_at TEXT,
    next_follow_up_at   TEXT,
    created_at          TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    updated_at          TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
) STRICT;
CREATE INDEX leads_status ON leads (status);
CREATE INDEX leads_contact ON leads (contact_id);
CREATE INDEX leads_company ON leads (company_id);
CREATE INDEX leads_source ON leads (source_id);
CREATE INDEX leads_follow_up ON leads (next_follow_up_at) WHERE next_follow_up_at IS NOT NULL;
CREATE INDEX leads_created ON leads (created_at);

CREATE TABLE deals (
    id                  TEXT PRIMARY KEY,
    name                TEXT NOT NULL CHECK (name <> ''),
    company_id          TEXT REFERENCES companies (id) ON DELETE SET NULL,
    lead_id             TEXT REFERENCES leads (id) ON DELETE SET NULL,
    stage_id            TEXT NOT NULL REFERENCES pipeline_stages (id) ON DELETE RESTRICT,
    value_minor         INTEGER NOT NULL DEFAULT 0 CHECK (value_minor BETWEEN 0 AND 9000000000000000),
    currency            TEXT NOT NULL CHECK (length(currency) = 3),
    probability         INTEGER NOT NULL DEFAULT 0 CHECK (probability BETWEEN 0 AND 100),
    expected_close_date TEXT,
    owner               TEXT,
    closed_at           TEXT,
    created_at          TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    updated_at          TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
) STRICT;
CREATE INDEX deals_stage ON deals (stage_id, updated_at);
CREATE INDEX deals_company ON deals (company_id);
CREATE INDEX deals_lead ON deals (lead_id);
CREATE INDEX deals_created ON deals (created_at);

CREATE TABLE deal_contacts (
    deal_id    TEXT NOT NULL REFERENCES deals (id) ON DELETE CASCADE,
    contact_id TEXT NOT NULL REFERENCES contacts (id) ON DELETE CASCADE,
    PRIMARY KEY (deal_id, contact_id)
) STRICT, WITHOUT ROWID;
CREATE INDEX deal_contacts_contact ON deal_contacts (contact_id);

-- Conversion analytics need the path a deal took, which cannot be rebuilt later.
CREATE TABLE deal_stage_changes (
    id            INTEGER PRIMARY KEY,
    deal_id       TEXT NOT NULL REFERENCES deals (id) ON DELETE CASCADE,
    from_stage_id TEXT REFERENCES pipeline_stages (id) ON DELETE SET NULL,
    to_stage_id   TEXT REFERENCES pipeline_stages (id) ON DELETE SET NULL,
    changed_at    TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
) STRICT;
CREATE INDEX deal_stage_changes_deal ON deal_stage_changes (deal_id, id);
CREATE INDEX deal_stage_changes_from ON deal_stage_changes (from_stage_id);
CREATE INDEX deal_stage_changes_to ON deal_stage_changes (to_stage_id);

CREATE TABLE activities (
    id           TEXT PRIMARY KEY,
    kind         TEXT NOT NULL CHECK (kind IN ('note', 'call', 'email', 'meeting', 'task', 'system')),
    body         TEXT NOT NULL CHECK (body <> ''),
    company_id   TEXT REFERENCES companies (id) ON DELETE CASCADE,
    contact_id   TEXT REFERENCES contacts (id) ON DELETE CASCADE,
    lead_id      TEXT REFERENCES leads (id) ON DELETE CASCADE,
    deal_id      TEXT REFERENCES deals (id) ON DELETE CASCADE,
    due_at       TEXT,
    completed_at TEXT,
    created_at   TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    CHECK ((company_id IS NOT NULL) + (contact_id IS NOT NULL) + (lead_id IS NOT NULL) + (deal_id IS NOT NULL) = 1)
) STRICT;
CREATE INDEX activities_company ON activities (company_id, created_at) WHERE company_id IS NOT NULL;
CREATE INDEX activities_contact ON activities (contact_id, created_at) WHERE contact_id IS NOT NULL;
CREATE INDEX activities_lead ON activities (lead_id, created_at) WHERE lead_id IS NOT NULL;
CREATE INDEX activities_deal ON activities (deal_id, created_at) WHERE deal_id IS NOT NULL;
CREATE INDEX activities_created ON activities (created_at);
CREATE INDEX activities_open_tasks ON activities (due_at) WHERE kind = 'task' AND completed_at IS NULL;

CREATE TABLE attachments (
    id         TEXT PRIMARY KEY, -- also the file name inside the attachments folder
    file_name  TEXT NOT NULL,
    size_bytes INTEGER NOT NULL,
    company_id TEXT REFERENCES companies (id) ON DELETE CASCADE,
    contact_id TEXT REFERENCES contacts (id) ON DELETE CASCADE,
    lead_id    TEXT REFERENCES leads (id) ON DELETE CASCADE,
    deal_id    TEXT REFERENCES deals (id) ON DELETE CASCADE,
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    CHECK ((company_id IS NOT NULL) + (contact_id IS NOT NULL) + (lead_id IS NOT NULL) + (deal_id IS NOT NULL) = 1)
) STRICT;
CREATE INDEX attachments_company ON attachments (company_id) WHERE company_id IS NOT NULL;
CREATE INDEX attachments_contact ON attachments (contact_id) WHERE contact_id IS NOT NULL;
CREATE INDEX attachments_lead ON attachments (lead_id) WHERE lead_id IS NOT NULL;
CREATE INDEX attachments_deal ON attachments (deal_id) WHERE deal_id IS NOT NULL;

CREATE TABLE tags (
    id   TEXT PRIMARY KEY,
    name TEXT NOT NULL COLLATE NOCASE UNIQUE CHECK (name <> '')
) STRICT;
CREATE TABLE company_tags (
    company_id TEXT NOT NULL REFERENCES companies (id) ON DELETE CASCADE,
    tag_id     TEXT NOT NULL REFERENCES tags (id) ON DELETE CASCADE,
    PRIMARY KEY (company_id, tag_id)
) STRICT, WITHOUT ROWID;
CREATE INDEX company_tags_tag ON company_tags (tag_id);
CREATE TABLE contact_tags (
    contact_id TEXT NOT NULL REFERENCES contacts (id) ON DELETE CASCADE,
    tag_id     TEXT NOT NULL REFERENCES tags (id) ON DELETE CASCADE,
    PRIMARY KEY (contact_id, tag_id)
) STRICT, WITHOUT ROWID;
CREATE INDEX contact_tags_tag ON contact_tags (tag_id);
CREATE TABLE lead_tags (
    lead_id TEXT NOT NULL REFERENCES leads (id) ON DELETE CASCADE,
    tag_id  TEXT NOT NULL REFERENCES tags (id) ON DELETE CASCADE,
    PRIMARY KEY (lead_id, tag_id)
) STRICT, WITHOUT ROWID;
CREATE INDEX lead_tags_tag ON lead_tags (tag_id);
CREATE TABLE deal_tags (
    deal_id TEXT NOT NULL REFERENCES deals (id) ON DELETE CASCADE,
    tag_id  TEXT NOT NULL REFERENCES tags (id) ON DELETE CASCADE,
    PRIMARY KEY (deal_id, tag_id)
) STRICT, WITHOUT ROWID;
CREATE INDEX deal_tags_tag ON deal_tags (tag_id);

CREATE TABLE custom_fields (
    id     TEXT PRIMARY KEY,
    entity TEXT NOT NULL CHECK (entity IN ('company', 'contact', 'lead', 'deal')),
    name   TEXT NOT NULL COLLATE NOCASE CHECK (name <> ''),
    kind   TEXT NOT NULL CHECK (kind IN ('text', 'number', 'date', 'url')),
    UNIQUE (entity, name)
) STRICT;
CREATE TABLE custom_field_values (
    field_id  TEXT NOT NULL REFERENCES custom_fields (id) ON DELETE CASCADE,
    record_id TEXT NOT NULL, -- row in the table named by custom_fields.entity; see triggers below
    value     TEXT NOT NULL,
    PRIMARY KEY (record_id, field_id)
) STRICT, WITHOUT ROWID;
CREATE INDEX custom_field_values_field ON custom_field_values (field_id);
CREATE TRIGGER companies_custom_cleanup AFTER DELETE ON companies
BEGIN DELETE FROM custom_field_values WHERE record_id = OLD.id; END;
CREATE TRIGGER contacts_custom_cleanup AFTER DELETE ON contacts
BEGIN DELETE FROM custom_field_values WHERE record_id = OLD.id; END;
CREATE TRIGGER leads_custom_cleanup AFTER DELETE ON leads
BEGIN DELETE FROM custom_field_values WHERE record_id = OLD.id; END;
CREATE TRIGGER deals_custom_cleanup AFTER DELETE ON deals
BEGIN DELETE FROM custom_field_values WHERE record_id = OLD.id; END;

-- A segment is a named list filter. The filter is opaque to SQL, so JSON is the right shape.
CREATE TABLE segments (
    id     TEXT PRIMARY KEY,
    entity TEXT NOT NULL CHECK (entity IN ('company', 'contact', 'lead', 'deal')),
    name   TEXT NOT NULL COLLATE NOCASE CHECK (name <> ''),
    filter TEXT NOT NULL CHECK (json_valid(filter)),
    UNIQUE (entity, name)
) STRICT;

INSERT INTO pipelines (id, name, is_default) VALUES ('default', 'Sales pipeline', 1);
INSERT INTO pipeline_stages (id, pipeline_id, name, position, kind, probability) VALUES
    ('new-lead',          'default', 'New Lead',          0, 'open',   5),
    ('researched',        'default', 'Researched',        1, 'open',  10),
    ('qualified',         'default', 'Qualified',         2, 'open',  20),
    ('contacted',         'default', 'Contacted',         3, 'open',  25),
    ('replied',           'default', 'Replied',           4, 'open',  35),
    ('meeting-scheduled', 'default', 'Meeting Scheduled', 5, 'open',  50),
    ('proposal-sent',     'default', 'Proposal Sent',     6, 'open',  65),
    ('negotiation',       'default', 'Negotiation',       7, 'open',  80),
    ('won',               'default', 'Won',               8, 'won',  100),
    ('lost',              'default', 'Lost',              9, 'lost',   0);
