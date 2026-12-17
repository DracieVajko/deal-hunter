# Security Audit Report

Workspace: `D:/AI/Projekty/DealHunter` (Python app in `src/`, Rust workspace in `rust/`)
Branch/HEAD at start: `desloppify/code-health` @ `9b7fe31`, clean working tree.
Audit date: 2026-12-17

## A. Executive Summary

DealHunter is a local-first deal search app: a Python CLI/browser automation app
(`src/`) and a Rust workspace (`rust/`: CLI, MCP server, Cindy plugin, desktop
helpers). There is no hosted server deployment, container or IaC in the
repository. The attack surface is local: scraped marketplace content, local
config files, browser automation, the local HTTP/MCP transports, the plugin FFI
boundary and LLM provider integrations.

This audit found and fixed 7 issues (1 High, 5 Medium, 1 Low):
- the Rust MCP `sse`/`http` transports bound to `0.0.0.0` with permissive CORS
  and no authentication;
- Unix cron command/config injection in the Rust scheduler, and cron time
  injection in the Python scheduler;
- an SSRF guard bypass in the Rust HTTP fetcher (IPv6 special ranges, IPv4-mapped
  IPv6, redirects, DNS resolution and single-label hostnames);
- a regression in cloud LLM error logging where a `requests.RequestException`
  could write a URL containing `?key=` to logs;
- unescaped dashboard fields (`condition`, `verdict`) from results JSON;
- outdated GitHub Dependabot configuration (no cooldown, missing cargo/actions
  ecosystems).

No known vulnerable dependency versions were found by OSV-Scanner or Trivy.
No complete secret values are printed in this report.

## B. Scan Coverage

| Tool | Version | Mode / Scope | Result |
|---|---|---|---|
| gitleaks | 8.30.1 | git history (432 commits) and `src/` worktree, redacted | history: 0 leaks; `src/`: 0 leaks |
| gitleaks | 8.30.1 | full working tree (3.04 GB incl. ignored artifacts) | 47 hits, all in ignored/local artifacts (`.env`, browser profile, `flows/*.html`, `.venv`, `rust/target`) |
| semgrep | 1.189.0 | `p/python`, `p/rust`, `p/secrets`; 199-375 rules / 343 files | baseline 23 findings → after fixes 10 findings (triaged) |
| trivy | 0.77.0 | filesystem: vuln + secret + misconfig, skipping `rust/target`, `.venv`, local data | 0 vulnerabilities / 0 secrets / 0 misconfigs; scanned `rust/Cargo.lock`, `uv.lock` |
| osv-scanner | 2.7.1 | source scan (`requirements.txt`, `uv.lock`) | 0 known vulnerabilities |
| nuclei | not installed | dynamic scan | NOT run — no running local web target designated and no active-testing approval |
| shannon / strix | not installed | AI pentest | NOT run — requires explicit approval and isolated deployment |

Excluded from static scans: `rust/target/` (build artifacts), `.venv/`,
`data/`, `browser_profile/`, `flows/`, `results/`, `reports/` (local state and
generated artifacts), and `*.db`. `.env` is git-ignored and was inspected only
by scanner metadata; no secret values were printed.

## C. Findings Summary

| Severity | Initial | Fixed | Remaining |
|---|---|---|---|
| Critical | 0 | 0 | 0 |
| High | 1 | 1 | 0 |
| Medium | 5 | 5 | 0 |
| Low | 1 | 1 | 0 |
| Informational | 5 | 0 | 5 |

## D. Detailed Findings

### SEC-2026-01 — MCP HTTP/SSE transports exposed on all interfaces without auth (HIGH, fixed)
- Files: `rust/deal-hunter-mcp/src/main.rs`
- Root cause: `run_sse_server`/`run_http_server` bound `TcpListener` to
  `0.0.0.0:<port>` and added `tower_http::cors::CorsLayer::permissive()`. The
  endpoints (`/sse`, `/mcp`) accept MCP `tools/call` with no authentication, so
  anyone able to reach the port could invoke search/history/report tools.
- Evidence: `TcpListener::bind(format!("0.0.0.0:{}", port))` and
  `.layer(CorsLayer::permissive())` in `rust/deal-hunter-mcp/src/main.rs`
  (pre-fix lines ~213–216).
- Remediation: added `--host` argument defaulting to `127.0.0.1`; both transports
  bind to that host; removed permissive CORS layer; logging now includes host.
  Remote binding requires an explicit operator option.
- Verification: `cargo check -p deal-hunter-mcp` passes; `cargo test --workspace`
  passes (11 core tests + workspace crates).

