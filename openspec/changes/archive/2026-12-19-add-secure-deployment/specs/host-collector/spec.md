# Spec Delta

## MODIFIED Requirements

### Requirement: Unix domain socket configuration and lifecycle
The collector SHALL read its Unix domain socket path and optional production socket mode/group from environment configuration, retain user-only `0600` permissions by default, create production group sockets without any world-accessible window, safely handle a leftover socket at the configured path, and remove only the socket it created during graceful shutdown. It MUST reject unsafe production directory/mode/group settings and MUST NOT remove a regular non-socket file.

#### Scenario: Default socket is used
- **WHEN** the collector starts without a socket path or production group override
- **THEN** it listens on the documented default socket path with user-only `0600` permissions

#### Scenario: Custom socket path is used
- **WHEN** the collector starts with a valid socket path override
- **THEN** it listens on that path and does not listen on the default path

#### Scenario: Production restricted group socket is created
- **WHEN** the collector starts with explicit production socket group/mode configuration in a restricted `0750` runtime directory
- **THEN** it binds the socket owned by the collector user and restricted group with mode `0660`, without ever exposing world permissions

#### Scenario: Unsafe production socket configuration is rejected
- **WHEN** production socket group mode is configured with an unknown group, invalid mode, or missing/unsafe runtime directory
- **THEN** the collector fails startup before binding the socket or modifying the directory

#### Scenario: Graceful shutdown cleans up socket
- **WHEN** the collector receives SIGINT or SIGTERM
- **THEN** it stops accepting new connections, completes or times out in-flight work, removes the socket it created, and exits cleanly
