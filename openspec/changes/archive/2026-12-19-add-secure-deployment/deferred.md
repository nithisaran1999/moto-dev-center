# Deferred tasks

The following integrations and verification tasks are deferred outside `add-secure-deployment`. The current production deployment keeps project discovery, the Pi bridge, and Docker monitoring disabled.

## Deferred tasks

- [ ] `add-workspace-metadata-bridge`: Design/implement a separate read-only metadata bridge that discovers all Git repositories under `/home/moto/projects`, includes linked Git worktrees automatically, supports GitHub and GitLab, unifies personal and company projects in one dashboard with no separate environments or access categories, publishes Git/Worktree/OpenSpec/Pi metadata, avoids per-repository ACL provisioning, keeps the production collector isolated from source code/credentials/transcripts, and preserves read-only/freshness behavior.
- [ ] Verify real project/worktree/OpenSpec/Pi workspace metadata discovery and isolation on the native host in `add-workspace-metadata-bridge`; not required for the system-monitoring-only deployment.
- [ ] Separate approved change: design and verify an isolated native-host Docker monitoring gateway. Docker monitoring remains disabled with no Docker socket/group access for production services.
- [ ] Production Pi agent status bridge remains disabled; the future workspace metadata bridge owns production Pi metadata publishing without exposing credentials, prompts, transcripts, or model output.
