# secure-socket-access Specification

## Purpose

Defines restricted local socket access between the production collector and API while preserving the owner-only development socket default and rejecting unauthorized local access.

## Requirements

### Requirement: Restricted runtime directory
Production SHALL place the collector socket inside a dedicated non-world-accessible runtime directory under `/run` (for example `/run/moto-dev-center`) with mode `0750`, owned by the collector service user and a dedicated collector communication group. The directory SHALL NOT reside in shared `/tmp` or be writable by group or other users.

#### Scenario: Runtime directory permissions are restricted
- **WHEN** the production runtime directory is provisioned
- **THEN** it is under `/run`, mode `0750`, owned by the collector service user and restricted collector group, with no world permissions

#### Scenario: Unsafe runtime directory is refused
- **WHEN** production socket group mode is configured for a directory that is missing, not a directory, symlinked, writable by group/other, or has world permissions
- **THEN** collector startup fails clearly without creating a broadly accessible socket

### Requirement: Restricted group socket ownership and mode
In production the collector SHALL create its Unix domain socket owned by the collector service user and the dedicated collector communication group with mode `0660`. Only the collector service user and the API service user as a member of that restricted group SHALL be able to exchange protocol messages; world-readable or world-writable socket modes SHALL never be used.

#### Scenario: API in restricted group connects
- **WHEN** the API service user is a member of the dedicated collector group and connects to the production socket
- **THEN** it can traverse the runtime directory and complete protocol requests successfully

#### Scenario: Unauthorized local user is rejected
- **WHEN** a local user outside the collector and API services attempts to list or connect to the production socket
- **THEN** the operating system denies directory traversal or socket access and no protocol exchange occurs

### Requirement: Atomic safe socket creation
The collector SHALL create the production socket without a window where it is world-accessible and SHALL set final ownership and mode only after verifying the configured runtime directory and group. The socket SHALL be created with restrictive umask behavior and group ownership from the start or before use.

#### Scenario: Socket is never world-accessible
- **WHEN** the collector starts in production group mode
- **THEN** at no point after socket creation are world permissions present and the final mode is `0660`

#### Scenario: Invalid group or mode fails before binding
- **WHEN** production socket configuration names an unusable group, invalid mode, or insecure directory mode
- **THEN** startup fails before a socket is bound or the parent directory is modified

### Requirement: Development socket default preserved
When production socket group configuration is not explicitly provided, the collector SHALL keep the existing user-only `0600` socket behavior and default `/tmp/moto-dev-center-collector.sock` path. Enabling group access SHALL be explicit and SHALL NOT weaken development defaults.

#### Scenario: Development mode remains owner-only
- **WHEN** the collector runs with only the socket path configured as today
- **THEN** the socket is created with mode `0600` and no group access configuration is applied

#### Scenario: Existing socket path safety is preserved
- **WHEN** a regular non-socket file exists at the configured socket path
- **THEN** the collector refuses to overwrite or delete it in both development and production modes
