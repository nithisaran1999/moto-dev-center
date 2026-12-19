# Spec Delta

## ADDED Requirements

### Requirement: Production group-restricted bridge validation
The collector SHALL support an explicit production group-restricted bridge mode while preserving owner-only `0700`/`0600` validation by default. In production mode the configured bridge directory SHALL be a non-symlink `0750` directory with the configured restricted group, and accepted records SHALL be direct regular `0640` files in that group. Invalid group configuration SHALL fail startup; mismatched ownership, group, symlinks, or world permissions SHALL report unavailable or be skipped.

#### Scenario: Valid group-restricted bridge is active
- **WHEN** production group mode is configured and the directory and direct regular records match the restricted owner/group/mode policy
- **THEN** the collector reports the Pi bridge integration as active and returns only validated metadata records

#### Scenario: Unsafe bridge or records are rejected
- **WHEN** the directory or record has world permissions, a symlink, or a group other than the configured restricted group
- **THEN** the collector reports unavailable or skips the record without reading private Pi content

#### Scenario: Invalid bridge group configuration fails startup
- **WHEN** the configured production bridge group identifier is malformed or unresolvable
- **THEN** collector startup fails with a clear configuration error

#### Scenario: Development owner-only validation remains default
- **WHEN** no production bridge group is configured
- **THEN** group- or world-accessible bridge directories and files are rejected and the existing `0700`/`0600` behavior is preserved
