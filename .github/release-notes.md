An early version. The CRM works and AI providers can be connected. Agents, lead research, automation, email and analytics
are not built yet.

| System | File |
|---|---|
| Windows 10 or 11 | `-setup.exe` |
| macOS, Intel and Apple silicon | `.dmg` |
| Debian or Ubuntu | `.deb` |
| Other Linux | `.AppImage` |

**These installers are not signed**, so your system will warn you the first time:

- **Windows:** choose *More info*, then *Run anyway*.
- **macOS:** try to open the app, then allow it in *System Settings > Privacy & Security*.

`SHA256SUMS.txt` lets you check that a download is complete.

Your data stays on your computer and is not encrypted. AI features send your prompts to the provider you connect. On Linux,
saving an API key needs a secret service such as GNOME Keyring or KWallet.

There are no automatic updates: install a newer version over the old one. Your data is kept.
