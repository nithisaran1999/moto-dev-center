# Spec Delta

## ADDED Requirements

### Requirement: Owner-mediated Jobs runner does not activate the dedicated executor
The manually invoked same-owner Jobs runner SHALL remain outside the deferred dedicated-executor architecture. It SHALL NOT introduce a distinct executor identity, service/socket/protocol, ACL or `safe.directory` provisioning, systemd unit, or native isolation claim, and SHALL reuse the reviewed owner CLI implementation.

#### Scenario: Owner runner preserves the feasibility decision
- **WHEN** owner-mediated execution is implemented, packaged, or reviewed
- **THEN** it runs directly as the existing workspace owner after explicit confirmation and the dedicated executor remains deferred with its exact-path and distinct-UID blockers unchanged

#### Scenario: No dedicated executor evidence is inferred
- **WHEN** owner-runner fixture or native acceptance succeeds
- **THEN** documentation records same-owner execution only and does not claim dedicated-identity isolation, ACL/sticky-bit enforcement, exact-path trust provisioning, or production executor activation
