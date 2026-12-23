# Architecture

LeadFlow AI is a local-first desktop app. All data stays on the user's computer. The only network traffic is to AI
providers and integrations the user has configured.

Sections marked **Planned** are the agreed design for later phases, not existing code.

## Shape

```
React UI (src/)                   presentation, quick input checks
   | typed IPC (src/lib/api.ts)
Tauri shell (src-tauri/src/)      window, file dialogs, commands, logging
   |
leadflow-core (src-tauri/core/)   rules, validation, SQL, later AI and workflows
   |
SQLite (WAL)
```

`leadflow-core` does not depend on Tauri. That keeps business rules out of the UI and the shell, lets tests run without a
window, and gives agents and workflows (planned) the same functions the UI uses.

## Directory structure

```
src/
  lib/            API client, formatting, navigation, record definitions, form mapping
  components/ui/  shadcn/ui primitives
  components/     layout, record table, drawer, form, board, timeline
  pages/          one file per page
  test/           UI and unit tests
src-tauri/
  src/            lib.rs (startup), commands.rs and ai_commands.rs (IPC)
  capabilities/   what the webview may do
  core/
    migrations/   numbered SQL files
    src/          db, settings, audit, validate, crm/, ai/
    tests/        integration tests against real SQLite files
```

Planned modules in `core/src`: `agents/` (phase 4), `research/` (5), `workflows/` (6), `email/` (7),
`analytics/` (8).

## Decisions

| Decision | Reason |
|---|---|
| Two crates | Enforces the UI-free core and makes tests fast. |
| Tauri pinned to 2.x | 3.0 is still alpha. |
| Vite 6, React Router 7 | The current majors need a newer Node than 20.18. |
| Plain SQL, no ORM | Queries stay visible. User input is always a bound parameter. |
| Saves replace the whole record | One code path for create and update. Omitted `tags` and `custom` are left unchanged. |
| Refetch everything visible after a write | Records appear in each other's lists; local reads are cheap. |
| File dialogs open in Rust | The webview never sends a file path, so it cannot choose what is read or written. |
| Activities, notes and tasks share one table | They are all timeline entries. |
| Money is integer minor units plus a currency | Exact. Different currencies are never summed. |
| In-memory router | A desktop window has no address bar to restore. |

## AI provider layer

`core/src/ai/`. Business code calls `client::chat(model_id, purpose, request, cancel, on_event)` and sees only the types in
`types.rs`. It never sees a wire format.

| File | Role |
|---|---|
| `client.rs` | Retries, failover, cancellation, usage and health records |
| `transport.rs` | HTTP, timeouts, server-sent events, error classification, key redaction |
| `anthropic.rs`, `openai.rs`, `gemini.rs`, `chat_completions.rs` | Translate requests and events. They do no I/O |
| `providers.rs` | Provider and model configuration, connection test, cost |
| `secrets.rs` | The operating system's credential store |

- **Formats.** OpenAI uses the Responses API, because its newer models only support tools there. DeepSeek, OpenRouter,
  Ollama and custom servers share the Chat Completions adapter. Gemini uses `generateContent`, which stores nothing remotely.
- **No SDKs.** One HTTP client serves four formats, so behaviour such as timeouts and redaction is the same everywhere.
- **Capabilities** are stored per model and editable. Without structured output, the schema goes into the prompt. Without
  streaming, the answer arrives as one event. Temperature is dropped where it is not accepted. A request with tools to a
  model without them is refused before sending. Structured answers are always parsed into the caller's type.
- **Reasoning.** A model's turn is kept in its original form (`Native`) and returned unchanged to the same model, because
  providers reject tool conversations with missing reasoning. Another model gets the plain text and calls.
- **Retries.** Only rate limits, timeouts, outages and network failures, at most twice. A wait over 60 seconds is reported
  instead. Once text has been shown, a failure is final, so nothing appears twice.
- **Failover** happens only to the one fallback the user chose for that model, after retries, and emits `Switched`.
- **Tool calls** from a cut-off or refused turn are discarded. Arguments are untrusted and may not even be an object.
- **Usage.** Every request sent is one `ai_usage` row, failed ones included. An unknown price is stored as unknown, not zero.
  Tokens of a failed or stopped request are not known, so its cost is missing.

To add a provider that speaks an existing format, add a `ProviderKind`. For a new format, implement `Adapter` and `Parser`
and add a round trip to `core/tests/ai.rs`.

## Agents and tools (Planned, phase 4)

```
model proposes a tool call
  -> is the tool registered and allowed for this agent?
  -> do the arguments parse into the tool's Rust type and pass validation?
  -> permission: allow | ask | deny
       ask  -> approval_requests row; the run pauses in the database
  -> execute with a timeout, as Actor::Agent(id), through the same core functions as the UI
  -> result goes back to the model; step, tokens and cost are saved
```

Each run has limits on steps, tokens and time. There is no shell, SQL or general file tool. Text from websites, email and
models is untrusted: it can inform an answer but cannot grant permissions.

## Workflows (Planned, phase 6)

- Definitions are versioned. A run keeps the version it started with.
- The queue is a database table, `scheduled_jobs`. One worker claims a due job in a transaction with a lease, so a crash
  returns the job once the lease ends.
- Every step has the unique key `(execution_id, node_id, attempt_group)`. A trigger event has a unique key too, so
  duplicates are rejected by the database.
- External actions such as sending email write an "about to send" record first. If the app dies between sending and
  recording the result, the step stops and asks the user, because sending twice is worse than asking.
- Delays and approvals are rows with a due time or a pending state, so they survive restarts at no cost.
- Workflows run only while the app is open. Jobs missed while it was closed run once at the next start.

## Risks

| Risk | Handling |
|---|---|
| Prompt injection through researched websites or email | Tool permissions, approval for external actions, typed arguments |
| Duplicate outreach after a crash | Write-ahead step records, unique keys, ask when uncertain |
| Provider APIs differ and change | Adapters tested against recorded responses, capability flags |
| Secure storage missing on some Linux desktops | Clear error. Keys are never stored in plain text |
| Email deliverability and law | Suppression list, `do_not_contact`, rate limits, approval by default |
| Prospect data needs a paid or permitted source | Pluggable research providers; a clear "not configured" state |
| macOS and Linux behaviour | Needs builds on those systems. Only Windows has been tested so far |
