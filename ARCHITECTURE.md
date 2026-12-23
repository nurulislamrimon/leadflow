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
  src/            lib.rs (startup), commands.rs (IPC)
  capabilities/   what the webview may do
  core/
    migrations/   numbered SQL files
    src/          db, settings, audit, validate, crm/
    tests/        integration tests against real SQLite files
```

Planned modules in `core/src`: `ai/` (phase 3), `agents/` (4), `research/` (5), `workflows/` (6), `email/` (7),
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

## AI provider layer (Planned, phase 3)

Business code depends on one trait. Each provider is an adapter that translates to and from these types.

```rust
trait LlmProvider {
    async fn chat(&self, request: ChatRequest, cancel: CancellationToken) -> Result<EventStream, AiError>;
    async fn models(&self) -> Result<Vec<ModelInfo>, AiError>;
}
struct ChatRequest { model, system, messages, tools, output_schema: Option<Schema>, max_tokens, temperature }
enum ChatEvent { Text(String), ToolCall { id, name, arguments }, Usage { input, output }, Done(StopReason) }
struct Capabilities { tools: bool, structured_output: bool, streaming: bool }
enum AiError { Auth, RateLimited { retry_after }, Timeout, Unavailable, InvalidRequest, Refused, Network }
```

- Adapters: OpenAI, Anthropic, Gemini, and one OpenAI-compatible adapter for DeepSeek, OpenRouter, Ollama and custom
  endpoints.
- Capabilities are stored per model. Missing structured output falls back to a schema in the prompt plus validation;
  missing streaming falls back to one final event. A model without tool calling cannot be assigned to an agent that needs tools.
- Only `RateLimited`, `Timeout`, `Unavailable` and `Network` are retried, with backoff.
- Failover happens only if the user configured it, and the switch is shown and logged.
- API keys live in the operating system's credential store. The database holds a reference only.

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
