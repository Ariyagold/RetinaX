//! Shared utilities and error types for the RetinaX contract suite.
//!
//! This crate provides:
//! - [`CommonError`] — standardised error codes for all contracts.
//! - Consent and key-management helpers (requires `std` feature).
//! - On-chain multisig, whitelist, meta-transaction, and rate-limiting utilities.
//! - [`migration`] — contract upgrade migration framework with data versioning
//!   and rollback support.
//! - [`versioned_storage`] — lazy-migration storage layer built on top of
//!   the migration framework.
//!
//! Contract-specific errors can extend the range starting at code **100** and
//! above, ensuring no collisions with the common set.

#![cfg_attr(not(feature = "std"), no_std)]
#![allow(clippy::arithmetic_side_effects)]
#![cfg_attr(test, allow(clippy::expect_used, clippy::unwrap_used))]

use soroban_sdk::contracterror;

extern crate alloc;

/// Copy a `soroban_sdk::String` into an owned `alloc::string::String`.
///
/// `soroban_sdk::String` only implements `Display` when `std` is available, so
/// `.to_string()` does not compile for the wasm target; this works everywhere.
pub fn soroban_str_to_std(s: &soroban_sdk::String) -> alloc::string::String {
    let mut buf = alloc::vec![0u8; s.len() as usize];
    s.copy_into_slice(&mut buf);
    alloc::string::String::from_utf8_lossy(&buf).into_owned()
}

// ── Modules ──────────────────────────────────────────────────────────────────

#[allow(clippy::enum_variant_names)]
pub mod admin_tiers;
pub mod concurrency;
#[cfg(feature = "policy")]
pub mod conflict_resolver;
#[cfg(feature = "std")]
pub mod consent;
pub mod keys;
/// On-chain DAG provenance data model and storage primitives.
/// Feature-gated: only compiled when the `provenance` feature is enabled.
#[cfg(feature = "provenance")]
pub mod lineage;
pub mod meta_tx;
#[cfg(test)]
mod meta_tx_test;
pub mod metering;
/// Contract upgrade migration framework with data versioning and rollback.
/// Feature-gated: only compiled when the `migration` feature is enabled.
#[cfg(feature = "migration")]
pub mod migration;
pub mod multisig;
pub mod multisig_test;
pub mod nonce;
pub mod pausable;
/// Policy DSL and policy engine.
/// Feature-gated: only compiled when the `policy` feature is enabled.
#[cfg(feature = "policy")]
pub mod policy_dsl;
#[cfg(all(test, feature = "policy"))]
mod policy_dsl_test;
/// Policy evaluation engine (storage, caching, simulation) built on the DSL.
/// Feature-gated: only compiled when the `policy` feature is enabled.
#[cfg(feature = "policy")]
pub mod policy_engine;
pub mod progressive_auth;
/// Higher-level provenance traversal, access checks, and export helpers.
/// Feature-gated: only compiled when the `provenance` feature is enabled.
#[cfg(feature = "provenance")]
pub mod provenance_graph;
pub mod rate_limit;
pub mod reentrancy_guard;
/// Risk scoring engine and risk-aware access control.
/// Feature-gated: only compiled when the `risk` feature is enabled.
#[cfg(feature = "risk")]
pub mod risk_engine;
pub mod session;
/// Generic lifecycle state machine with guarded transitions and hash-chained audit log.
/// Feature-gated: only compiled when the `state-machine` feature is enabled.
#[cfg(feature = "state-machine")]
pub mod state_machine;
pub mod transaction;
pub mod ttl;
pub mod upgrade;
pub mod vault_types;
pub mod vector_clock;
#[cfg(test)]
mod vector_clock_test;
/// Lazy-migration storage layer (depends on `migration`).
/// Feature-gated: only compiled when the `migration` feature is enabled.
#[cfg(feature = "migration")]
pub mod versioned_storage;
pub mod whitelist;

