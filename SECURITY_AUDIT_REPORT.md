# Security Audit Report

Workspace: `D:/AI/Projekty/DealHunter` (Python app in `src/`, Rust workspace in `rust/`)
Branch/HEAD at start: `master` @ `b8fb786`, clean working tree.
Date: 2026-12-15

## A. Executive Summary

The workspace is a local-first deal search application: a Python CLI/browser
automation app and a Rust rewrite (CLI, MCP server, Cindy plugin, desktop
automation). There is no server deployment, no container/IaC, and no
authentication layer to audit - the attack surface is local: scraped
marketplace content, configuration files, the plugin FFI boundary, the MCP
stdio interface, and the LLM provider integrations.

Five verified issues were found and fixed (1 High, 3 Medium, 2 Low), plus CI
hardening. The most important is a real credential leak: the Gemini API key was
written in plaintext into `data/scheduled.log` when the LLM client logged a
retry URL and an HTTP error that embeds the URL. The remaining risks are
informational (git history contains an old browser profile, third-party keys in
saved HTML artifacts, unmaintained dependency advisories).

## B. Scan Coverage

| Tool | Version | Mode | Status |
|---|---|---|---|
| gitleaks | 8.30.1 | working tree + full git history (582 commits) | executed |
| semgrep | 1.189.0 | `p/python`, `p/rust`, `p/secrets`, 199 rules, 315 files | executed |
| OSV database | - | `querybatch` API over `rust/Cargo.lock` + `requirements.txt` (384 packages) | executed as a substitute |
| trivy | - | filesystem / IaC | NOT installed |
| osv-scanner | - | lockfiles | NOT installed (OSV API used instead) |
| nuclei | - | dynamic web scanning | NOT run - no running local web target and no authorization for active testing |
| shannon / strix | - | AI pentest | NOT run - requires explicit approval and an isolated deployment |

Not scanned: `rust/target/` build artifacts, `data/`, `browser_profile/`
(local state); `.git` internals. Desloppify was excluded per the brief.

## C. Findings Summary

| Severity | Initial | Fixed | Remaining |
|---|---|---|---|
| Critical | 0 | 0 | 0 |
| High | 1 | 1 | 0 |
| Medium | 3 | 3 | 0 |
| Low | 2 | 2 | 0 |
| Informational | 4 | 0 | 4 |

## D. Detailed Findings

### SEC-01 - API key written to logs (HIGH, fixed)
- Files: `src/llm/client.py` (`_post_with_retry`, HTTP error handling), `data/scheduled.log`
- Root cause: retry logging and exception logging printed the full request URL; Gemini carries the key in `?key=...`.
- Evidence: gitleaks `gcp-api-key` x32 in `data/scheduled.log` line 1780 (`...generateContent?key=<masked>`); `.env` is gitignored and was never committed.
- Remediation: `redact_url()` masks `key/api_key/token/secret` query values before logging (all log sites), existing log entries redacted (32 occurrences), regression test `tests/test_log_redaction.py`.
- Verification: manual assertion of `redact_url` passes (pytest collection needs `pytest_asyncio`, absent locally but present in CI); gitleaks rescan of the working tree now reports 0 findings outside `.env`/saved HTML.
- Note: the key was stored in plaintext on disk - **rotate the Gemini key** (and review OpenRouter/Mistral keys) at your provider. Rotation was not performed automatically.

### SEC-02 - PowerShell command injection (MEDIUM, fixed)
- File: `rust/deal-hunter-core/src/scheduler.rs` (`install_windows_tasks`)
- Root cause: executable path, task name and trigger time were interpolated into a PowerShell script without quoting.
- Impact: a crafted `config.yaml` (task name/time containing `'`) could execute arbitrary PowerShell.
- Remediation: `ps_quote()` (single quotes, `''` escaping) applied to every interpolated value; task name stripped of quotes.
- Verification: builds; scheduler code paths unchanged otherwise.

### SEC-03 - SSRF in the HTTP fetcher (MEDIUM, fixed)
- File: `rust/deal-hunter-core/src/browser.rs` (`HttpSession::goto`)
- Root cause: URLs taken from scraped listing links were fetched without restriction, so a malicious listing page could point at `127.0.0.1`, RFC1918, metadata endpoints (`169.254.169.254`) etc.
- Remediation: `is_public_http_url()` allows only `http`/`https` and rejects loopback/private/link-local/unspecified hosts, `.local`/`.internal` names and non-http schemes.
- Verification: 2 new unit tests (`blocks_local_and_private_targets`, `allows_public_http_urls`) pass; live search still returns deals.

### SEC-04 - `static mut` plugin global, UB under concurrency (MEDIUM, fixed)
- File: `rust/deal-hunter-core/src/plugin.rs` (`cindy_entry`), earlier also `deal-hunter-plugin/src/lib.rs`
- Root cause: unsynchronized mutable global read/written from async calls (Rust 2024 rejects this; it is data-race prone).
- Remediation: `OnceLock<tokio::sync::Mutex<Option<Arc<CindyPlugin>>>>` in both places.
- Verification: builds; plugin ABI run (`gpu_run` example) initializes and returns deals.

