## [Unreleased]

### Features

* **docs:** `docs/roadmap.md` is the single list of plans, grouped as now, next and later; the scattered "Future Enhancements" lists and the website's Roadmap link point to it ([#656](https://github.com/RetinaX-Org/RetinaX/issues/656)).
* **tooling:** `scripts/sandbox.sh` goes from a clean checkout to a readable record in one command: it starts a local network, deploys the core stack, creates fictional demo providers, patients and records, and reads one back. `scripts/deploy.sh` now uses the `stellar` CLI when installed (`RETINAX_CLI`) and the identity in `RETINAX_SOURCE`, and builds only the stack contracts ([#644](https://github.com/RetinaX-Org/RetinaX/issues/644)).
* **tooling:** `docs/error-codes.md` is generated from every `#[contracterror]` enum by `scripts/error_codes.py`. `decode <contract> <code>` explains an `Error(Contract, #N)`, and CI fails when the file is out of date or an enum reuses a code ([#645](https://github.com/RetinaX-Org/RetinaX/issues/645)).
* **tooling:** `contracts/storage_layout.json` records the layout of every `#[contracttype]`. `scripts/check_storage_layout.py` fails CI when a stored struct or enum changes without a recorded migration; see `docs/runbook/upgrades.md` ([#646](https://github.com/RetinaX-Org/RetinaX/issues/646)).
* **treasury, vault, key_manager:** emergency pause via `common::pausable`: admin-only `pause` / `unpause` / `is_paused`; guarded calls fail with `Paused` (treasury `24`, vault `16`, key_manager `16`). Reads, treasury stream `claim`, vault `withdraw` and `touch_activity`, and key_manager `revoke_key` and `cancel_recovery` stay open. Commands are in `docs/runbook/incident-response.md` ([#598](https://github.com/RetinaX-Org/RetinaX/issues/598)).
* **fhir:** map FHIR R4 AllergyIntolerance with `validate_allergy_intolerance`: required `patient`, invariants `ait-1`/`ait-2`, SNOMED CT or RxNorm substance codes, SNOMED CT reaction manifestations, and no free text (notes as hashes only) ([#609](https://github.com/RetinaX-Org/RetinaX/issues/609)).
* **timelock:** queued transactions expire `grace_period` seconds after `execute_after` (default 14 days, `set_grace_period` / `get_grace_period`, `get_expiry`). `execute_tx` returns `Expired` after that, prioritized or not, and anyone can remove an expired transaction with `expire_tx` (`TX_EXPD`) ([#606](https://github.com/RetinaX-Org/RetinaX/issues/606)).
* **vision_records:** optional second-provider approval for long emergency grants: `set_emergency_approval_threshold`, `approve_emergency_access`, and `EmergencyStatus::PendingApproval`; grants at or below the threshold stay immediate, and the rule is off by default ([#615](https://github.com/RetinaX-Org/RetinaX/issues/615)).
* **fhir, offchain-server:** serve a static FHIR R4 CapabilityStatement at `GET /metadata` listing Patient, Observation, DiagnosticReport and MedicationRequest ([#611](https://github.com/RetinaX-Org/RetinaX/issues/611)).
* **emr_bridge, metering, ai_integration, audit:** add paginated views `list_providers_page`, `get_patient_exchanges_page`, `list_tenants_page`, `get_flagged_requests_page` and `get_entries_page` (`start`, `limit`, at most 100 per page); the unbounded views stay for one release and are tested with 1,000 items ([#608](https://github.com/RetinaX-Org/RetinaX/issues/608)).
* **identity:** `execute_recovery` moves DID control to the recovered account, removes verification keys registered by the lost account and emits `ID_DCTRL`; the old account can no longer update the DID ([#599](https://github.com/RetinaX-Org/RetinaX/issues/599)).
* **state_channel:** verify Ed25519 signatures of both parties on `cooperative_close` and `rebalance`, and of the closer on `submit_fraud_proof`, over one canonical message (`signing_message`); channels now store both public keys, rebalances bump the nonce and closes reject stale nonces. **Breaking:** `open_channel`, `open_channel_with_timeout` and `open_multi_hop` take `patient_key` and `provider_key`; the tests that pinned the unverified behaviour are flipped ([#603](https://github.com/RetinaX-Org/RetinaX/issues/603)).
* **key_manager:** add `KeyPolicy::max_age`, `get_overdue_keys`, `set_key_age_strict`/`is_key_age_strict` and `ContractError::KeyOverdue`; overdue keys emit `KEY_OVRD` on use and are refused in strict mode. **Breaking:** `KeyPolicy` has a new `max_age` field ([#600](https://github.com/RetinaX-Org/RetinaX/issues/600)).
* **common, vision_records, access_control:** add a shared admin-gated `common::upgrade::upgrade_contract` and an `upgrade` entry point on `vision_records` and `access_control` that keeps state and emits `UPGRADE`; ADR-0004 and the upgrade runbook now route production upgrades through the timelock ([#597](https://github.com/RetinaX-Org/RetinaX/issues/597)).
* **storage:** add `common::ttl` (30-day threshold, 120-day extension) and extend the TTL of persistent writes in `access_control`, `ai_integration`, `events`, `fhir`, `key_manager` and `staking`, so idle data is no longer archived after a few weeks; see ADR-0015 ([#596](https://github.com/RetinaX-Org/RetinaX/issues/596)).
* **ai_integration:** require clinician sign-off via access_control before analysis results are final (#619).
* **analytics:** enforce admin-configured minimum cohort size on metric and trend views (#620).
* **ai_integration:** add time-decayed provider reputation (#464).
* **fhir:** map a minimal pseudonymous Patient projection (#467).
* **fhir:** validate and map DiagnosticReport metadata and result references (#466).
* **emr_bridge:** queue failed syncs for bounded exponential retries (#468).
* **sdk/zk_prover:** add `wasm32-unknown-unknown` WASM build target and browser JS usage guide ([#471](https://github.com/RetinaX-Org/RetinaX/issues/471))
* **offchain-server:** add cursor pagination and Stellar Ed25519 signature header authentication for `/api/audit-logs` ([#472](https://github.com/RetinaX-Org/RetinaX/issues/472))
* **offchain-server:** add OpenAPI 3.0 specification, Swagger UI documentation at `/docs`, and database migration tooling ([#473](https://github.com/RetinaX-Org/RetinaX/issues/473))
* **website:** audit and enforce WCAG 2.1 AA compliant color contrast tokens for light and dark themes ([#474](https://github.com/RetinaX-Org/RetinaX/issues/474))
* **vision_records:** add `get_emergency_access_report` so patients can list every emergency access to their data ([#448](https://github.com/RetinaX-Org/RetinaX/issues/448))
* **identity:** add a verifiable credential revocation registry (`revoke`, `is_revoked`) that does not expose holders ([#450](https://github.com/RetinaX-Org/RetinaX/issues/450))
* **metering:** add bounded per-tenant usage history with FIFO eviction, paginated queries, and configurable cap ([#532](https://github.com/RetinaX-Org/RetinaX/issues/532))
* **offchain-server:** test that every error response uses a consistent JSON shape ([#528](https://github.com/RetinaX-Org/RetinaX/issues/528))
* **vision_records:** `set_metering_contract` / `get_metering_contract` and `MeteringHook::record` report record reads and writes to the metering contract, best-effort and skipped when none is set ([#569](https://github.com/RetinaX-Org/RetinaX/issues/569))

### Bug Fixes

* **deploy:** `scripts/deploy.sh local stack` linked `vision_records` to a placeholder key ID that does not exist in `key_manager`, so every record write failed. It now creates a real root key. `clinical_records` also now receives the `vision_records` ID it needs to initialize ([#644](https://github.com/RetinaX-Org/RetinaX/issues/644)).
* **deps:** `cargo audit` passes. `serde_json` (1.0.157), `anyhow`, `rustix`, `spin` and `rand` (0.8.6) are updated in `Cargo.lock`. The `crypto-bigint`, `curve25519-dalek` and `heapless` advisories come through `soroban-env-host` / `stellar-strkey`, and no `soroban-sdk` release up to 30.1.0 fixes them. They are ignored in `.cargo/audit.toml` and `deny.toml` with reasons listed in `docs/security/overview.md`. `soroban-sdk` stays at 25 ([#647](https://github.com/RetinaX-Org/RetinaX/issues/647)).
* **state_channel:** `settle` writes the records a channel carried into `vision_records` instead of calling `add_records` with an empty list and ignoring the result. Parties commit to a Merkle root of record inputs with `commit_records`; `settle(channel_id, records)` checks the records against it, propagates any `add_records` failure, and returns the new record ids (also readable with `get_settled_records`). **Breaking:** `settle` takes a second `records` argument and returns `Vec<u64>` ([#604](https://github.com/RetinaX-Org/RetinaX/issues/604)).
* **delegation:** enforce task deadlines: `assign_task` and `submit_result` return `DeadlinePassed` once the ledger time is past `deadline` (a call at the deadline still succeeds), and the new permissionless `expire_task` marks an overdue `Pending` or `Assigned` task `Expired` and emits `TSK_EXP`. Tasks submitted with deadline `0` are overdue as soon as the ledger time is above `0` ([#573](https://github.com/RetinaX-Org/RetinaX/issues/573))
* **delegation:** replace `panic!` strings with a typed `DelegationError`; `initialize`, `assign_task` and `submit_result` now return `Result`, and the codes are listed in `docs/error-codes.md` ([#574](https://github.com/RetinaX-Org/RetinaX/issues/574))
* **governor:** read stake and stake age from the configured staking contract (`get_staked`, `get_stake_age`) instead of test-only storage keys; a missing or failing staking contract returns `StakingUnavailable`, and `get_vote_power` now returns `Result` ([#575](https://github.com/RetinaX-Org/RetinaX/issues/575))
* **governor:** vote commitments now include the voter's XDR address, as documented. Commitments made before this change cannot be revealed; see `docs/governance.md` for the test vector and upgrade note ([#576](https://github.com/RetinaX-Org/RetinaX/issues/576))
* **vision_records:** `get_rate_limit_bypass_addresses` and `get_all_rate_limit_configs` return what is actually configured, via bounded indexes (100 bypass addresses, 50 operations); `set_rate_limit_bypass` and `set_rate_limit_config` now return `false` when the bound is reached ([#570](https://github.com/RetinaX-Org/RetinaX/issues/570))
* **vision_records:** evaluate every ABAC policy created with `create_access_policy`, not three fixed IDs; any permitting policy grants access, at most 32 policies, none configured still allows. Policies created before this change must be re-created to be indexed ([#571](https://github.com/RetinaX-Org/RetinaX/issues/571))
* **vision_records:** a `get_record` of an unknown ID is audited with no patient: `AuditEntry.patient` and `AuditLogEntryEvent.patient` are now `Option<Address>`; stored entries still decode ([#572](https://github.com/RetinaX-Org/RetinaX/issues/572))

## 1.0.0 (2026-02-21)

### Features

* add automated release management workflow (6856459)
* implement event monitoring system (d6f6c25)
* implement record versioning and history tracking (5b6a6ea)
* implement role based access control (ef86cbf)
* initial project scaffolding for RetinaX-Org vision care platform (aca3c01)
## 1.2.2 (2026-02-22)
* add automated release management workflow ([6856459](https://github.com/RetinaX-Org/RetinaX/commit/6856459e18c1000b2121171b11112bb64f5aaa8e))
* implement event monitoring system ([d6f6c25](https://github.com/RetinaX-Org/RetinaX/commit/d6f6c2546805cfb0b92f42fd455f08f7793b98b8))
* implement record versioning and history tracking ([5b6a6ea](https://github.com/RetinaX-Org/RetinaX/commit/5b6a6ea5d2089510641b23e9b9ec8fa1347f0175))
* implement role based access control ([ef86cbf](https://github.com/RetinaX-Org/RetinaX/commit/ef86cbf68b3db9a246901c06e146824d01d7c2cf))
* initial project scaffolding for RetinaX-Org vision care platform ([aca3c01](https://github.com/RetinaX-Org/RetinaX/commit/aca3c015fa100b765343bac881beffd165deb2e2))
## [1.2.2](https://github.com/RetinaX-Org/RetinaX/compare/v1.2.1...v1.2.2) (2026-02-22)

### Bug Fixes

* **rbac:** correctly persist user roles to storage on initialization and registration ([fbfae85](https://github.com/RetinaX-Org/RetinaX/commit/fbfae859eb167d0f9be98412160a4c7bc3b7945e))
* **test:** remove corrupted inline unit test module from lib.rs ([2fa262b](https://github.com/RetinaX-Org/RetinaX/commit/2fa262b8d5df8ce3ec0035643dcd894f245915e8))

## 1.1.0 (2026-02-22)

### Features

* implement mutation testing and tests coverage for #27 (ced0105)
* **zk:** implement Issue #43 ZK Verifier integration (eefb197)

### Bug Fixes

* **ci:** Resolve clippy warning and missing toolchain input in mutation.yml (d477d70)
* **test:** remove corrupted master test block in lib.rs (f800c4b)
## [1.1.0](https://github.com/RetinaX-Org/RetinaX/compare/v1.0.0...v1.1.0) (2026-02-22)

### Features

* implement mutation testing and tests coverage for [#27](https://github.com/RetinaX-Org/RetinaX/issues/27) ([ced0105](https://github.com/RetinaX-Org/RetinaX/commit/ced010556c7c24a44e92b3609a3d4bd7c5096b01))
* **zk:** implement Issue [#43](https://github.com/RetinaX-Org/RetinaX/issues/43) ZK Verifier integration ([eefb197](https://github.com/RetinaX-Org/RetinaX/commit/eefb197f9f256c8788fb912dbafbd4ebadf8078b))

### Bug Fixes

* **ci:** Resolve clippy warning and missing toolchain input in mutation.yml ([d477d70](https://github.com/RetinaX-Org/RetinaX/commit/d477d70c15e682e874f0cfb1951e1c4969e150ff))
* **test:** remove corrupted master test block in lib.rs ([f800c4b](https://github.com/RetinaX-Org/RetinaX/commit/f800c4b3c979c3b30765f911d5ee6cd809c77b77))

## 1.2.1 (2026-02-22)

### Bug Fixes

* **test:** remove corrupted master test block in lib.rs ([f800c4b](https://github.com/RetinaX-Org/RetinaX/commit/f800c4b3c979c3b30765f911d5ee6cd809c77b77))

## 1.2.0 (2026-02-22)

### Features

* implement mutation testing and tests coverage for [#27](https://github.com/RetinaX-Org/RetinaX/issues/27) ([ced0105](https://github.com/RetinaX-Org/RetinaX/commit/ced010556c7c24a44e92b3609a3d4bd7c5096b01))
* **zk:** implement Issue [#43](https://github.com/RetinaX-Org/RetinaX/issues/43) ZK Verifier integration ([eefb197](https://github.com/RetinaX-Org/RetinaX/commit/eefb197f9f256c8788fb912dbafbd4ebadf8078b))

### Bug Fixes

* **ci:** Resolve clippy warning and missing toolchain input in mutation.yml ([d477d70](https://github.com/RetinaX-Org/RetinaX/commit/d477d70c15e682e874f0cfb1951e1c4969e150ff))

## 1.1.0 (2026-02-21)

### Features

* implement record versioning and history tracking ([5b6a6ea](https://github.com/RetinaX-Org/RetinaX/commit/5b6a6ea5d2089510641b23e9b9ec8fa1347f0175))

## [Unreleased]

### Features

* **ai_integration:** add time-decayed provider reputation (#464).
* **fhir:** map a minimal pseudonymous Patient projection (#467).
* **fhir:** validate and map DiagnosticReport metadata and result references (#466).
* **emr_bridge:** queue failed syncs for bounded exponential retries (#468).
* **sdk/zk_prover:** add `wasm32-unknown-unknown` WASM build target and browser JS usage guide ([#471](https://github.com/RetinaX-Org/RetinaX/issues/471))
* **offchain-server:** add cursor pagination and Stellar Ed25519 signature header authentication for `/api/audit-logs` ([#472](https://github.com/RetinaX-Org/RetinaX/issues/472))
* **offchain-server:** add OpenAPI 3.0 specification, Swagger UI documentation at `/docs`, and database migration tooling ([#473](https://github.com/RetinaX-Org/RetinaX/issues/473))
* **website:** audit and enforce WCAG 2.1 AA compliant color contrast tokens for light and dark themes ([#474](https://github.com/RetinaX-Org/RetinaX/issues/474))

## 1.0.0 (2026-02-21)

### Features

* add automated release management workflow ([6856459](https://github.com/RetinaX-Org/RetinaX/commit/6856459e18c1000b2121171b11112bb64f5aaa8e))
* implement event monitoring system ([d6f6c25](https://github.com/RetinaX-Org/RetinaX/commit/d6f6c2546805cfb0b92f42fd455f08f7793b98b8))
* implement role based access control ([ef86cbf](https://github.com/RetinaX-Org/RetinaX/commit/ef86cbf68b3db9a246901c06e146824d01d7c2cf))
* initial project scaffolding for RetinaX-Org vision care platform ([aca3c01](https://github.com/RetinaX-Org/RetinaX/commit/aca3c015fa100b765343bac881beffd165deb2e2))

# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.0.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Added

- **Website**: Added a patient dashboard section assembling existing profile, prescription, access grant, and audit-log components with connected-wallet, loading, empty, and error states using testnet configuration hooks ([#629](https://github.com/RetinaX-Org/RetinaX/issues/629)).
- **Website**: Added one-click revoke controls for active access grants, showing expiry, pending/success/failure feedback, and removing revoked grants from the list ([#630](https://github.com/RetinaX-Org/RetinaX/issues/630)).
- **Website**: Added an insurance claims viewer component listing claim status and amount, with loading/error/empty states, tests, and i18n strings ([#631](https://github.com/RetinaX-Org/RetinaX/issues/631)).
- **Website**: Added a component gallery page (`website/component-gallery.html`) showcasing website components with theme/language controls, and documented it in the website dev guide ([#632](https://github.com/RetinaX-Org/RetinaX/issues/632)).

- **vision_records:** expose authenticated `grant_emergency_access`, `revoke_emergency_access`, and `expire_emergency_accesses` client entry points, validate emergency attestations and durations with the dedicated validation helpers, and add the patient-authorized `get_emergency_access_report` with full per-patient history and audit trails ([#566](https://github.com/RetinaX-Org/RetinaX/issues/566))
- Initial project scaffolding
- Vision records smart contract with basic functionality
- User registration and management
- Record creation and retrieval
- Access control system (grant/revoke access)
- Role-based access control (Patient, Optometrist, Ophthalmologist, Admin)
- Automated setup script
- CI/CD workflow with GitHub Actions
- Comprehensive documentation

### Changed
- N/A

### Deprecated
- N/A

### Removed
- N/A

### Fixed
- `deploy.sh --admin` now proposes the two-step admin handoff for supported contracts and prints the command the permanent admin must run to accept it; unsupported contracts are explicitly skipped.

### Security
- N/A

## [0.1.0] - 2026-01-27

### Added
- Initial release
- Core vision records contract
- Basic RBAC implementation
- Project documentation
