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

## Adding things

- **A field on a record:** migration, the struct, input and `save` in `core/src/crm/`, the type in `src/lib/api.ts`, then a
  column and form entry in `src/lib/records.tsx`.
- **A command:** a function in `commands.rs`, its name in `lib.rs`, and an entry in `src/lib/api.ts`.
- **A module:** build its page, add a route in `src/app.tsx`, and remove `planned` from `src/lib/nav.ts`.

Business rules go in `leadflow-core`, never in a component or command.