### SEC-2026-02 — Unix cron injection from scheduler config (MEDIUM, fixed)
- File: `rust/deal-hunter-core/src/scheduler.rs` (`ScheduleInstaller::install_unix_cron`)
- Root cause: `task.name`, `trigger_value` hour/minute, executable path and repo
  path were interpolated verbatim into crontab lines. A crafted `config.yaml`
  could inject additional cron entries/newlines or shell metacharacters.
- Remediation: validate `HH:MM` (`00–23`/`00–59`), allowlist task-name
  characters, reject CR/LF in paths, and POSIX single-quote (`sh_quote`) the
  repository path, executable and job name.
- Verification: new Rust unit test `cron_validation_rejects_injection_and_quotes_values`
  passes; `cargo test -p deal-hunter-core` passes.

### SEC-2026-03 — SSRF guard bypass in Rust HTTP fetcher (MEDIUM, fixed)
- File: `rust/deal-hunter-core/src/browser.rs` (`is_public_http_url`, `HttpSession`)
- Root cause: the previous guard only blocked IPv6 loopback/unspecified; it
  allowed IPv6 link-local/unique-local and IPv4-mapped private addresses,
  single-label hostnames, DNS names resolving to private IPs, and did not
  re-validate HTTP redirects (reqwest default follows redirects).
- Remediation:
  - `is_public_ip()` rejects private/loopback/link-local/broadcast/multicast/
    documentation IPv4, IPv6 loopback/unspecified/multicast/ULA/link-local and
    unwraps IPv4-mapped IPv6 before checking;
  - hostnames require a dot and `.localhost` is blocked;
  - `host_resolves_publicly()` resolves DNS and requires every resolved address
    to be public before the request;
  - reqwest client uses a custom redirect policy that rejects redirects to
    non-public or non-resolving-public hosts (max 10 redirects).
- Verification: expanded `browser::security_tests` (IPv6 ULA/link-local,
  IPv4-mapped IPv6, single-label host) pass; workspace tests pass.
- Residual: DNS rebinding TOCTOU between preflight resolution and connect is
  still possible without pinning the resolved address in a custom connector;
  see F.

### SEC-2026-04 — Cloud LLM exception logging could leak API key in URL (MEDIUM, fixed)
- File: `src/llm/client.py`
- Root cause: `except (requests.RequestException, ...) as e: logger.warning(... {e})`
  logged raw exception text; `requests` connection errors include request URLs,
  and Gemini carries `?key=<api-key>`. The HTTPError branches were already
  redacted, but this branch was not.
- Remediation: log `redact_url(str(e))` for the broad exception branch as well.
- Verification: new test `test_cloud_request_exception_log_is_redacted` asserts
  the fake key does not appear in logs and `key=<redacted>` does; semgrep rule
  on this line is now a static false positive because the value is wrapped in
  `redact_url()`.

### SEC-2026-05 — Python Unix cron time injection from config (MEDIUM, fixed)
- File: `src/scheduler/tasks.py` (`_install_unix_cron`)
- Root cause: `hour, minute = time_str.split(":")` inserted config values into a
  crontab line without digit/range validation; a crafted `schedule.tasks[].times`
  entry could inject cron syntax.
- Remediation: `_validated_cron_time()` requires two numeric fields, ranges
  `00–23`/`00–59`, and zero-pads values before formatting.
- Verification: new tests `test_validated_cron_time_rejects_injection_and_out_of_range`
  and `test_install_unix_cron_refuses_injected_time` pass.

### SEC-2026-06 — Dashboard unescaped condition/verdict fields (LOW, fixed)
- File: `src/dashboard/app.py` (`_detail_page`)
- Root cause: `d.condition` and `d.verdict.title()` were interpolated into HTML
  without `html.escape`, unlike `title`/`prompt`/`site_name`. Results JSON is
  local, but a tampered/corrupted report could inject markup into the loopback
  dashboard.
- Remediation: `html.escape(str(...))` for condition text and verdict label in
  all rendered occurrences; `verdict_class` remains whitelisted to
  `buy/watch/skip`.
- Verification: new `test_detail_page_escapes_condition_and_verdict` passes
  (927 Python tests total).

### SEC-2026-07 — CI dependency update hardening (MEDIUM, fixed)
- File: `.github/dependabot.yml`
- Root cause: only pip ecosystem was configured with weekly updates and no
  cooldown; semgrep flagged missing cooldown and cargo/github-actions were not
  covered while workflows pin GitHub Actions by SHA.
- Remediation: added `cooldown: default-days: 7` for pip, plus `cargo`
  (`/rust`) and `github-actions` (`/`) weekly update entries with cooldown.
- Verification: YAML parsed successfully; workflow files remain SHA-pinned with
  `permissions: contents: read`.

## E. Changes Implemented

