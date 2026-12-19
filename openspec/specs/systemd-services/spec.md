# systemd-services Specification

## Purpose

Defines separate, hardened systemd services for the production API and collector, including dedicated unprivileged accounts, lifecycle behavior, boot persistence, graceful shutdown, and journald logging.

## Requirements

### Requirement: Separate API and collector services
Production SHALL run the API and collector as two separate systemd services with distinct dedicated unprivileged system users. The collector service user SHALL not run the API or web assets, and the API service user SHALL not own the collector socket or collector data reads.

#### Scenario: Services run under distinct accounts
- **WHEN** both production services are active
- **THEN** the API process runs as the API service user and the collector process runs as the collector service user, neither as root or a login user

#### Scenario: API independent of collector lifecycle
- **WHEN** the collector service is stopped or fails
- **THEN** the API service remains running and reports collector disconnection while continuing to serve existing endpoints and cached snapshots

### Requirement: Automatic startup and restart policy
Both services SHALL be enabled for automatic startup after host reboot with a bounded restart policy for unexpected exits. A clean service stop SHALL NOT be restarted indefinitely.

#### Scenario: Services start after reboot
- **WHEN** the host boots with both units enabled and host prerequisites available
- **THEN** both services start without operator intervention and become ready

#### Scenario: Unexpected crash is restarted
- **WHEN** either service exits unexpectedly
- **THEN** systemd restarts it according to the configured bound and logs the restart

### Requirement: Graceful shutdown
The systemd units SHALL send a termination signal with a bounded stop timeout so the API drains in-flight HTTP requests and refresh tasks and the collector drains bounded in-flight connections and removes its socket before exit.

#### Scenario: Service stop drains work
- **WHEN** an operator stops or restarts either service
- **THEN** the process performs graceful shutdown within the configured timeout and exits cleanly without leaving the collector socket behind

### Requirement: Journald logging
Both services SHALL emit structured logs to the systemd journal with configurable filters and SHALL NOT log credentials, secrets, transcripts, private Pi content, remote URLs, or sensitive data.

#### Scenario: Logs are available through journald
- **WHEN** either service starts, handles requests, encounters a failure, and stops
- **THEN** `journalctl` shows its structured lifecycle and error logs without sensitive content

### Requirement: Service hardening
Production units SHALL apply systemd sandboxing appropriate to each role: no privilege escalation, read-only system filesystem, private temporary directory, restricted runtime writes, no new privileges, and no unnecessary network or home-directory access. The collector SHALL receive read-only access only to explicitly configured host data paths.

#### Scenario: Services cannot write to host system or repositories
- **WHEN** the hardened services run
- **THEN** they cannot modify system files, release assets, repositories, or user configuration, and writable runtime access is limited to required service paths

#### Scenario: Collector has no general home access
- **WHEN** the hardened collector service inspects its filesystem view
- **THEN** unrelated home directories, SSH material, and Pi credentials/sessions are not readable through service-level exposure
