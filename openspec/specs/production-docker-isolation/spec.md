# production-docker-isolation Specification

## Purpose

Defines production service Docker privilege isolation, disabled-by-default Docker monitoring, and the evaluation and approval requirements for any separately isolated read-only Docker metrics integration.

## Requirements

### Requirement: Docker monitoring disabled by default in production
Production service configuration SHALL keep Docker monitoring disabled by default (`MOTO_DOCKER_ENABLED` unset or `false`). With Docker disabled, the collector SHALL perform no Docker socket I/O and report the documented disabled Docker state.

#### Scenario: Default production collector has no Docker access
- **WHEN** the production collector starts with default deployment configuration
- **THEN** Docker monitoring is disabled, no Docker socket is opened, and container status reports disabled with empty inventory

#### Scenario: Enabling Docker without access degrades safely
- **WHEN** Docker enablement is configured but the service has no usable Docker socket access
- **THEN** the Docker snapshot reports unavailable without failing other collection domains or the API

### Requirement: Production services receive no Docker privilege
Neither the API service user nor the collector service user SHALL be a member of the `docker` group, receive supplementary Docker group membership, have `/var/run/docker.sock` mounted or readable through service configuration, or otherwise receive unrestricted Docker socket access. Deployment verification SHALL check unit configuration and service user groups.

#### Scenario: Unit and account inspection shows no Docker privilege
- **WHEN** an operator or verification script inspects both production units and service accounts
- **THEN** neither service has Docker socket access, Docker socket bind mounts, or `docker` group membership

#### Scenario: API remains free of Docker access
- **WHEN** the production API runs
- **THEN** it has no Docker socket path access and obtains container data only through the bounded collector protocol

### Requirement: Docker privilege risks documented
Documentation SHALL state that Docker daemon socket access is effectively root-equivalent on the host, that application-level API allowlists do not reduce that operating-system privilege, that the Docker socket must not be mounted into the DevContainer, and that repository automation never enables Docker access.

#### Scenario: Operator understands privilege risk
- **WHEN** an operator reads Docker deployment documentation
- **THEN** they find the privilege implications, approval requirement, and statement that no repository automation enables Docker monitoring or grants Docker group membership

### Requirement: Separately isolated integration evaluated before approval
Any optional Docker metrics integration SHALL be evaluated as a separately isolated, explicitly allowlisted service or gateway running under its own account and restricted socket access, never by granting the collector or API Docker privileges. The evaluation SHALL cover privilege boundary, data minimization, failure isolation, and update surface, and SHALL be documented as deferred unless explicitly approved and implemented in a separate change.

#### Scenario: Optional integration is evaluated and deferred
- **WHEN** the deployment design documentation is reviewed
- **THEN** it describes the separate isolated gateway approach, its remaining root-equivalent privilege risk, required explicit operator approval, and that this change implements and enables no Docker gateway

#### Scenario: No unsanctioned Docker integration is installed
- **WHEN** production deployment assets are inspected
- **THEN** they contain no Docker socket mount, Docker group grant, or enabled Docker gateway service
