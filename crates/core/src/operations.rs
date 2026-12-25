//! Shared workspace-operations contracts for the manual operator CLI MVP.
//!
//! Creation is executed only by an explicitly invoked CLI running as the
//! non-root workspace owner after preview and confirmation. Cleanup remains
//! strictly read-only preview/lifecycle evidence; no cleanup execution action
//! exists. Dedicated executor automation is deferred and is not part of these
//! contracts.

use serde::{Deserialize, Serialize};

pub const MAX_BRANCH_CHARS: usize = 128;
pub const MAX_PATH_CHARS: usize = 4096;
pub const MAX_MESSAGE_CHARS: usize = 256;
pub const MAX_PROTECTED_BRANCHES: usize = 32;
pub const DEFAULT_PROTECTED_BRANCHES: &str = "main,master";
pub const INSPECTION_TIMEOUT_MS: u64 = 5_000;
pub const EXECUTION_TIMEOUT_MS: u64 = 15_000;
pub const MAX_GIT_OUTPUT_BYTES: usize = 256 * 1024;
pub const FINGERPRINT_HEX_CHARS: usize = 64;
pub const OPERATOR_SCHEMA_VERSION: u8 = 1;

/// Bounded structured blocker code.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BlockerCode {
    InvalidInput,
    InvalidProject,
    InvalidBaseBranch,
    InvalidBranch,
    ProtectedBranch,
    BranchExists,
    RemoteBranchExists,
    PathExists,
    SymlinkPath,
    OutsideRoot,
    GitConfigUnsafe,
    HooksUnsafe,
    InspectionFailed,
    InspectionTruncated,
    PlanMismatch,
    ConfirmationRequired,
    MalformedWorktree,
    UnsupportedIdentity,
    NotSupported,
    InternalError,
}

impl BlockerCode {
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::InvalidInput => "invalid_input",
            Self::InvalidProject => "invalid_project",
            Self::InvalidBaseBranch => "invalid_base_branch",
            Self::InvalidBranch => "invalid_branch",
            Self::ProtectedBranch => "protected_branch",
            Self::BranchExists => "branch_exists",
            Self::RemoteBranchExists => "remote_branch_exists",
            Self::PathExists => "path_exists",
            Self::SymlinkPath => "symlink_path",
            Self::OutsideRoot => "outside_root",
            Self::GitConfigUnsafe => "git_config_unsafe",
            Self::HooksUnsafe => "hooks_unsafe",
            Self::InspectionFailed => "inspection_failed",
            Self::InspectionTruncated => "inspection_truncated",
            Self::PlanMismatch => "plan_mismatch",
            Self::ConfirmationRequired => "confirmation_required",
            Self::MalformedWorktree => "malformed_worktree",
            Self::UnsupportedIdentity => "unsupported_identity",
            Self::NotSupported => "not_supported",
            Self::InternalError => "internal_error",
        }
    }
}

/// Structured blocker with a bounded sanitized message.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Blocker {
    pub code: BlockerCode,
    pub message: String,
}

impl Blocker {
    #[must_use]
    pub fn new(code: BlockerCode, message: impl AsRef<str>) -> Self {
        Self {
            code,
            message: bounded_message(message.as_ref()),
        }
    }
}

/// The only executable action in this change. Cleanup execution does not exist.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OperationAction {
    CreateWorkspace,
}

/// Structured operation outcome.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OperationOutcome {
    Rejected,
    Succeeded,
    Failed,
    PartialFailure,
}

impl OperationOutcome {
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Rejected => "rejected",
            Self::Succeeded => "succeeded",
            Self::Failed => "failed",
            Self::PartialFailure => "partial_failure",
        }
    }
}

/// Validated canonical creation plan produced by preview and bound by fingerprint.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OperatorPlan {
    pub schema_version: u8,
    pub action: OperationAction,
    pub project_path: String,
    pub worktree_root: String,
    pub worktree_path: String,
    pub base_branch: String,
    pub base_commit: String,
    pub new_branch: String,
    pub protected_branches: Vec<String>,
    pub fingerprint: String,
}

/// Read-only preview result: either a plan or blockers, never both.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PreviewOutcome {
    pub plan: Option<OperatorPlan>,
    pub blockers: Vec<Blocker>,
}

