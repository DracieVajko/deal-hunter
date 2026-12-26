# Security Audit Report

Workspace: `D:/AI/Projekty/DealHunter`
Branch: `desloppify/code-health`
Audit date: 2026-12-18 (updated after connector-only consolidation)

## A. Executive Summary

Deal Hunter is now a connector-only project: one Python search engine (`engine/`) exposed
through a Cindy plugin (`plugin/`), a stdio MCP server (`variants/mcp/`), a local HTTP +
OpenAPI server (`variants/http/`) and an agent skill (`variants/claude-skill/`). The legacy
standalone Rust workspace (CLI, desktop helpers, plugin DLL and Rust MCP server) and the root
Windows/Linux/macOS launchers were removed; there is no standalone desktop app to distribute.

The attack surface is local: scraped marketplace content, local config files, browser
automation, the local HTTP server, the stdio MCP transport and LLM provider integrations used
only by the engine's development CLI. There is no hosted server, container or IaC.

Earlier in this audit cycle 7 findings were identified and fixed (1 High, 5 Medium, 1 Low).
The High and two Medium findings were specific to the now-removed Rust crates; the Python
fixes were retained and carried into the consolidated tree. One additional hardening change
was made to the HTTP variant during consolidation (removed wildcard CORS). No known
vulnerable dependency versions were found by OSV-Scanner or Trivy.

## B. Scan Coverage (final tree)

| Tool | Version | Mode / Scope | Result |
|---|---|---|---|
| gitleaks | 8.30.1 | `--no-git` on `engine/src`, `bridge/`, `variants/` | 0 leaks |
| semgrep | 1.189.0 | `p/python`, `p/secrets` on `engine/src`, `bridge`, `variants`, `tools` | 1 finding, triaged false positive (redacted log call) |
| trivy | 0.77.0 | filesystem vuln/secret/misconfig (skipping state, `.venv`, `.git`, browser profile, flows, data) | 0 vulnerabilities, 0 secrets, 0 misconfigs |
| osv-scanner | 2.7.1 | `engine/requirements.txt` (16 packages; transitive lock scanned by trivy) | 0 known vulnerabilities |
| nuclei | not installed | dynamic scan | NOT run — no running local web target designated and no active-testing approval |
| shannon / strix | not installed | AI pentest | NOT run — requires explicit approval and isolated deployment |

Excluded from scans: `state/` (live database/reports), `.venv/`, `engine/browser_profile/`,
`engine/flows/`, `engine/data/`, `.git`, and `*.db`. `.env` is git-ignored and was not
inspected or printed.

## C. Findings Summary

| Severity | Initial | Fixed / retained | Remaining (applicable) |
|---|---|---|---|
| Critical | 0 | 0 | 0 |
| High | 1 | 1 (Rust crate removed) | 0 |
| Medium | 5 | 5 | 0 |
| Low | 1 | 1 | 0 |
| Informational | 5 | 0 | 5 (residual risks below) |

## D. Detailed Findings

### SEC-2026-01 — Legacy Rust MCP HTTP/SSE exposure (HIGH, removed with crate)
- Was in `rust/deal-hunter-mcp/src/main.rs`; default bind was `0.0.0.0` with permissive CORS.
- Resolution in the connector-only tree: the Rust MCP server was removed. The supported MCP
  surface is stdio only (`variants/mcp/deal_hunter_mcp.py`), which opens no listening socket.
  The HTTP surface is the Python variant, which binds `127.0.0.1` by default, always requires a
  bearer token (auto-generated when missing on loopback), and refuses a non-loopback bind
  without an explicit token.

### SEC-2026-02 — Unix cron injection (MEDIUM, fixed in Python; Rust removed)
- Python scheduler: `engine/src/scheduler/tasks.py` validates `HH:MM` ranges before inserting
  crontab values (`_validated_cron_time`). Regression tests cover injection/out-of-range values
  (`tests/test_scheduler_tasks.py`).
- The legacy Rust scheduler crate was removed.

