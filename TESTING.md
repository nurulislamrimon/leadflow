# Testing

```
npm run typecheck
npm test                     # UI and unit tests
npm run test:rust            # core unit and integration tests
```

- **Rust integration tests** (`core/tests/`) run against real SQLite files in temporary folders.
- **AI provider tests** (`core/tests/ai.rs`) run every adapter against a local server that replays responses written from
  each provider's documentation. They do not prove that a live service still behaves that way: use **Try** on the AI Providers
  page with a real key for that. One unit test writes, reads and deletes an entry in the real credential store.
- **UI tests** (`src/test/`) render the whole app with the IPC layer mocked. They cover behaviour, not the real backend.
- **Installer check:** on every push to `main`, GitHub installs and opens the app on Windows, macOS and Linux, and checks that
  it stays open and creates its database.
- **Desktop check:** nothing clicks through the desktop app automatically yet. Before a release, build with
  `npx tauri build --debug --no-bundle`, set `LEADFLOW_DATA_DIR` to an empty folder, and create, edit, import, restart and delete.
