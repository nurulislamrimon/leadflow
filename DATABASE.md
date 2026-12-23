# Database

SQLite in WAL mode with foreign keys on. The file is `leadflow.db` in the app's data folder
(`%APPDATA%\ai.leadflow.desktop` on Windows). Attachments are in `attachments/` beside it.

## Rules

- Tables are `STRICT`. Allowed values are enforced with `CHECK`.
- Ids are UUIDv7 text. Times are UTC, `YYYY-MM-DDTHH:MM:SS.sssZ`. Calendar dates are `YYYY-MM-DD`.
- Money is `value_minor` (integer) plus `currency`.
- Writes use `db::write_tx`, which takes the write lock at the start.
- A change and its audit record commit together.

## Tables

| Table | Purpose |
|---|---|
| `settings` | One row of app settings |
| `audit_logs` | Append-only record of changes. Triggers block edits and deletes |
| `companies`, `contacts`, `leads`, `deals` | The four record types |
| `deal_contacts` | People on a deal |
| `lead_sources` | Where a lead or contact came from |
| `pipelines`, `pipeline_stages` | Configurable stages: `open`, `won` or `lost` |
| `deal_stage_changes` | Every stage move, for conversion reports |
| `activities` | Notes, calls, emails, meetings, tasks and system entries. Each belongs to exactly one record |
| `attachments` | File details. The stored file is named by id |
| `tags`, `company_tags`, `contact_tags`, `lead_tags`, `deal_tags` | Tags |
| `custom_fields`, `custom_field_values` | User-defined fields. Triggers remove values with their record |
| `segments` | Saved list filters |
| `providers` | AI provider settings and last connection result. `has_key` says a key exists; the key itself is not here |
| `models` | Models in use, with capabilities, limits, prices and an optional fallback. One is the default |
| `ai_usage` | One row per request, with tokens and cost. Kept when a provider is deleted |

Deleting a record deletes its activities, tags, custom values and attachments. Records linked to it stay, with the link
cleared. A stage that holds deals cannot be deleted.

AI prices are millionths of a US dollar per million tokens, and costs are millionths of a US dollar.

## Planned tables

Added by the phase that first uses them.

| Phase | Tables |
|---|---|
| 4 | `agents`, `agent_tools`, `agent_executions`, `agent_execution_steps`, `approval_requests` |
| 5 | `campaigns`, `campaign_leads`, `lead_research` |
| 6 | `workflows`, `workflow_versions`, `workflow_executions`, `workflow_execution_steps`, `scheduled_jobs` |
| 7 | `email_accounts`, `email_templates`, `conversations`, `messages`, `suppressions` |

Workflow nodes and edges will be stored as one JSON document per version: they are always read and written together.

## Migrations

Add `core/migrations/NNNN_name.sql`. Never edit one that has been released: its checksum is stored and the app would refuse
to open. Before upgrading an existing database, the app copies it to `backups/before-upgrade-from-vN.db`. A database from a
newer version is refused with a message.
