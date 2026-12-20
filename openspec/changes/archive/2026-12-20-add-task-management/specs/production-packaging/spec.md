# Spec Delta

## ADDED Requirements

### Requirement: Task data preservation across release switches and rollback
Releases SHALL NOT contain task databases or writable task state; persistence SHALL live outside releases. Switching or rolling back releases MUST NOT modify, replace, or delete task data. Legacy rollback SHALL preserve the database while task functionality is absent/unavailable; task-capable rollback SHALL use preserved data; validation failure SHALL leave active release, services, and database unchanged.

#### Scenario: Legacy rollback preserves task data
- **WHEN** an operator rolls back from a task-capable release to a retained release without task support
- **THEN** the task database remains byte-for-byte present in its state directory, no migration or deletion occurs, and the legacy deployment does not claim task data was reset

#### Scenario: Rollback between task-capable releases keeps tasks available
- **WHEN** an operator rolls back to a retained compatible task-capable release
- **THEN** the release switches atomically and the preserved task database remains available with its existing tasks and schema state

#### Scenario: Incompatible rollback fails safely
- **WHEN** rollback validation rejects a target release because of compatibility, checksum, or deployment configuration
- **THEN** the active release, running services, and task database remain unchanged and task data is not migrated or deleted

### Requirement: Releases never enable task access implicitly
Versioned release content SHALL NOT include task enablement configuration, trusted origins, task database files, or task state directories. Installing or switching releases MUST NOT turn task access on; task access remains disabled unless an operator has explicitly activated the current deployment, and rollback to a release without task support leaves task access unavailable while preserving data.

#### Scenario: Install and legacy rollback do not enable tasks
- **WHEN** a release is installed or rolled back to a legacy release without an explicit prior task activation
- **THEN** task access remains disabled, no task state-directory write grant is added by the release content, and existing task data remains untouched

#### Scenario: Explicit activation is deployment-owned
- **WHEN** a task-capable release is installed while production defaults remain disabled
- **THEN** task enablement, canonical origin configuration, and state-directory write access come only from reviewed deployment-owned environment/unit configuration rather than release assets or upgrade defaults
