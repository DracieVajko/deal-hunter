# AGENTS.md — Deal Hunter

Deal Hunter is one Python search engine exposed through a Cindy plugin, a stdio MCP server,
an HTTP + OpenAPI server and an agent skill. It is not a standalone desktop app and has no
Rust workspace.

Layout:

- `engine/` — the canonical Python engine (Playwright, SQLite, adapters, reports). It is
  developed and tested in place as `engine/`; the historical engine CLI remains for tests and
  development, not as a supported standalone product surface.
- `bridge/` — the only seam between engine and agent surfaces. All agent-facing shape lives
  here. Source is not edited for a connector need; behaviour is adjusted in memory through
  the documented hooks in `runtime_patches.py` (config overlay, deterministic wrappers,
  cache/backup policy).
- `plugin/` — Cindy plugin source (manifest, brain, worker, settings, bundled skill, tests).
- `variants/` — stdio MCP server, HTTP + OpenAPI server, and an agent skill.
- `tools/` — bridge/manifest/type checks, payload sync and the `.cindy` package builder.
- `state/` — live database, backups, watchlist, reports, sessions and browser profile
  (user data, git-ignored, outside the engine copy so it stays replaceable).

Read `docs/AGENTS-plugin.md` before touching `plugin/` and `docs/ENGINE.md` before touching
`bridge/` or `engine/` internals.

## Mirror rule: one engine, two trees

`../connector/engine/` is a copy of this tree; `../connector/engine/FORK.md` records every
difference and its status. The connector and the standalone engine ship separately and each
keeps its own files, but the engine code inside them is shared:

- Make a change to shared engine code (`src/`, `tests/`, `requirements.txt`, …) in **both**
trees in the same session, or record it in `FORK.md` with a status.
- Never fix a bug in one tree and leave the other silently broken, and never restructure one
tree to suit the other.
- Check before finishing: `python ../connector/tools/check_fork_parity.py`. Every file it
lists as undocumented drift must be mirrored or written into `FORK.md`.

Run these before and after any change:

```bash
node tests/plugin/smoke.mjs                  # brain, settings, error mapping
python tests/plugin/check_manifest.py        # manifest <-> brain <-> bridge
node --check plugin/main.js && node --check plugin/node/worker.cjs && node --check plugin/settings.js
python tools/check_bridge.py                 # bridge behaviour, no browser needed
python tools/sync_payload.py --check         # plugin payload copies must match sources
python tools/check_types.py                 # mypy: connector + engine/src
python ../connector/tools/check_fork_parity.py  # drift against the connector's copy
```

Engine tests (906 collected on 2026-12-18: 895 passed, 11 skipped; the multi-browser
dashboard UI suite is slow and runs separately):

```bash
cd engine && python -m pytest -q -p no:cacheprovider --ignore=tests/test_dashboard_ui.py
```

If a change breaks one of these, the change is wrong: they encode wiring and contracts, not
style.

A live search is opt-in because it opens a real browser (no model is involved):

```bash
python tools/check_bridge.py --with-search
```

The package artifact is built, not signed. The bridge and the engine are copied into
`plugin/` first: a package is a zip of that folder alone, so anything the worker runs has to
be inside it, and both copies are committed so a checkout packages without extra steps.

```bash
python tools/sync_payload.py                 # plugin/bridge + plugin/engine
python tools/sync_payload.py --check         # fail if the copies are stale
python tools/build_package.py                # plugin/deal-hunter-<version>.cindy
```

## Honesty rules

- Do not claim a search works until one has produced real listings on this machine.
- The connector never calls a model. Do not add one back to the bridge, the manifest or the
  settings page: the calling agent judges the listings.
- Do not describe the engine's capabilities from its README alone. Keep verified and
  unverified claims separate.
- Keep state out of the package: `state/`, `engine/data/`, `engine/browser_profile/`,
  `engine/flows/`, `.env` and `*.db` are git-ignored and must never be committed or bundled.

## Conventions that are not enforced by tests

**Comment language.** Code comments, docstrings and commit messages are English. User-facing
strings — sample prompts, CLI help examples, report wording — stay in the user's language.

**Error handling policy.** Broad `except Exception` is allowed at exactly one kind of place:
a scraping edge where one broken shop must not abort a run (they carry `noqa: BLE001`).
Everything that returns a code to a caller uses the typed codes at the seam (`BridgeError`
in the bridge, `SEARCH_FAILED`/`MISSING_PROMPT`/… on the wire). Do not add a broad catch
outside a scraping edge.