/// Structured CLI result with explicit blockers and manual recovery guidance.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OperatorOutcome {
    pub action: OperationAction,
    pub outcome: OperationOutcome,
    pub plan: Option<OperatorPlan>,
    pub blockers: Vec<Blocker>,
    pub message: String,
    pub recovery_guidance: Option<String>,
}

/// Validate a strict MVP branch name.
pub fn validate_branch_name(value: &str) -> Result<(), String> {
    if value.is_empty()
        || value.len() > MAX_BRANCH_CHARS
        || value.trim() != value
        || value.starts_with('-')
        || value.ends_with('/')
        || value.ends_with('.')
        || value.ends_with(".lock")
        || value.contains("..")
        || value.contains("@{")
        || value.contains("//")
        || value.chars().any(|c| c.is_control() || c.is_whitespace())
    {
        return Err("invalid branch name".to_owned());
    }
    for (index, segment) in value.split('/').enumerate() {
        if segment.is_empty()
            || segment.starts_with('.')
            || segment.ends_with('.')
            || segment.ends_with(".lock")
            || (index == 0 && segment.starts_with('-'))
            || !segment.chars().all(|c| {
                c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '.' | '_' | '-')
            })
            || !segment
                .chars()
                .next()
                .is_some_and(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
        {
            return Err("invalid branch segment".to_owned());
        }
    }
    Ok(())
}

/// Deterministic branch-to-directory mapping used by Workmux conventions.
#[must_use]
pub fn branch_directory_name(branch: &str) -> String {
    branch.replace('/', "-")
}

/// Validate a canonical absolute path string without normalization.
pub fn validate_canonical_path(value: &str) -> Result<(), String> {
    if value.is_empty()
        || value.len() > MAX_PATH_CHARS
        || value.trim() != value
        || !value.starts_with('/')
        || value == "/"
        || value.contains('\0')
        || value.chars().any(char::is_control)
        || value.ends_with('/')
        || value.contains("//")
    {
        return Err("invalid canonical path".to_owned());
    }
    for segment in value.split('/').skip(1) {
        if segment.is_empty() || segment == "." || segment == ".." {
            return Err("invalid path segment".to_owned());
        }
    }
    Ok(())
}

/// Validate a lowercase SHA-1 or SHA-256 commit id.
pub fn validate_commit_id(value: &str) -> Result<(), String> {
    if !(value.len() == 40 || value.len() == 64)
        || !value
            .chars()
            .all(|c| c.is_ascii_digit() || matches!(c, 'a'..='f'))
    {
        return Err("invalid commit id".to_owned());
    }
    Ok(())
}

/// Validate a plan fingerprint string.
pub fn validate_fingerprint(value: &str) -> Result<(), String> {
    if value.len() != FINGERPRINT_HEX_CHARS
        || !value
            .chars()
            .all(|c| c.is_ascii_digit() || matches!(c, 'a'..='f'))
    {
        return Err("invalid plan fingerprint".to_owned());
    }
    Ok(())
}

/// Sanitize a bounded printable message.
#[must_use]
pub fn bounded_message(message: &str) -> String {
    let sanitized: String = message
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    let trimmed = sanitized.trim();
    if trimmed.is_empty() {
        "operation information unavailable".to_owned()
    } else {
        trimmed.chars().take(MAX_MESSAGE_CHARS).collect()
    }
}

/// Canonical SHA-256 fingerprint over the complete creation plan (excluding the
/// fingerprint field itself). Protected branches are sorted for stability.
#[must_use]
pub fn operator_plan_fingerprint(plan: &OperatorPlan) -> String {
    #[derive(Serialize)]
    struct FingerprintInput<'a> {
        schema_version: u8,
        action: OperationAction,
        project_path: &'a str,
        worktree_root: &'a str,
        worktree_path: &'a str,
        base_branch: &'a str,
        base_commit: &'a str,
        new_branch: &'a str,
        protected_branches: &'a [String],
    }
    let mut protected = plan.protected_branches.clone();
    protected.sort();
    let input = FingerprintInput {
        schema_version: plan.schema_version,
        action: plan.action,
        project_path: &plan.project_path,
        worktree_root: &plan.worktree_root,
        worktree_path: &plan.worktree_path,
        base_branch: &plan.base_branch,
        base_commit: &plan.base_commit,
        new_branch: &plan.new_branch,
        protected_branches: &protected,
    };
    let canonical = serde_json::to_vec(&input).unwrap_or_default();
    sha256_hex(&canonical)
}

