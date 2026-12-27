# Final disaster recovery acceptance report (`verify-disaster-recovery`)

**Status:** 19 of 22 tracked native acceptance tasks complete on direct operator-confirmed evidence; **3 tasks remain unchecked/deferred** (`2.3`, `4.3`, `5.3`).

**Operator-approved closure (2026-12-27):** the operator explicitly approved final acceptance of `verify-disaster-recovery` at **19/22 completed tasks** with `2.3`, `4.3`, and `5.3` explicitly deferred or unverified as documented below. Following operator confirmation of those three incomplete tasks through the standard OpenSpec archival workflow, the change is **archived at `openspec/changes/archive/2026-12-27-verify-disaster-recovery/`** and its delta requirements are synced into `openspec/specs/deployment-operations/spec.md`. No commit, merge, or deploy is performed by repository automation.

**Baseline release:** `0.1.0-cb0be56` on native Arch Linux (systemd 262, glibc 2.44); five production services (`api`, `collector`, `workspace-publisher`, `docker-publisher`, `ai-usage-publisher`), loopback-only API binding, tailnet-only Tailscale Serve HTTPS, owner-only SQLite state, restricted bridges, and manual Workspace Operator CLI.

## Evidence classes (never conflate)

- **Fixture:** isolated temporary-root tests (`91` Bun deployment fixtures including the 115-assertion uninstall/reinstall/failed-reinstall-rollback case, `16 + 4 + 11 + 6 + 3` Python `unittest` DR suites), container-built acceptance-only artifact checks, isolated temporary-directory restore, and same-UID container helper integration tests. Fixtures never substitute for native or live evidence.
- **Native fixture acceptance:** hash-pinned distinct-UID fixture-only acceptance with real privilege drop to owner UID/GID `65534` — disposable Docker integration **13/13** (`DOCKER_TEST_EXIT_CODE=0`) and native Arch Linux `dr-review-v8` **13/13** (`EXIT_CODE=0`), helper SHA-256 `e49a10be4f0fc85046a18d06a17aab4ca85baa3601b1468aec1e41b35e4914a9`, verifier `0446dabbe8a3c19203347a0d6c545e337effd25e495fc1b3921241d8b6ec2525`, acceptance harness `206e526590d027336c389dac77da3183d6e1d0bf8ea0dfccbada91f26b6e64ab`.
- **Current native:** operator-confirmed read-only/dry-run Phase B checks and Phase C production maintenance-window drills on `0.1.0-cb0be56`.
- **Historical:** earlier-release native evidence (for example RC1 isolated restore, `0.1.0-a4e1c45` reboot, 2026-12-25 CLI acceptance). Historical records never replace fresh pre-drill backups or current baseline checks.

## Completed drill evidence (19 tasks)

| Tasks | Drill / evidence | Sanitized outcome |
| --- | --- | --- |
| `1.1-1.4`, `7.1-7.3` | 2026-12-26 fresh online backups + isolated restores for Tasks and AI Usage | Both schemas `user_version` `1`; stored backups `/var/backups/moto-dev-center/tasks-20261226T072454Z.sqlite3` and `ai-usage-20261226T072454Z.sqlite3` with passing SHA-256 checks; source identities and owner permissions preserved; no live replacement; all five services active |
| `1.1`, `1.2`, `2.1`, `2.2`, `6.1-6.3` | 2026-12-26 approved 20-minute retained-release rollback `0.1.0-cb0be56` → `0.1.0-a3895e3` → return to retained `0.1.0-cb0be56` without reinstalling | Both activations health-passed on attempt `1/15`; final verification `08:02:49 UTC`; task count `1`, AI local event count `1389`, schemas `1`, DB permissions/ownership preserved; **slight verification-window overrun recorded honestly** |
| `3.1-3.3` | 2026-12-27 approved production Live Task Database Restore using `dr-review-v8`, backup label `20261227T040044Z` | `RESTORE_OK`, `EXIT_CODE=0`; task count `1` before/after; task inode `3222311` → `4757239`; AI usage inode unchanged `2951776`; both schemas `1`; all three backup/recovery checksums verified; all five services active; health/isolation passed. Restore `04:05:25 UTC`, final verification `05:06:22 UTC`; **maintenance-window overrun recorded honestly** (61 minutes from restore to final verification). No AI usage database replacement |
| `4.1-4.2` | 2026-12-27 approved 30-minute production Uninstall & Reinstall Drill, backup label `20261227T083822Z` | Start `08:38:22 UTC`, uninstall `08:45:52 UTC`, final verification `08:47:39 UTC` (**within window**); exact five deployment units removed; all five services restored including approved Docker monitoring reactivation; DB identities/ownership/permissions preserved; both databases passed integrity checks before reinstall; both backup checksums valid; initial verification reported missing native collector provenance and passed on first retry without changes; final API health, isolation, and Tailscale verification passed (`FINAL_VERIFICATION_PASSED`, `EXIT_CODE=0`). **Boundary:** independent credential and repository preservation beyond default uninstall scope and passing production/isolation verification was not separately recorded and is not claimed |
| `5.1-5.2` | 2026-12-27 approved 30-minute Host Reboot & Recovery Drill, backup label `20261227T091046Z` | Start `09:10:46 UTC`, new boot `09:12:24 UTC`, final verification `09:14:35 UTC`; boot ID `f8562225-f83e-4945-a958-155e4d956342` → `e5ed072e-246a-4c2c-8276-1aa3ff548f93`; production services recovered automatically; health and isolation verification passed; task count `1` and AI usage local event count `1676` preserved; DB identities/ownership/permissions preserved; both fresh backup checksums passed; Tailscale boundary preserved; worktree status unchanged (`POST_REBOOT_VERIFICATION_COMPLETED`, `EXIT_CODE=0`) |

