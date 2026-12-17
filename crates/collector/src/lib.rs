//! Reserved boundary for future host data collection.
//!
//! The bootstrap change intentionally implements no collectors. Future
//! collectors will live here and expose read-only, explicitly scoped data to
//! the API without giving the HTTP layer direct host or Docker socket access.
//!
//! Safety boundaries for this crate:
//! - No Docker socket access in the bootstrap.
//! - No arbitrary shell execution.
//! - No active collectors or background tasks.

/// Indicates whether real host collection is implemented.
///
/// This remains `false` until a later change implements collection capabilities.
pub const COLLECTION_IMPLEMENTED: bool = false;
