# Spec Delta

## ADDED Requirements

### Requirement: Private-checkout Jobs schema helper execution
Jobs schema checks SHALL supply validated helper source to the owner-UID interpreter without requiring checkout traversal after privilege drop. They SHALL preserve read-only owner access, fail-closed validation, exact integer output, and existing repository permissions.

#### Scenario: Private reviewed helper remains readable without checkout access
- **WHEN** validation, install, upgrade, rollback, Jobs activation, or credential rotation reads an existing Jobs schema through either supported privilege-drop mechanism and the reviewed helper has a `0700` source ancestor inaccessible to the database owner
- **THEN** the privileged coordinator supplies only the validated helper source to the owner-UID interpreter, the database is opened read-only by its owner and never by root, output is exactly one sanitized integer schema version, and no checkout permission or repository grant changes

#### Scenario: Helper or schema validation failure remains fail-closed
- **WHEN** the helper source cannot be opened or validated before privilege drop, owner-UID execution fails, or the helper rejects the database path, identity, ownership, mode, sidecars, or schema value
- **THEN** the operation exits non-zero without mutation and without printing database rows, credentials, or unsanitized interpreter output

#### Scenario: Runuser requires a canonical verified owner account
- **WHEN** the `runuser` fallback resolves the numeric Jobs database owner UID
- **THEN** deployment requires one system-account entry and a reverse name lookup mapping to the same non-root UID, passes the canonical account name to `runuser`, and refuses missing, ambiguous, root, or mismatched resolution before Python or SQLite execution

### Requirement: Real distinct-UID Jobs schema reader regression
Deployment regression assets SHALL prove both privilege-drop paths beneath a `0700` helper-source ancestor using real distinct UIDs in isolated synthetic state. Unprivileged routine checks SHALL report this privileged case as skipped, not passed.

#### Scenario: Real distinct-UID fixture covers private helper access
- **WHEN** the explicitly privileged isolated schema-reader regression runs as root with existing non-root fixture identities
- **THEN** both `setpriv` and `runuser` paths execute the helper as a real database-owner UID distinct from the coordinator beneath a `0700` source ancestor, return only the expected integer, preserve database ownership/modes, and demonstrate that the owner cannot directly open the helper path

#### Scenario: Unprivileged quality checks handle privileged regression honestly
- **WHEN** deployment checks run without the root privileges required for real distinct-UID execution
- **THEN** ordinary synthetic helper and mocked operation coverage still runs, the real-UID case is reported as skipped rather than passed, and documentation provides the exact isolated native command required to execute it

#### Scenario: Fixture tests do not claim native production verification
- **WHEN** schema-reader regression fixtures complete or skip
- **THEN** no production database access, native deployment, live restore, Jobs activation, credential rotation, or service change is performed or claimed
