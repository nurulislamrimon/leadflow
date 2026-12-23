# Security

## Boundaries

| Boundary | Protection |
|---|---|
| Webview to Rust | Only the commands in `commands.rs` and `ai_commands.rs` and the permissions in `capabilities/default.json`. No file system or shell access |
| Page content | Content Security Policy allows only bundled scripts and local IPC. No remote content |
| Files | Paths come from system dialogs opened by Rust. Attachments are stored under generated names |
| SQL | Values are always bound. Sort keys map to fixed SQL |
| Links | Only `http` and `https` addresses are stored; they open in the user's browser |
| CSV | Size limit, UTF-8 check. Exported cells that a spreadsheet would run as a formula are prefixed with `'` |
| API keys | See below |
| Errors | The UI gets a readable message. The cause goes to the log file |

Record content is not written to the log.

## API keys

- A key is stored in Windows Credential Manager, macOS Keychain or the Linux Secret Service. Without one of these, saving a
  key fails: there is no plain-text fallback.
- The page sends a typed key to Rust once. No command returns it. It is not written to the database or the log, and it is
  removed from error text that a provider echoes back.
- A key is only sent to the server it was entered for. Changing the server or service removes it.
- Keys need `https`, except to this computer. Plain `http` without a key is allowed on a private network. Redirects are not
  followed.
- Other programs running as the same user can read the credential store. That is a limit of these systems.

Prompts go to the provider the user configured, and to a fallback only if they chose one. OpenAI is told not to store them.

## What is not protected

The database and attachments are not encrypted. Anyone who can read the user's files can read them. Use full-disk
encryption on shared or portable computers.

`style-src` includes `'unsafe-inline'` because positioned menus set inline styles. Scripts do not have this exception.

## Planned

Tool permissions and approvals (phase 4), suppression lists (7),
signed installers (9).