### SEC-05 - UTF-8 slicing panic in report previews (LOW, fixed)
- Files: `rust/deal-hunter-core/src/plugin.rs`, `mcp.rs`
- Root cause: `&content[..500]` panics on a multi-byte character boundary - a crafted listing text could crash the tool call.
- Remediation: `content.chars().take(500).collect::<String>()`.

### SEC-06 - CI workflow hardening (LOW, fixed)
- File: `.github/workflows/ci.yml`
- Issue: actions referenced by mutable tags; default (write-capable) token permissions.
- Remediation: pinned `actions/checkout` and `actions/setup-python` to commit SHAs, added `permissions: contents: read`.
- Verification: YAML parses; workflow unchanged otherwise.

### SEC-07 - Browser profile in git history (INFORMATIONAL)
- gitleaks (history): 4 hits in `browser_profile/Default/Secure Preferences` and `browser_profile/Local State` (3 commits range history, 582 commits scanned).
- The directory is now ignored and untracked, but the data remains in history. Removing it requires a history rewrite - **needs your approval**. Consider rotating any credentials synced with that browser profile.

### SEC-08 - Third-party API key embedded in saved Alza pages (INFORMATIONAL)
- `flows/alza_02_nav.html` / `alza_03_nav.html` contain an embedded `mapyApiKey` belonging to the page's JS bundle, not to you. Files are untracked; do not commit them.

### SEC-09 - Live credentials in `.env` (INFORMATIONAL)
- `.env` contains OpenRouter/Gemini/Mistral keys; it is gitignored and untracked. Keep it that way; `.env.example` holds no values. Consider an OS keychain or secret manager for long-term storage.

### SEC-10 - Unmaintained dependency advisories (INFORMATIONAL)
- After the earlier dependency upgrade: `chrono` (via sqlx), `fxhash` (via scraper/selectors), `unsafe-libyaml` (via serde_yaml, deprecated).
- No fixed version is available within the current dependency constraints; these are "unmaintained" notices, not vulnerabilities. The previously reported `rsa` advisory and SQLite CVE are already resolved.

## E. Changes Implemented

| File | Change |
|---|---|
| `src/llm/client.py` | `redact_url()`; all credential-bearing URLs/errors masked before logging |
| `tests/test_log_redaction.py` | regression tests for URL redaction |
| `data/scheduled.log` | 32 leaked credential occurrences redacted in place (gitignored) |
| `rust/deal-hunter-core/src/browser.rs` | SSRF guard `is_public_http_url()` + 2 unit tests |
| `rust/deal-hunter-core/src/scheduler.rs` | PowerShell quoting via `ps_quote()` |
| `rust/deal-hunter-core/src/plugin.rs` | `OnceLock<Mutex>` global; UTF-8-safe preview |
| `rust/deal-hunter-core/src/mcp.rs` | UTF-8-safe preview |
| `.github/workflows/ci.yml` | SHA-pinned actions, `permissions: contents: read` |

## F. Remaining Risks

- DNS rebinding can still bypass the SSRF host check (the guard validates the URL, not the resolved IP at connect time).
- Git history still contains the old browser profile (SEC-07) - needs approval for a history rewrite.
- API keys should be rotated since the Gemini key sat in a plaintext log (SEC-01).
- FFI functions are `unsafe extern "C"` with documented contracts; a misbehaving host could still pass invalid pointers.
- Unmaintained dependency advisories (SEC-10).
- No dynamic testing (Nuclei/Shannon/Strix) was performed - there is no running web service in this workspace.

## G. Verification

- `cargo build --release` (whole workspace): success.
- `cargo test --workspace`: 10 passed, 0 failed (8 existing + 2 new SSRF tests).
- Plugin ABI run (`examples/gpu_run.rs`): init rc=0, 13 tools, `deals_search` rc=0 with deals and no report files.
- `redact_url` assertions: pass. Pytest collection locally requires `pytest_asyncio` (present in CI).
- Semgrep after fixes: 10 findings, all triaged - 5 `unsafe` (audited FFI), 2 `current-exe` (own binary path for task creation), 1 `args` (demo example), 1 credential-logging rule now a false positive because the value is redacted.
- gitleaks after fixes: 4 working-tree hits, all triaged (`.env` x2, third-party key in saved HTML x2).
- OSV: 3 unmaintained notices, 0 known vulnerabilities.

## H. Recommendations

1. Rotate the Gemini key (and check the others) at the provider.
2. Approve a git history cleanup for `browser_profile/` (e.g. `git filter-repo`) and force-push only after a backup.
3. Add `pytest_asyncio` to the local dev environment (CI already has it) and run the new test there.
4. Pin remaining CI actions to SHAs and add a dependency-review job.
5. Consider resolving the host at connect time (or an allowlist of marketplace domains) to close the DNS-rebinding gap.

No commit or push was performed: the changes above are in the working tree, awaiting your authorization.