### SEC-2026-03 — SSRF guard in legacy Rust HTTP fetcher (MEDIUM, crate removed)
- The Rust HTTP fetcher crate was removed. The supported engine scraping runs local Playwright
  in the user's browser context; it does not expose an unauthenticated remote fetch service.

### SEC-2026-04 — Cloud LLM exception logging could leak API key in URL (MEDIUM, fixed)
- File: `engine/src/llm/client.py`
- Root cause: a broad `requests.RequestException` log branch printed raw exception text, which
  can include request URLs (Gemini carries `?key=<api-key>`).
- Remediation: log `redact_url(str(e))`.
- Verification: `tests/test_log_redaction.py` asserts the fake key is absent and
  `key=<redacted>` is present. Semgrep still flags the wrapped call statically; triaged false
  positive.

### SEC-2026-05 — Python Unix cron time injection (MEDIUM, fixed)
- File: `engine/src/scheduler/tasks.py` (`_install_unix_cron`)
- Root cause: config time strings were split and interpolated into crontab without validation.
- Remediation: `_validated_cron_time()` requires two numeric ranges `00–23` / `00–59` and
  zero-pads before formatting.
- Verification: `tests/test_scheduler_tasks.py` covers rejection of injected/out-of-range times.

### SEC-2026-06 — Dashboard unescaped condition/verdict fields (LOW, fixed)
- File: `engine/src/dashboard/app.py` (`_detail_page`)
- Root cause: `condition` and `verdict` were interpolated into HTML without `html.escape`.
- Remediation: `html.escape(str(...))` for both fields; `verdict_class` stays whitelisted.
- Verification: `tests/test_dashboard.py::test_detail_page_escapes_condition_and_verdict` and
  browser-level escaping tests in `tests/test_dashboard_ui.py`.

### SEC-2026-07 — Dependency update hardening (MEDIUM, updated)
- File: `.github/dependabot.yml`
- Remediation: weekly pip updates for `/engine` and `github-actions` updates with
  `cooldown: default-days: 7`; stale `cargo` entry removed with the Rust workspace.
- Verification: YAML parsed; CI pins GitHub Actions by SHA and uses `permissions: contents: read`.

### Additional hardening during consolidation
- `variants/http/deal_hunter_http.py`: removed `Access-Control-Allow-Origin: *` from responses.
  Loopback default and mandatory bearer token remain; non-loopback binding requires an explicit
  token. The server runs native code and must not be exposed directly to the internet; use an
  authenticated tunnel if remote access is required.
- `engine/src/llm/local_coordinator.py`: local backend requests are restricted to `http`/`https`
  (`_is_http_url`), blocking `file://` and other urllib schemes.
- `bridge/deal_hunter_bridge.py`: `deals_reports` path containment (only report suffixes inside
  the report folder may be read; absolute paths outside are rejected) and negative numeric
  arguments are rejected; `deals_search` validates `max_price > 0`, `min_price >= 0`,
  `min_price <= max_price` and known shop ids before opening a browser.

## E. Residual Risks

- **Informational — local `.env` secrets:** `engine/.env` is git-ignored and not committed, but
  contains live provider keys in plaintext on disk. Keep ignored; consider OS keychain storage
  and rotation if ever exposed.
- **Informational — ignored artifacts:** local browser profiles, flows recordings and saved
  state can contain session cookies or third-party tokens. They are ignored and must never be
  committed or bundled; `tools/sync_payload.py` copies only git-tracked files.
- **Informational — HTTP tunnel exposure:** if the HTTP variant is exposed via a tunnel for
  ChatGPT Actions/n8n, the bearer token is the access control boundary. Use TLS, a strong token
  and restrict network reachability.
- **Informational — development LLM path:** the engine's development CLI can still contact
  configured model providers; the plugin/MCP/HTTP/skill bridge blocks `_chat` and calls no
  model. Keep the bridge's deterministic interception intact.
- **Not tested dynamically:** no local HTTP target was started for Nuclei; Shannon/Strix were
  not authorized. HTTP/MCP/UI behaviour is covered by unit/behavioural tests rather than active
  exploitation.

