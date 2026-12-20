//! Shared storage TTL helpers (see `docs/adr/0015-storage-ttl-policy.md`).
//!
//! Soroban archives persistent entries whose TTL runs out, and an archived
//! entry must be restored before a contract can use it. Contracts that write
//! persistent data call [`extend_persistent`] right after each write so that
//! data survives long periods of inactivity.

use soroban_sdk::{Env, IntoVal, Val};

/// Ledgers per day at the nominal 5-second close time.
pub const DAY_IN_LEDGERS: u32 = 17_280;
/// Extend an entry once fewer than this many ledgers (30 days) remain.
pub const TTL_THRESHOLD: u32 = 30 * DAY_IN_LEDGERS;
/// Extend an entry to this many ledgers (120 days) when it is extended.
pub const TTL_EXTEND_TO: u32 = 120 * DAY_IN_LEDGERS;

/// Extends the TTL of the persistent entry `key` (which must exist) and of the
/// contract instance, so that admin and configuration data live as long as the
/// data written alongside them.
pub fn extend_persistent<K: IntoVal<Env, Val>>(env: &Env, key: &K) {
    env.storage()
        .persistent()
        .extend_ttl(key, TTL_THRESHOLD, TTL_EXTEND_TO);
    extend_instance(env);
}

/// Extends the TTL of the contract instance storage.
pub fn extend_instance(env: &Env) {
    env.storage()
        .instance()
        .extend_ttl(TTL_THRESHOLD, TTL_EXTEND_TO);
}