/// Compute lowercase SHA-256 hex without external dependencies.
#[must_use]
pub fn sha256_hex(data: &[u8]) -> String {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4,
        0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe,
        0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f,
        0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7,
        0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc,
        0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
        0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116,
        0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
        0xc67178f2,
    ];
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];
    let bit_len = (data.len() as u64).wrapping_mul(8);
    let mut padded = data.to_vec();
    padded.push(0x80);
    while padded.len() % 64 != 56 {
        padded.push(0);
    }
    padded.extend_from_slice(&bit_len.to_be_bytes());
    for chunk in padded.chunks_exact(64) {
        let mut w = [0u32; 64];
        for (i, word) in chunk.chunks_exact(4).enumerate() {
            w[i] = u32::from_be_bytes([word[0], word[1], word[2], word[3]]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = h;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let temp1 = hh
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let temp2 = s0.wrapping_add(maj);
            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(temp1);
            d = c;
            c = b;
            b = a;
            a = temp1.wrapping_add(temp2);
        }
        h[0] = h[0].wrapping_add(a);
        h[1] = h[1].wrapping_add(b);
        h[2] = h[2].wrapping_add(c);
        h[3] = h[3].wrapping_add(d);
        h[4] = h[4].wrapping_add(e);
        h[5] = h[5].wrapping_add(f);
        h[6] = h[6].wrapping_add(g);
        h[7] = h[7].wrapping_add(hh);
    }
    let mut out = String::with_capacity(64);
    for word in h {
        out.push_str(&format!("{word:08x}"));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn branch_and_path_validation_rejects_injection_and_traversal() {
        assert!(validate_branch_name("feat/safe-branch").is_ok());
        for bad in [
            "",
            "-lead",
            "feat/../escape",
            "bad branch",
            "UPPER",
            "feat//x",
            "feat@{x}",
            "branch.lock",
            "feat/slash/",
            "/abs",
            "a\u{0000}b",
            "feat;rm",
            &"a".repeat(129),
        ] {
            assert!(
                validate_branch_name(bad).is_err(),
                "branch accepted: {bad:?}"
            );
        }
        assert_eq!(branch_directory_name("feat/safe"), "feat-safe");
        assert!(validate_canonical_path("/tmp/project").is_ok());
        for bad in [
            "",
            "relative",
            "/tmp/../etc",
            "/tmp//x",
            "/",
            "/tmp/",
            "/bad\n",
        ] {
            assert!(
                validate_canonical_path(bad).is_err(),
                "path accepted: {bad:?}"
            );
        }
    }

    #[test]
    fn commit_and_fingerprint_validation_is_strict() {
        assert!(validate_commit_id(&"a".repeat(40)).is_ok());
        assert!(validate_commit_id(&"0".repeat(64)).is_ok());
        assert!(validate_commit_id(&"A".repeat(40)).is_err());
        assert!(validate_commit_id(&"a".repeat(39)).is_err());
        assert!(validate_fingerprint(&"0".repeat(64)).is_ok());
        assert!(validate_fingerprint(&"G".repeat(64)).is_err());
        assert!(validate_fingerprint("short").is_err());
    }

    #[test]
    fn fingerprint_changes_with_plan_content_and_sorted_protected() {
        let mut plan = OperatorPlan {
            schema_version: 1,
            action: OperationAction::CreateWorkspace,
            project_path: "/tmp/project".to_owned(),
            worktree_root: "/tmp/worktrees".to_owned(),
            worktree_path: "/tmp/worktrees/feat".to_owned(),
            base_branch: "main".to_owned(),
            base_commit: "0123456789012345678901234567890123456789".to_owned(),
            new_branch: "feat".to_owned(),
            protected_branches: vec!["main".to_owned(), "master".to_owned()],
            fingerprint: String::new(),
        };
        let one = operator_plan_fingerprint(&plan);
        plan.protected_branches.reverse();
        assert_eq!(one, operator_plan_fingerprint(&plan));
        plan.base_commit.push('f');
        assert_ne!(one, operator_plan_fingerprint(&plan));
    }

    #[test]
    fn sha256_known_vector_and_message_sanitization() {
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert!(!bounded_message("bad\nmessage").contains('\n'));
    }
}
