# Development

Needs Node 20.18 or later, stable Rust, and the [Tauri prerequisites](https://v2.tauri.app/start/prerequisites/).

```
npm install
npm run tauri dev            # run with live reload
npm run build                # type-check and build the UI
npm run tauri build          # installers, in src-tauri/target/release/bundle
```

Development builds use the same data folder as an installed app. To use another one, set `LEADFLOW_DATA_DIR`.
Set `LEADFLOW_LOG=debug` for more detail in the log.

## Releasing

1. Set the same version in `package.json` and `src-tauri/Cargo.toml`, and update `CHANGELOG.md` and
   `.github/release-notes.md`.
2. Push to `main` and wait for the Build workflow to pass.
3. Push a tag such as `v0.1.0`. The workflow builds, installs and opens the app on Windows, macOS and Linux, and publishes
   the installers only if all three pass.

Installers are not signed. Signing needs a Windows certificate and an Apple Developer account (phase 9).

## Adding things

- **A field on a record:** migration, the struct, input and `save` in `core/src/crm/`, the type in `src/lib/api.ts`, then a
  column and form entry in `src/lib/records.tsx`.
- **A command:** a function in `commands.rs`, its name in `lib.rs`, and an entry in `src/lib/api.ts`.
- **A module:** build its page, add a route in `src/app.tsx`, and remove `planned` from `src/lib/nav.ts`.

Business rules go in `leadflow-core`, never in a component or command.
