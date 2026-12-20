# ADR-0015: Persistent storage TTL policy

- **Status**: Accepted
- **Date**: 2026-12-20
- **Issue**: #596

## Context

Soroban archives a persistent entry when its TTL runs out, and the entry must be restored before a contract can use it. `access_control`, `ai_integration`, `events`, `fhir`, `key_manager` and `staking` wrote persistent entries and never extended them, so roles, keys, stakes and subscriptions that were idle for long enough became unusable until someone paid for a restore.

## Decision

1. `common::ttl` defines the thresholds for the whole suite:
   - `TTL_THRESHOLD`: 30 days (518,400 ledgers at 5 s). An entry is extended once fewer ledgers than this remain.
   - `TTL_EXTEND_TO`: 120 days (2,073,600 ledgers). The new TTL after an extension.
2. Every persistent write in the listed contracts is followed by `common::ttl::extend_persistent(&env, &key)`, which extends the entry and the contract instance (admin and configuration live in instance storage).
3. Reads do not extend. A read-only call would otherwise pay for a write, and data that is read but never written for 120 days is the case the next write path (or an operator calling a state-changing function) covers.
4. Other contracts adopt the helper one contract per change. Contracts that already have their own constants keep them until they are migrated.

## Consequences

- Every write extends at most one entry plus the instance, a small fixed extra cost per write. It has not been measured yet; run the contract benchmarks before release.
- `extend_ttl` is a no-op while the TTL is above the threshold, so repeated writes to hot entries do not keep paying for extension.
- Data that is only ever read stays subject to archival after 120 days without a write. Operators can restore it, or a keeper can touch it.