| File | Security improvement |
|---|---|
| `src/llm/client.py` | redact `RequestException` messages before logging |
| `src/llm/local_coordinator.py` | restrict local backend requests to `http`/`https` (block `file://` and other urllib schemes) |
| `src/dashboard/app.py` | HTML-escape `condition` and `verdict` fields |
| `src/scheduler/tasks.py` | validate `HH:MM` before inserting into crontab |
| `rust/deal-hunter-mcp/src/main.rs` | default bind `127.0.0.1`, `--host` option, remove permissive CORS |
| `rust/deal-hunter-core/src/scheduler.rs` | validate/quote Unix cron values and job names + tests |
| `rust/deal-hunter-core/src/browser.rs` | block IPv6/mapped/single-label/private-DNS and unsafe redirects + tests |
| `.github/dependabot.yml` | cooldown + cargo/github-actions ecosystems |
| `tests/test_log_redaction.py` | regression test for cloud exception log redaction |
| `tests/test_dashboard.py` | regression test for escaped condition/verdict |
| `tests/test_scheduler_tasks.py` | regression tests for cron time validation/injection |
| `tests/test_local_coordination.py` | regression test refusing non-http local backend endpoint |
| `SECURITY_AUDIT_REPORT.md` | this report |

No dependencies were upgraded or added. No credentials were printed, modified
or rotated. No commit or push was performed; all changes remain in the working
tree for authorization.

## F. Remaining Risks

- **Informational — local `.env` secrets:** `.env` is git-ignored and not
  committed, but contains live provider API keys in plaintext on disk (Gemini,
  Mistral, and referenced OpenRouter env names). Keep it ignored and consider
  an OS keychain/secret manager; rotate keys if any were ever exposed.
- **Informational — gitleaks ignored artifacts:** full worktree scan hits 47
  entries in ignored local artifacts: `.env` (2), browser profile caches/prefs,
  `flows/alza_*.html` (third-party page key), `.venv`, and `rust/target`
  incremental objects. None are tracked and git history has 0 leaks; do not
  commit these directories.
- **Informational — residual SSRF DNS-rebinding window:** preflight DNS and
  connect-time resolution are separate; a hostile DNS name could rebind between
  them. A custom reqwest resolver pinned to validated public addresses would
  close this fully.
- **Informational — FFI boundary:** `rust/deal-hunter-plugin` exposes `unsafe
  extern "C"` functions with documented pointer/length contracts; a misbehaving
  host can still pass invalid pointers. This is an accepted ABI contract risk.
- **Informational — Semgrep FFI/SQL/log false positives:** remaining 10 semgrep
  findings are `unsafe` FFI/example code, `current_exe()` for scheduled task
  creation, and the now-redacted logger call. Storage `Table` SQL uses internal
  constant identifiers with bound values; no untrusted identifiers reach these
  f-strings. Dynamic urllib findings in `local_coordinator.py` were removed by
  restricting requests to `http`/`https` endpoints.
- **Not tested dynamically:** no local HTTP target was started for Nuclei and
  Shannon/Strix were not authorized; web dashboard/UI behavior is covered by
  existing unit/Playwright tests rather than active exploitation.

## G. Verification

Executed after fixes:
- `python -m pytest -q -p no:cacheprovider`: **927 passed, 11 skipped** (2m35s)
- `cargo test --workspace --manifest-path rust/Cargo.toml`: **passed** (core
  11 tests incl. new cron/SSRF tests; all workspace unit/doc tests 0 failures)
- `cargo check -p deal-hunter-mcp`: **passed**
- `gitleaks detect --source .` (history, redacted): **0 leaks** (432 commits)
- `gitleaks detect --no-git --source src`: **0 leaks**
- `semgrep` after fixes: **10 findings**, triaged as FFI unsafe/example,
  `current_exe` task install, and redacted logger false positive
- `trivy fs` and `osv-scanner scan source`: **0 known vulnerabilities** in
  `requirements.txt`, `uv.lock`, `rust/Cargo.lock`
- Python cron/dashboard/log-redaction focused tests: 21 passed; local-coordination hardening test passes

## H. Recommendations

1. Rotate any provider API keys that were ever written to logs or shared; verify
   `.env` remains untracked (`.gitignore` already covers it).
2. Continue binding MCP HTTP/SSE to `127.0.0.1`; if remote access is ever
   required, place it behind an authenticated tunnel/proxy rather than
   restoring `0.0.0.0` + permissive CORS.
3. Pin validated DNS results in a custom reqwest resolver if the HTTP backend
   is used against untrusted links at scale.
4. Keep Dependabot cooldowns and SHA-pinned GitHub Actions in place; run
   `gitleaks`, Semgrep, Trivy and OSV-Scanner in CI when practical.
5. Review whether `local_coordinator.py` endpoints should be restricted to
   loopback explicitly; current code accepts operator-configured HTTP(S) endpoints.
