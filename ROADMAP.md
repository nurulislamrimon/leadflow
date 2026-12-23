# Roadmap

Each phase is finished when its criteria are met and tested.

| Phase | Scope | Acceptance criteria | Status |
|---|---|---|---|
| 1 Foundation | Shell, database, migrations, design system, navigation | App opens, settings persist, upgrades back up data first | Done, see note |
| 2 CRM | Companies, contacts, leads, deals, activities, search, CSV | Every record can be created, edited, found, linked, imported, exported and deleted | Done, see note |
| 3 AI providers | Provider trait, four adapters, key storage, connection test, usage | A key never reaches the database, logs or UI; invalid key, rate limit, timeout and cancel each show a clear state | Done, see note |
| 4 Agents | Agent management, tool registry, permissions, approvals, history | A disallowed or malformed tool call never runs; an "ask" call waits for approval across a restart | Next |
| 5 Lead acquisition | Research providers, qualification, scoring, campaigns | Every prospect has a source, time and provenance; no provider means a clear message, not invented data | |
| 6 Automation | Editor, triggers, actions, scheduler, recovery | Killing the app mid-run resumes correctly; a duplicate trigger runs once | |
| 7 Communication | Email accounts, templates, drafts, sending, history | Nothing is sent without approval by default; suppressed contacts are never emailed | |
| 8 Analytics | Reports, AI usage, sales metrics | Every number comes from stored data and has a test | |
| 9 Release | Security review, performance, backup and restore UI, installers | Clean install, upgrade and uninstall on Windows, macOS and Linux | |

Note: phases 1 to 3 have been tested on Windows only. Phase 3 has been tested against simulated servers, not yet with a
real provider account.

The approval centre is built in phase 4, because agents must not act before it exists.