## Deferred and unverified tasks (3)

| Task | Status | Boundary |
| --- | --- | --- |
| `2.3` | **Unchecked / unverified natively** | Native rollback/re-upgrade failure injection and automatic-recovery failure were not exercised (both activations succeeded on attempt `1/15`). Failure-handling behavior is covered only by deployment fixtures. Do not create unapproved destructive failures. |
| `4.3` | **Deferred / unchecked** | Optional destructive uninstall flags (`--purge-release-root`, `--remove-accounts`) were intentionally omitted and never executed. No claim of preservation for paths those flags would remove; separate explicit approval required. |
| `5.3` | **Unchecked / unverified natively** | All production services and task/AI state recovered automatically after reboot; no production service or task-state recovery failure occurred, so production failure recovery was not natively exercised. The DevContainer SSH agent bind-mount source failure and workaround below are a **separate development environment recovery**, not production recovery evidence. |

## Separate development environment recovery finding (not production)

After the 2026-12-27 reboot, the existing `dev-moto-dev-center` container failed to start because its SSH agent bind-mount source disappeared. The operator restored the old socket path using a private directory and symlink to the current valid SSH agent socket; the original container started successfully without rebuilding. This is recorded as a **temporary development environment recovery workaround**, separate from production recovery and not counted toward task `5.3`.

**Future work (not implemented in this change):** define a durable SSH agent mount strategy for the DevContainer (for example a stable host socket path or an explicit post-reboot mount refresh) without mounting private keys or writing to `/srv/pi`.

## Additional claim boundaries and future work

- Live AI Usage database replacement remains **out of scope**; rollback schema guards (`ai_usage_schema_version`) and data/credential isolation remain authoritative.
- Unrelated-service, repository, `/home` ACL, `/srv/pi`, credential-content, and local Pi input preservation was not independently audited by a full ledger diff during the uninstall/reinstall drill beyond default uninstall scope and passing production/isolation verification; no such independent preservation is claimed.
- No independent external-network access test was performed or is claimed beyond loopback and Tailscale Serve status/boundary checks.
- No separate collector/publisher stale-to-fresh transition timing was recorded for the reboot beyond passing production verification; truthful unavailable-vs-zero semantics remain required.
- Future live-restore maintenance windows should include additional buffer for final verification (2026-12-27 live restore overrun recorded honestly above).
- Sanitized evidence only: no env values, credentials, provider data, task contents, raw Pi content, transcripts, or private repository contents are recorded.

## Validation

`just deploy-check` (`bash -n`, Python AST, 16+4+11+6+3 `unittest` cases, 91 Bun deployment fixtures), OpenSpec validation for the updated main specs, `just check`, `just build`, and `git diff --check` are run against the final record. The change is archived with 19/22 tasks and the three deferred/unverified tasks remain unchecked in the archived `tasks.md`.
