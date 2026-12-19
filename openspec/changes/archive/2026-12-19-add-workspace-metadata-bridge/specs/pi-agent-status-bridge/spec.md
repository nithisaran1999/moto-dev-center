# Spec Delta

## MODIFIED Requirements

### Requirement: Bridge compatibility and documentation
Documentation SHALL record the verified Workmux 0.1.286 and Pi 1.10.0 compatibility findings, state that native Workmux agent status tracking is unsupported in the containerized architecture, describe the opt-in project-scoped Pi bridge, and document the manual restricted host-directory prerequisite and environment configuration without claiming unverified live status.

#### Scenario: Compatibility findings are explicit
- **WHEN** a contributor reads the documentation
- **THEN** it explains why host Workmux native status cannot work without host Workmux/tmux access and how the opt-in Pi bridge reports metadata instead

#### Scenario: Opt-in host prerequisite is documented
- **WHEN** a developer enables agent monitoring
- **THEN** the documentation describes manually creating and restricting a dedicated metadata directory outside `/srv/pi` and the repository, configuring `MOTO_AGENT_STATUS_DIR` for the Pi extension and either the collector in direct development mode or the workspace publisher in production bridge mode, and never changing global Pi or Workmux configuration

## ADDED Requirements

### Requirement: Production publication through workspace publisher
In production bridge mode, Pi lifecycle metadata SHALL flow from the opt-in project-scoped extension into a manually provisioned restricted metadata directory readable by the workspace publisher, then be validated and included in the publisher snapshot consumed by the collector. The production collector MUST NOT read the raw Pi metadata directory or any Pi configuration/session path.

#### Scenario: Publisher collects opted-in Pi metadata
- **WHEN** a trusted project runs Pi with the extension and a manually provisioned `MOTO_AGENT_STATUS_DIR`, and the publisher is configured to read that directory
- **THEN** the publisher validates records with the existing schema and publishes minimal agent lifecycle metadata in its snapshot for collector consumption

#### Scenario: Collector never reads raw Pi metadata
- **WHEN** production bridge mode is active
- **THEN** the collector receives agent metadata only from the validated publisher snapshot and has no access to the raw agent status directory, Pi configuration, Pi sessions, or transcripts

### Requirement: Multiple participating projects and explicit opt-in visibility
The bridge SHALL support agent records from multiple participating projects whose Pi sessions use the status bridge, associating each record by exact canonical workspace path with discovered projects or linked worktrees. Projects that do not include the extension or do not configure the status directory SHALL remain invisible, and the system MUST NOT claim there are no agents in non-participating projects.

#### Scenario: Multiple projects participate
- **WHEN** Pi sessions in multiple opted-in projects write valid status records to the configured directory
- **THEN** the publisher publishes metadata for all participating sessions and associates each agent with its exact project or linked worktree

#### Scenario: Non-participating project is not claimed empty
- **WHEN** only some discovered projects opt into the status bridge
- **THEN** documentation and UI describe visibility as limited to participating projects and do not assert absence of agents in other projects

#### Scenario: Unmatched opted-in agent remains truthful
- **WHEN** an opted-in agent workspace does not match any discovered project or worktree
- **THEN** the published record preserves the workspace path and unmatched association without inventing a project or branch

### Requirement: Preserve private Pi configuration and sessions
The extension, publisher, collector, API, and UI SHALL access only the minimal lifecycle metadata fields and SHALL NOT read, copy, publish, log, or expose Pi configuration files, credentials, prompts, transcripts, session JSONL files, tool payloads, or model output. Repository automation SHALL NOT create host directories or modify global Pi/Workmux configuration for production publication.

#### Scenario: Private Pi data is excluded end to end
- **WHEN** Pi sessions contain prompts, transcript files, credentials, and model output alongside status metadata
- **THEN** published snapshots and API responses contain only allowed lifecycle metadata fields and no private Pi content

#### Scenario: Host prerequisites stay manual
- **WHEN** production Pi metadata publication is planned or installed
- **THEN** repository automation documents the manual directory/extension prerequisites and does not create host directories or edit global Pi/Workmux configuration

### Requirement: Pi metadata production tests
Automated tests SHALL use temporary status directories and fixture metadata to verify multiple participating projects, exact project/worktree association, opt-in invisibility semantics, schema validation/staleness reuse, publisher inclusion, collector bridge consumption, and exclusion of private Pi files without reading real sessions or configuring global Pi.

#### Scenario: Pi publication fixture suite runs
- **WHEN** the workspace bridge test workflow runs
- **THEN** it verifies multi-project Pi metadata publication, association, privacy exclusions, and collector isolation using temporary fixtures
