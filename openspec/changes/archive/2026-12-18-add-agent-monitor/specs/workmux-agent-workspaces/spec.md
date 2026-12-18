# Spec Delta

## MODIFIED Requirements

### Requirement: Agent status tracking compatibility documented
The repository documentation SHALL record verified Workmux 0.1.286 and Pi 1.10.0 status compatibility, state that native Workmux tracking is unsupported in the containerized architecture, and describe the opt-in project-scoped Pi status bridge and manual restricted host-directory prerequisite. It MUST NOT claim live status support unless verified.

#### Scenario: Compatibility findings are documented
- **WHEN** a developer reads the development tooling documentation
- **THEN** it identifies the verified host Workmux and Pi versions, explains that Workmux native status requires host Workmux/tmux access unavailable in the container, and states that native status tracking is unsupported

#### Scenario: Unsupported status is not presented as live
- **WHEN** agent status tracking is not verified for the native Workmux and Pi combination
- **THEN** documentation and project automation describe it as unsupported or diagnostic rather than displaying a false live status

#### Scenario: Opt-in Pi status bridge is documented
- **WHEN** a developer wants to enable agent monitoring
- **THEN** the documentation describes the project-scoped opt-in Pi extension, the `MOTO_AGENT_STATUS_DIR` metadata bridge, the manually provisioned restricted runtime directory and bind mount, and the privacy and no-global-configuration boundaries
