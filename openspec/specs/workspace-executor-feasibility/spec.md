# workspace-executor-feasibility Specification

## Purpose

Defines planning-only feasibility criteria for safe workspace creation execution models, resolving the ownership, trust, isolation, and compatibility blockers deferred by the manual workspace-operator MVP.

## Requirements

### Requirement: Creation-only feasibility scope and model comparison
The feasibility evaluation SHALL be planning-only, limited to workspace creation and ownership compatibility, and SHALL compare at least three execution models: dedicated executor identity, owner-mediated execution with explicit approval, and the existing manual operator CLI with a controlled job handoff mechanism.

#### Scenario: Evaluation covers three models within creation scope
- **WHEN** the feasibility evaluation is reviewed
- **THEN** it documents all three named models with creation-only criteria and explicitly excludes cleanup execution, automatic Pi/agent launch, production executor services, new accounts, ACL grants, and web mutation endpoints

#### Scenario: No execution assets are produced
- **WHEN** the feasibility change is applied or validated
- **THEN** no executor binary, service unit, socket, state store, account/group, ACL grant, safe.directory registration, or `/api/workspace-operations/*` route is added or activated

### Requirement: New evidence or architecture per prior spike blocker
The evaluation SHALL NOT repeat the archived fixture-only spike as evidence; for each unresolved blocker it SHALL identify the specific new native evidence or architecture that would resolve it.

#### Scenario: Prior blockers are addressed with new evidence
- **WHEN** exact per-worktree `safe.directory`, distinct-UID/ACL/sticky enforcement, and owner Workmux/DevContainer usability are assessed
- **THEN** the record names concrete native-host proof or architectural change for each blocker and labels any unproven claim as an unresolved blocker

#### Scenario: Fixture-only results are not promoted
- **WHEN** fixture observations from the previous spike are cited
- **THEN** they are labeled as historical fixture evidence only and never as native distinct-UID or production acceptance

### Requirement: Exact-path Git worktree trust criteria
The evaluation SHALL require a measurable exact-path Git trust strategy for dynamically created linked worktrees that avoids wildcard `safe.directory`, automatic `chown`, and global Git config changes.

#### Scenario: Dynamic worktree exact-path trust is proven
- **WHEN** native Git 2.56.1 evidence is specified for a dynamically created linked worktree
- **THEN** the criterion requires successful owner and candidate-executor Git read/write status on that exact path without `*` trust, parent-prefix-only trust, or ownership change

#### Scenario: Forbidden trust mechanisms are rejected
- **WHEN** a candidate model depends on wildcard trust, chown, or global/system Git configuration
- **THEN** the evaluation rejects that model for production adoption unless an explicitly approved exact-path registration mechanism replaces it

### Requirement: Native distinct-UID isolation proof criteria
The evaluation SHALL specify native allow/deny proof criteria for real distinct non-root identities, including shared worktree-root protection, `.git` ref protection, sticky-bit/default-ACL behavior, and denial of unauthorized repositories, credentials, Pi private data, and host sockets.

#### Scenario: Distinct-UID allow and deny checks are measurable
- **WHEN** native proof criteria are defined for a dedicated executor identity
- **THEN** they require read/write success only on authorized worktree paths and verified denial on unrelated repositories, `.ssh`, `/srv/pi`, credentials, Pi sessions, Docker socket, and host tmux socket

#### Scenario: Shared root and ref protection is verified
- **WHEN** a candidate execution model grants access to a shared worktree root
- **THEN** native criteria require sticky/default-ACL or equivalent proof that one workspace's owner cannot delete or rewrite another workspace's worktree or Git refs

### Requirement: Workmux and persistent DevContainer compatibility criteria
The evaluation SHALL require proof that creation under each candidate model preserves normal owner Workmux 0.1.286 and persistent `dev-moto-dev-center` usability at identical host/container absolute paths without per-worktree containers or added socket mounts.

#### Scenario: Owner usability is preserved
- **WHEN** worktree creation compatibility is evaluated
- **THEN** criteria require owner Git/Workmux/DevContainer operations on the created worktree to succeed without sudo, ACL widening, or ownership repair

#### Scenario: Container topology is unchanged
- **WHEN** a candidate model is assessed for DevContainer compatibility
- **THEN** it preserves the single persistent container, the sibling worktree root mount, read-only `/srv/pi`, SSH agent forwarding, and absence of Docker and host tmux socket mounts

