# Spec Delta

## Purpose

Defines the modular monolith structure of the repository and the safety boundaries that keep the initial control-plane foundation extensible without prematurely exposing host-level capabilities.

## ADDED Requirements

### Requirement: Cargo workspace structure
The repository SHALL contain a root Cargo workspace with three member crates at `crates/api`, `crates/collector`, and `crates/core`. Each member SHALL have its own manifest and SHALL build as part of the workspace.

#### Scenario: Workspace compiles all members
- **WHEN** a developer runs the workspace build from the repository root
- **THEN** `api`, `collector`, and `core` all compile successfully as workspace members

### Requirement: Modular monolith crate boundaries
The workspace SHALL organize responsibilities so that `crates/api` owns the HTTP interface and process lifecycle, `crates/core` owns shared domain contracts, and `crates/collector` is reserved for future host data collection without implementing real collectors in this change.

#### Scenario: API process depends on shared core contracts
- **WHEN** the API binary starts
- **THEN** it uses shared types from the workspace rather than duplicating domain contracts, and the collector crate contains no active host collection behavior

### Requirement: Foundation safety boundaries
The bootstrap SHALL NOT access the Docker socket, execute arbitrary shell commands, implement real host collectors, implement authentication or production deployment, or introduce Redis or PostgreSQL dependencies.

#### Scenario: Reviewing added dependencies and runtime access
- **WHEN** the bootstrap change is reviewed
- **THEN** no Docker socket access, arbitrary command execution endpoint, real host collector, authentication flow, deployment automation, Redis dependency, or PostgreSQL dependency is present
