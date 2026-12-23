# Security

## Boundaries

| Boundary | Protection |
|---|---|
| Webview to Rust | Only the commands in `commands.rs` and the permissions in `capabilities/default.json`. No file system or shell access |
| Page content | Content Security Policy allows only bundled scripts and local IPC. No remote content |
| Files | Paths come from system dialogs opened by Rust. Attachments are stored under generated names |
| SQL | Values are always bound. Sort keys map to fixed SQL |
| Links | Only `http` and `https` addresses are stored; they open in the user's browser |
| CSV | Size limit, UTF-8 check. Exported cells that a spreadsheet would run as a formula are prefixed with `'` |
| Errors | The UI gets a readable message. The cause goes to the log file |

Record content is not written to the log.

## What is not protected

The database and attachments are not encrypted. Anyone who can read the user's files can read them. Use full-disk
encryption on shared or portable computers.

`style-src` includes `'unsafe-inline'` because positioned menus set inline styles. Scripts do not have this exception.

## Planned

API keys in the operating system's credential store (phase 3), tool permissions and approvals (4), suppression lists (7),
signed installers (9).
