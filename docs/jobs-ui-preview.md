# Temporary Jobs UI preview (loopback HTTPS, isolated fixture)

Operator-accessible preview of the session-gated `/jobs` Dashboard using the completed isolated HTTPS acceptance fixture. **Development/test only**: temporary self-signed localhost certificate, temporary Argon2id test passphrase, temporary `0700` SQLite database, and fixture discovery data served by a local mock collector socket. Never touches production state, credentials, or services; never executes workspace commands or launches agents.

Prerequisites: `just build` (release API binary and static SPA). Bind is strictly `127.0.0.1`; expose it to your browser only via VS Code port forwarding or an SSH tunnel.

## Start

```bash
python3 scripts/jobs-ui-preview.py start --port 18443
```

The command prints the HTTPS URL, certificate fingerprint, test passphrase, fixture project paths, forward command, and cleanup command. Omit `--port` to auto-assign a loopback port.

Forward to your local browser (from the operator machine, not on the host):

```bash
ssh -L 18443:127.0.0.1:18443 <user>@<host>
```

Or use VS Code **Ports → Forward a Port → 18443** and open `https://localhost:18443/jobs`.

## HTTPS certificate validation

The certificate is self-signed for `CN=localhost` with `SAN=DNS:localhost,IP:127.0.0.1`. Compare the fingerprint printed at startup with:

```bash
openssl x509 -in /tmp/moto-jobs-ui-preview/cert.pem -noout -fingerprint -sha256
curl --cacert /tmp/moto-jobs-ui-preview/cert.pem https://localhost:18443/api/health
```

Browsers will show a temporary certificate warning (`NET::ERR_CERT_AUTHORITY_INVALID`); accept the localhost exception only after verifying the fingerprint matches, or import `/tmp/moto-jobs-ui-preview/cert.pem` as a temporary trusted CA. Never accept an unrecognized fingerprint.

## Test login

- Passphrase: `preview-test-passphrase`
- Fixture discovered project: `/tmp/moto-jobs-preview-project` (also `/tmp/moto jobs O'Brien fixture` for command-quoting inspection)

This credential exists only for the temporary preview; no production credential is used or stored.

## Browser acceptance checklist

1. `/api/health` returns HTTP 200 `{"status":"ok"}`; `/jobs` shows the login form and **no** connected-backend claim while unauthenticated.
2. Sign in with the test passphrase; session indicator shows expiry and a Logout button.
3. Create a `fix_bug` (and optionally `refactor`) job selecting the discovered fixture project; confirm character counters and no command/argv/env field.
4. Select the draft, review immutable instructions as plain text and the non-authoritative advisory preview arguments (no native CLI fingerprint claim), then **Mark reviewed**.
5. Open **Approve with step-up…**, verify canonical web job digest and pinned base commit, re-enter the passphrase, and click **Approve explicitly**.
6. View the read-only manual handoff bundle; reload and confirm no state change or duplicate approval consumption. Inspect the quoted `preview` and `create --confirm --expected-fingerprint '<NATIVE_CLI_FINGERPRINT_FROM_PREVIEW>'` commands; **do not execute them**.
7. Record an operator outcome (e.g. `partial_failure`), confirm the terminal `handed off (operator-reported)` badge and the explicit "not verified execution success" notice.
8. Click **Logout** and confirm the login form returns and `/api/jobs` requires sign-in again.
9. Optional negative checks: stale discovery (mock collector refresh), expired session/approval, concurrent updates, and browser reload after approval (one-time authorization bound to the prior session).

## Cleanup

```bash
python3 scripts/jobs-ui-preview.py stop
```

This terminates the loopback TLS proxy, API, and mock collector, then deletes `/tmp/moto-jobs-ui-preview` (certificate, key, temporary jobs SQLite database, and logs). Verify no listeners remain on the chosen port.
