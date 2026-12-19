# Spec Delta

## MODIFIED Requirements

### Requirement: Restricted bridge directory boundary
The extension SHALL write only into the explicitly configured dedicated runtime directory, MUST NOT create the directory when it is missing, MUST refuse paths resolving inside `/srv/pi` or the tracked repository, and MUST write records atomically with restricted permissions. A host-to-container bridge directory MUST be a manually provisioned restricted location rather than a shared world-accessible directory.

#### Scenario: Missing or forbidden bridge directory is refused
- **WHEN** the configured status directory is missing, not a directory, or resolves inside `/srv/pi` or the repository
- **THEN** the extension makes no status writes and does not create directories

#### Scenario: Restricted metadata writes
- **WHEN** the extension writes or replaces a status record in the default mode
- **THEN** it uses an atomic temporary-file replace with `0600` permissions and a filename derived from a safe hash rather than raw session input

## ADDED Requirements

### Requirement: Group-restricted production bridge mode
The extension SHALL support an explicit opt-in production group bridge mode for a separate collector service user. In that mode it SHALL require a manually provisioned directory owned by the current user with the configured restricted group and `0750` mode, write records atomically as `0640` files in that group, and refuse mismatched-group or world-accessible targets. Without explicit group configuration, owner-only behavior SHALL remain.

#### Scenario: Valid production group bridge writes restricted records
- **WHEN** the bridge directory is owned by the current user with the configured restricted group and `0750` mode
- **THEN** the extension writes atomic record replacements with mode `0640` and that group without creating or changing the directory

#### Scenario: Unsafe production bridge is refused
- **WHEN** the configured directory has wrong ownership, a different group, world permissions, or a symlink
- **THEN** the extension writes no status records and does not modify permissions or directories

#### Scenario: Default behavior stays owner-only
- **WHEN** no production bridge group is configured
- **THEN** the extension continues to require and write only owner-only `0700` directory and `0600` records and refuses group-accessible targets