### Requirement: Credential and SSH agent isolation criteria
The evaluation SHALL verify that no candidate model grants executor or job access to private SSH keys, the host SSH agent socket, `/srv/pi`, credentials, Pi transcripts, or provider data.

#### Scenario: Credential and agent boundaries remain intact
- **WHEN** credential and SSH isolation is evaluated across the three models
- **THEN** each model records how existing owner-only SSH forwarding and credential boundaries are preserved without new mounts, shared `~/.ssh`, or widened group membership

#### Scenario: Unapproved credential access is rejected
- **WHEN** a model requires access to SSH agent sockets, private keys, or credential files to create worktrees
- **THEN** the evaluation rejects that requirement as out of boundary

### Requirement: Least-privilege failure recovery criteria
The evaluation SHALL require any candidate model to preserve read-only preview, fingerprint-bound confirmation, immediate revalidation, fixed non-force Git argv, structured outcomes, and manual recovery guidance without automatic retry, force, deletion, or partial-failure concealment.

#### Scenario: Failure recovery is conservative
- **WHEN** a candidate model is evaluated for least-privilege execution
- **THEN** it retains no automatic retry, branch deletion, force, fetch, merge, commit, push, or Workmux/tmux/container/Pi launch and reports structured recovery guidance

### Requirement: Future authenticated web-based job suitability assessment
The evaluation SHALL compare the three models against a future authenticated web-based job boundary, distinguishing the current single-operator Tailnet and Origin CSRF model from future authentication/authorization requirements without adding web mutation endpoints now.

#### Scenario: Suitability is recorded without new privileges
- **WHEN** fix-bug or refactor web job suitability is compared
- **THEN** the record states required authentication, explicit approval, auditability, and privilege boundaries for each model while keeping the API and Dashboard execution-free

### Requirement: Preview fingerprint is not authentication or a signature
The evaluation record SHALL state that the `moto-workspace-operator` preview SHA-256 fingerprint is an integrity binding between reviewed preview and confirmed create, and is NOT authentication, authorization, or a digital signature.

#### Scenario: Fingerprint limitations are explicit
- **WHEN** the handoff boundary is reviewed
- **THEN** the record states the fingerprint does not prove confirmer identity, grant CLI permission, or sign a policy decision, and that Tailnet trust and Origin CSRF remain non-authentication

### Requirement: Controlled job handoff safety boundaries
The proposed Model 3 handoff SHALL specify immutable request parameters, explicit operator confirmation, stale request rejection, and credential isolation without adding runtime endpoints or privileges.

#### Scenario: Immutable and confirmed parameters
- **WHEN** a reviewed preview is handed off for confirmation
- **THEN** only allowlisted canonical fields pinned at preview are accepted, no free-form argv/env/shell/fetch/force or post-preview edits are permitted, and creation requires explicit operator `--confirm` with exact fingerprint and immediate revalidation

#### Scenario: Stale requests and credential exposure are rejected
- **WHEN** a handoff request is stale or contains sensitive material
- **THEN** pinned base commit, bounded freshness/expiry, and immediate revalidation reject divergent requests, and no SSH agent socket, private key, `/srv/pi` content, credential, Pi transcript, or task content is included or accessible to API/Dashboard/UI

### Requirement: Capability status classification
The decision record SHALL explicitly distinguish existing implemented capabilities, proposed job handoff capabilities, unverified native isolation requirements, future owner-mediated execution, and the blocked dedicated executor architecture.

#### Scenario: Status categories are separated
- **WHEN** the evaluation record is reviewed
- **THEN** each capability is labeled in exactly one status category and no unverified native isolation requirement or blocked executor capability is presented as implemented or accepted

### Requirement: Measurable feasibility decision record
The evaluation SHALL produce a decision record with the recommended execution model, unresolved blockers, required native evidence, pass/fail exit criteria, and explicit preservation of deferred disaster recovery tasks `2.3`, `4.3`, and `5.3`.

#### Scenario: Decision record is complete and falsifiable
- **WHEN** the feasibility evaluation is finalized
- **THEN** the record names one recommended model, lists measurable native acceptance gates and blockers, and leaves `2.3`, `4.3`, and `5.3` deferred and unchecked