## F. Verification

- `engine` test suite (excluding slow multi-browser `tests/test_dashboard_ui.py`):
  **895 passed, 11 skipped** in 1m29s.
- `tests/test_dashboard_ui.py` (27 Chromium/Firefox/WebKit tests): **27 passed** in 4m23s.
- Totals for the final tree: **922 passed, 11 skipped**.
- Connector checks: `node tests/plugin/smoke.mjs` 55 checks OK;
  `python tests/plugin/check_manifest.py` 191 checks OK; `python tools/check_bridge.py`
  168 checks OK; `python tools/sync_payload.py --check` up to date.
- `python tools/check_types.py`: both connector and engine pools clean.
- `gitleaks`, `semgrep`, `trivy`, `osv-scanner` results as in section B.

## G. Recommendations

1. Keep model provider keys out of commits and rotate any key that was ever written to logs or
   shared; verify `.env` stays untracked.
2. Keep MCP stdio-only; if remote MCP is ever needed, run it behind an authenticated tunnel.
3. Keep the HTTP variant on `127.0.0.1` or behind TLS + a strong bearer token; never restore
   wildcard CORS.
4. Keep Dependabot cooldowns and SHA-pinned GitHub Actions; run gitleaks/Semgrep/Trivy/OSV in
   CI when practical.
5. Do not add a model provider back into the plugin, MCP, HTTP or skill surfaces; the calling
   agent judges the listings and the bridge remains deterministic.

## H. Verification pass 2026-12-20

Re-ran the checks on the current tree after the plugin packaging changes.

| Check | Result |
|---|---|
| gitleaks (worktree: engine/src, bridge, variants, tools, tests/plugin, plugin) | 0 leaks |
| gitleaks (git history, 443 commits) | 0 leaks |
| semgrep (`p/python`, `p/secrets`) | 2 findings, both the same `logger.warning` at `engine/src/llm/client.py:678` (and its packaged copy). The logged values are the provider name, HTTP status, `redact_url(str(e))` and the env-var name; no credential is printed. False positive, kept for the record. |
| trivy fs (vuln, secret, misconfig) | 0 vulnerabilities, 0 secrets, 0 misconfigurations (run with `--skip-db-update`: the DB download from mirror.gcr.io timed out) |
| osv-scanner (`engine/requirements.txt`, `engine/uv.lock`) | 0 known vulnerabilities |
| nuclei / shannon / strix | not installed; no active web pentest performed |
| HTTP variant (local, token `DEAL_HUNTER_TOKEN`) | `/health` ok; `POST /tools/deals_status` without token -> 401; with token -> ok; invalid JSON -> `BAD_JSON` |
| Playwright dashboard UI suite | 27 passed (Chromium, Firefox, WebKit; includes axe accessibility checks when the axe package is installed) |

No new security defects were found, so no code changed in this pass.

- `engine/src/searcher/sessions.py` + `bridge/deal_hunter_bridge.py`: `deals_login forget`
  now validates the site id against a strict slug regex before building the cookie path;
  a traversal value such as `../../config` is rejected with `BAD_ARGUMENT` instead of
  resolving outside the session folder. Covered by `tests/test_sessions.py` and
  `tools/check_bridge.py`.

## I. Review 2026-12-26

| Severity | Finding | State |
|---|---|---|
| Medium | HTTP variant: concurrent calls shared one working directory, one set of engine patches and one stdout | fixed: calls run one at a time |
| Medium | HTTP variant: a token holder could set `output_dir` to any folder and read `.md`/`.json`/`.csv`/`.xlsx` files from it through `deals_reports` | fixed: `output_dir` and `cdp_endpoint` are refused over HTTP |
| Low | HTTP variant: unlimited request body, refused requests left their body in a kept-alive connection, token compared with `==`, engine path shown without a token | fixed |
| Low | MCP variant: engine output reached stdout and could corrupt the protocol | fixed |

Covered by `tests/plugin/test_surfaces.py`.
