//! Manual operator CLI library for safe, creation-only workspace operations.
//!
//! The CLI runs as the existing non-root workspace owner, validates canonical
//! project/worktree paths, local base commit, branch names and protected
//! branches, requires preview-bound fingerprint confirmation, and runs a fixed
//! non-force Git argv without a shell. Dedicated executor automation is deferred.

pub mod git;
pub mod operator;

pub use operator::{CreateRequest, OperatorRequest, create_workspace, preview_workspace};
