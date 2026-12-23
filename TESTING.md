# Testing

```
npm run typecheck
npm test                     # UI and unit tests
npm run test:rust            # core unit and integration tests
```

- **Rust integration tests** (`core/tests/`) run against real SQLite files in temporary folders.
- **UI tests** (`src/test/`) render the whole app with the IPC layer mocked. They cover behaviour, not the real backend.
- **Desktop check:** there is no automated desktop test in the repository yet. Before a release, build with
  `npx tauri build --debug --no-bundle`, set `LEADFLOW_DATA_DIR` to an empty folder, and create, edit, import, restart and delete.