pub mod credential_types;

pub use admin_tiers::*;
pub use concurrency::{
    compare_and_swap, get_pending_conflicts, get_record_conflicts,
    get_resolution_strategy as get_occ_strategy, resolve_conflict,
    set_resolution_strategy as set_occ_strategy, ConflictEntry, ResolutionStrategy as OCCStrategy,
    UpdateOutcome, VersionStamp,
};
#[cfg(feature = "std")]
pub use consent::*;
pub use credential_types::*;
pub use keys::*;
#[cfg(feature = "provenance")]
pub use lineage::{
    LineageEdge, LineageNode, LineageSummary, RelationshipKind, TraversalNode, TraversalResult,
    VerificationResult,
};
pub use meta_tx::*;
pub use metering::*;
#[cfg(feature = "migration")]
pub use migration::*;
pub use multisig::*;
pub use nonce::*;
#[cfg(feature = "provenance")]
pub use provenance_graph::*;
pub use rate_limit::*;
pub use reentrancy_guard::*;
#[cfg(feature = "risk")]
pub use risk_engine::*;
pub use session::*;
#[cfg(feature = "state-machine")]
pub use state_machine::*;
pub use vault_types::*;
pub use vector_clock::*;
#[cfg(feature = "migration")]
pub use versioned_storage::*;
pub use whitelist::*;

// ── Shared error enum ────────────────────────────────────────────────────────

/// Standardised error codes shared by every RetinaX contract.
///
/// # Code ranges
/// | Range   | Purpose                       |
/// |---------|-------------------------------|
/// | 1 – 9   | Lifecycle / initialisation    |
/// | 10 – 19 | Authentication & authorisation|
/// | 20 – 29 | Resource not found            |
/// | 30 – 39 | Validation / input            |
/// | 40 – 49 | Contract state                |
/// | 50 – 59 | Migration & versioning        |
/// | 100+    | Reserved for contract-specific |
#[contracterror]
#[derive(Clone, Debug, Eq, PartialEq, Copy)]
#[repr(u32)]
pub enum CommonError {
    NotInitialized = 1,
    AlreadyInitialized = 2,
    AccessDenied = 10,
    UserNotFound = 20,
    RecordNotFound = 21,
    InvalidInput = 30,
    /// Nonce does not match the expected value (replay or out-of-order).
    InvalidNonce = 31,
    /// Nonce counter would exceed u64::MAX.
    NonceOverflow = 32,
    // ── Contract state (40–49) ───────────────────────────────
    /// The contract is currently paused and cannot process requests.
    Paused = 40,
    InvalidChannelState = 50,
    InvalidSignature = 51,
    InvalidTransition = 52,
    ChallengePeriodActive = 53,
    AlreadySettled = 54,
}

/// Shared channel status for lifespan tracking
#[soroban_sdk::contracttype]
#[derive(Clone, Debug, Eq, PartialEq, Copy)]
#[repr(u32)]
pub enum ChannelStatus {
    Open = 0,
    Closing = 1,
    Closed = 2,
    Settled = 3,
    Disputed = 4,
}

#[cfg(test)]
mod tests {
    use super::CommonError;

    #[test]
    fn common_error_discriminants_are_stable() {
        assert_eq!(CommonError::NotInitialized as u32, 1);
        assert_eq!(CommonError::AlreadyInitialized as u32, 2);
        assert_eq!(CommonError::AccessDenied as u32, 10);
        assert_eq!(CommonError::UserNotFound as u32, 20);
        assert_eq!(CommonError::RecordNotFound as u32, 21);
        assert_eq!(CommonError::InvalidInput as u32, 30);
        assert_eq!(CommonError::InvalidNonce as u32, 31);
        assert_eq!(CommonError::NonceOverflow as u32, 32);
        assert_eq!(CommonError::Paused as u32, 40);
        // Lineage range.
    }
}
