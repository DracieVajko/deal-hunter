# Handoff - DealHunter session state

Paste this into a new session (or just reference the file) to continue where we stopped.

## Directories we work in

| Path | What |
|---|---|
| `D:/AI/Projekty/DealHunter` | main repo (Python app in `src/`, Rust workspace in `rust/`) |
| `D:/AI/Projekty/DealHunter/rust` | Rust workspace: core, cli, mcp, plugin, desktop |
| `D:/AI/Projekty/DealHunter/rust/reports` | search reports (Markdown + JSON) |
| `D:/AI/Projekty/DealHunter/rust/data` | SQLite DB and logs (`deals.db`) |
| `D:/AI/Projekty/DealHunter/rust/dist` | plugin release package (v0.2.0-plugin) |
| `D:/AI/Projekty/DealHunter/.desloppify` | desloppify state, reviews, `PROGRESS.md` (gitignored) |
| `D:/AI/Projekty/DealHunter/.venv` | Python venv (playwright, axe, pillow, dev deps) |
| `D:/AI/Projekty/Dracievajko-SkillsSet` | skills collection repo (cloned during the CI fix) |
| `D:/AI/Projekty/DealHunter-backup-20261215.bundle` | git backup before the history rewrite |

## Current state

- **DealHunter** branch `desloppify/code-health` @ `0e99c37` (pushed). `master` is clean at the audit commit.
- **SkillsSet** branch `master` @ `4f50b65` (pushed) - CI fix for validate/category-index.
- Desloppify: strict **77.2** (start 22.9, target 85), queue ~155 items. Resume: `desloppify next`.
- Python tests: **893 passed**. Rust tests: **10 passed**.

## Open work

1. Continue the desloppify loop: `cd D:/AI/Projekty/DealHunter && desloppify next` (state file: `.desloppify/PROGRESS.md`).
2. Cindy plugin: package ready (`v0.2.0-plugin`); installation and submission for review happen in Cindy (no Forge tools in the session).
3. Not committed anywhere: `HANDOFF.md` itself, `artifacts/` (ignored).

## What I need from you now

Nothing is blocking me. Tell me which thread to continue:
- "pokračuj" -> next desloppify item,
- "gpu run" -> another live search through the plugin,
- or a new task.
