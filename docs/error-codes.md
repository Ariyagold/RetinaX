# Contract Error Code Reference

This document is the canonical reference for Soroban `#[contracterror]` enums in RetinaX.
For handling and recovery behavior, see [Error Handling and Recovery](error-handling.md). For example negative-test scenarios, see [Error Handling and Negative Test Scenarios](error_scenarios.md).

A failed invocation reports `Error(Contract, #N)`. The number only has meaning together with the contract that returned it: `#3` is `Unauthorized` in `vision_records` but `InvalidConfig` elsewhere. Contracts that depend on the `common` crate can also return shared `CommonError` codes.

## Decoding an error

```bash
python3 scripts/error_codes.py decode treasury 24
# treasury #24 -> ContractError::Paused
python3 scripts/error_codes.py decode vision_records "Error(Contract, #3)"
```

The contract can be given as its directory under `contracts/` (`state_channel`) or its Cargo package name (`retinax-state-channel`). When both the contract's own enum and `CommonError` define the code, both are printed.

## Keeping this file current

The tables below are generated from the source enums. After adding or changing a `#[contracterror]` enum, run:

```bash
python3 scripts/error_codes.py generate
```

and commit the result. CI runs `python3 scripts/error_codes.py check`, which fails when this file is out of date or when an enum reuses a code. Text outside the generated block is kept.

## Notes

- `governor` `StakingUnavailable` is returned when the configured staking contract is missing or a `get_staked` / `get_stake_age` call to it fails.
- Test-only enums (files under `tests/` or named `test*.rs`, `*_test.rs`, `*_tests.rs`) are not listed.

## All Contract Error Codes

<!-- BEGIN GENERATED ERROR CODES: run `python3 scripts/error_codes.py generate` -->

414 codes in 30 enums across 23 crates. Generated from the `#[contracterror]` enums in `contracts/*/src`; do not edit by hand.

### `access_control`

Can also return shared `CommonError` codes (see `common`).

`AccessControlError` ([contracts/access_control/src/types.rs](../contracts/access_control/src/types.rs))

| Code | Variant | Meaning |
|---:|---|---|
| 1 | `Unauthorized` | Caller is not authorized to execute the operation. |
| 2 | `InvalidInput` | Provided string parameter or identifier is empty or exceeds length limits. |
| 3 | `NotFound` | The specified role assignment or entity was not found. |
| 4 | `DelegationExpired` | Requested delegation has expired or is invalid. |
| 5 | `Paused` | Access control micro-contract is currently paused by emergency admin. |
| 6 | `AlreadyExists` | The target user already belongs to the group or role. |
| 7 | `AlreadyInitialized` | Contract is already initialized. |
| 8 | `DelegationDepthExceeded` | Delegation depth exceeds maximum allowed limit. |

### `ai_integration`

`AiIntegrationError` ([contracts/ai_integration/src/lib.rs](../contracts/ai_integration/src/lib.rs))

| Code | Variant | Meaning |
|---:|---|---|
| 1 | `NotInitialized` |  |
| 2 | `AlreadyInitialized` |  |
| 3 | `Unauthorized` |  |
| 4 | `ProviderNotFound` |  |
| 5 | `ProviderAlreadyExists` |  |
| 6 | `ProviderInactive` |  |
| 7 | `InvalidInput` |  |
| 8 | `RequestNotFound` |  |
| 9 | `InvalidState` |  |
| 10 | `ResultAlreadyExists` |  |
| 11 | `ResultNotFound` |  |
| 12 | `ModelVersionMismatch` |  |

### `analytics`

`ContractError` ([contracts/analytics/src/lib.rs](../contracts/analytics/src/lib.rs))

| Code | Variant | Meaning |
|---:|---|---|
| 1 | `AlreadyInitialized` |  |
| 2 | `NotInitialized` |  |
| 3 | `Unauthorized` |  |
| 4 | `ExternalCallFailed` |  |
| 5 | `TimelockNotMet` |  |
| 6 | `SubmissionExpired` |  |
| 7 | `InvalidInput` |  |
| 8 | `CohortTooSmall` |  |

### `audit`

`AuditContractError` ([contracts/audit/src/contract.rs](../contracts/audit/src/contract.rs))

| Code | Variant | Meaning |
|---:|---|---|
| 1 | `AlreadyInitialized` | `initialize` was called on an already-initialized contract. |
| 2 | `SegmentNotFound` | The requested segment does not exist. |
| 3 | `SegmentAlreadyExists` | The segment already exists. |
| 4 | `IdentityCheckFailed` | Identity verification failed. |
| 5 | `VaultBalanceInsufficient` | Vault balance check failed. |
| 6 | `ComplianceCheckFailed` | Compliance check failed. |
| 7 | `NoCheckpoints` | No checkpoints exist for the segment. |
| 8 | `EntryNotFound` | Entry not found at the requested sequence. |

### `clinical_records`

Can also return shared `CommonError` codes (see `common`).

`ContractError` ([contracts/clinical_records/src/errors.rs](../contracts/clinical_records/src/errors.rs))

| Code | Variant | Meaning |
|---:|---|---|
| 1 | `AlreadyInitialized` | `initialize` was called more than once. |
| 2 | `NotInitialized` | The contract has not been initialized yet. |
| 3 | `Unauthorized` | The caller is not allowed to perform this action. |
| 4 | `InvalidInput` | An input failed validation, for example a field was too long or empty. |
| 5 | `InvalidRecordType` | Reserved for unsupported record types. |
| 6 | `RecordNotFound` | No record exists for the given id. |
| 7 | `InvalidPhase` | The operation was called out of order, for example committing a prescription that was never prepared. |
| 8 | `SessionExpired` | The caller is a session key whose session has expired or been revoked. |
| 9 | `InsufficientAuthLevel` | The caller is a session key whose auth level is too low for this operation. |
| 10 | `InvalidVersion` | A migration target version is lower than the current version. |
| 11 | `AlreadyMigrated` | The record or contract is already at the requested schema version. |

### `common`

`CredentialContractError` ([contracts/common/src/credential_types.rs](../contracts/common/src/credential_types.rs))

| Code | Variant | Meaning |
|---:|---|---|
| 200 | `CredentialRevoked` | The credential has been revoked. |
| 201 | `CredentialExpired` | The credential has expired. |
| 202 | `CredentialSuspended` | The credential is suspended. |
| 203 | `CredentialNotFound` | The credential was not found in storage. |
| 204 | `SchemaNotFound` | The schema was not found in storage. |
| 205 | `NotIssuer` | The caller is not the credential issuer. |
| 206 | `NotHolder` | The caller is not the credential holder. |
| 207 | `InvalidClaimKey` | A disclosed attribute key is not present in the credential schema. |
| 208 | `PredicateFailed` | A predicate proof failed verification. |
| 209 | `InvalidDisclosureProof` | The selective disclosure proof is invalid. |
| 210 | `InvalidNonRevocationProof` | The non-revocation proof is invalid against the current accumulator. |
| 211 | `InvalidPresentationProof` | The presentation proof binding is invalid. |
| 212 | `RegistryNotFound` | The revocation registry was not found. |
| 213 | `AlreadyRevoked` | The credential is already revoked. |
| 214 | `InvalidParentCredential` | The parent credential for chaining is invalid. |
| 215 | `DuplicateCredential` | Duplicate credential ID. |
| 216 | `DuplicateSchema` | Duplicate schema ID. |
| 217 | `SchemaMismatch` | The credential has an invalid schema binding. |
| 218 | `InvalidPredicateParams` | Predicate reference values are invalid or missing. |
| 219 | `EmptyBatch` | Batch is empty. |

`CommonError` ([contracts/common/src/lib.rs](../contracts/common/src/lib.rs))

| Code | Variant | Meaning |
|---:|---|---|
| 1 | `NotInitialized` |  |
| 2 | `AlreadyInitialized` |  |
| 10 | `AccessDenied` |  |
| 20 | `UserNotFound` |  |
| 21 | `RecordNotFound` |  |
| 30 | `InvalidInput` |  |
| 31 | `InvalidNonce` | Nonce does not match the expected value (replay or out-of-order). |
| 32 | `NonceOverflow` | Nonce counter would exceed u64::MAX. |
| 40 | `Paused` | The contract is currently paused and cannot process requests. |
| 50 | `InvalidChannelState` |  |
| 51 | `InvalidSignature` |  |
| 52 | `InvalidTransition` |  |
| 53 | `ChallengePeriodActive` |  |
| 54 | `AlreadySettled` |  |

`MigrationError` ([contracts/common/src/migration.rs](../contracts/common/src/migration.rs))

| Code | Variant | Meaning |
|---:|---|---|
| 1 | `VersionTooNew` |  |
| 2 | `NoMigrationPath` |  |
| 3 | `ValidationFailed` |  |
| 4 | `AlreadyMigrated` |  |
| 5 | `RollbackUnavailable` |  |
| 6 | `BulkNotAllowedInLazyMode` |  |
| 7 | `TransformFailed` |  |
| 8 | `InvalidCanaryPercentage` |  |

`ReentrancyError` ([contracts/common/src/reentrancy_guard.rs](../contracts/common/src/reentrancy_guard.rs))

| Code | Variant | Meaning |
|---:|---|---|
| 99 | `ReentrantCall` |  |

`StateMachineError` ([contracts/common/src/state_machine.rs](../contracts/common/src/state_machine.rs))

| Code | Variant | Meaning |
|---:|---|---|
| 1 | `InvalidTransition` |  |
| 2 | `UnauthorizedRole` |  |
| 3 | `TimeConstraintFailed` |  |
| 4 | `PrerequisiteFailed` |  |

`TransactionError` ([contracts/common/src/transaction.rs](../contracts/common/src/transaction.rs))

| Code | Variant | Meaning |
|---:|---|---|
| 1001 | `TransactionNotFound` | Transaction not found |
| 1002 | `InvalidPhase` | Invalid transaction phase |
| 1003 | `TransactionExists` | Transaction already exists |
| 1004 | `OperationNotFound` | Operation not found |
| 1005 | `Unauthorized` | Insufficient permissions |
| 1006 | `TransactionTimeout` | Transaction timed out |
| 1007 | `DeadlockDetected` | Deadlock detected |
| 1008 | `RollbackFailed` | Rollback failed |
| 1009 | `InvalidInput` | Invalid input parameters |
| 1010 | `ContractCallFailed` | Contract call failed |
| 1011 | `ResourceLocked` | Resource already locked |

### `cross_chain`

`BridgeError` ([contracts/cross_chain/src/bridge.rs](../contracts/cross_chain/src/bridge.rs))

| Code | Variant | Meaning |
|---:|---|---|
| 1 | `ProofInvalid` | The Merkle proof supplied in an [`ExportPackage`] did not verify against the anchored state root. |
| 2 | `StateRootNotAnchored` | The `anchored_root` supplied to [`import_record`] has never been registered on this chain via [`anchor_root`]. |
| 3 | `ChainReorgDetected` | The anchored root is too recent: its ledger is within `finality_depth` of the current ledger, meaning the source block could still be reorganised away. |
| 4 | `FieldNotFound` | A field requested for selective disclosure was not found in the record's field list. |
| 5 | `RecordExpired` | The timestamp in the [`ExportPackage`] indicates the record has expired (older than the chain's maximum portability window). |

`CrossChainError` ([contracts/cross_chain/src/lib.rs](../contracts/cross_chain/src/lib.rs))

| Code | Variant | Meaning |
|---:|---|---|
| 1 | `NotInitialized` |  |
| 2 | `AlreadyInitialized` |  |
| 3 | `Unauthorized` |  |
| 4 | `AlreadyProcessed` |  |
| 5 | `UnknownIdentity` |  |
| 6 | `UnsupportedAction` |  |
| 7 | `ExternalCallFailed` |  |
| 8 | `InvalidMessage` |  |
| 9 | `MessageExpired` |  |
| 10 | `PayloadMismatch` |  |
| 11 | `ConsentRequired` |  |
| 12 | `PayloadTooLarge` |  |
| 13 | `UnsupportedVersion` |  |

### `delegation`

`DelegationError` ([contracts/delegation/src/errors.rs](../contracts/delegation/src/errors.rs))

| Code | Variant | Meaning |
|---:|---|---|
| 1 | `AlreadyInitialized` |  |
| 2 | `TaskNotFound` |  |
| 3 | `ExecutorNotRegistered` |  |
| 4 | `TaskNotPending` |  |
| 5 | `TaskNotAssigned` |  |
| 6 | `NotAssignedExecutor` |  |
| 7 | `DeadlinePassed` |  |
| 8 | `TaskNotOverdue` |  |
| 9 | `TaskFinalized` |  |
| 10 | `InvalidCompletion` |  |

### `emr_bridge`

`EmrBridgeError` ([contracts/emr_bridge/src/lib.rs](../contracts/emr_bridge/src/lib.rs))

| Code | Variant | Meaning |
|---:|---|---|
| 1 | `NotInitialized` |  |
| 2 | `AlreadyInitialized` |  |
| 3 | `Unauthorized` |  |
| 4 | `ProviderNotFound` |  |
| 5 | `ProviderAlreadyExists` |  |
| 6 | `ProviderNotActive` |  |
| 7 | `InvalidMapping` |  |
| 8 | `ExchangeNotFound` |  |
| 9 | `ExchangeAlreadyExists` |  |
| 10 | `SyncFailed` |  |
| 11 | `InvalidDataFormat` |  |
| 12 | `MappingAlreadyExists` |  |
| 13 | `VerificationNotFound` |  |
| 14 | `VerificationAlreadyExists` |  |
| 15 | `InvalidSyncState` |  |
| 16 | `RetryQueueFull` |  |

### `events`

`EventError` ([contracts/events/src/lib.rs](../contracts/events/src/lib.rs))

| Code | Variant | Meaning |
|---:|---|---|
| 1 | `NotInitialized` |  |
| 2 | `AlreadyInitialized` |  |
| 3 | `Unauthorized` |  |
| 4 | `InvalidInput` |  |
| 5 | `TopicNotFound` |  |
| 6 | `SubscriptionNotFound` |  |
| 7 | `SchemaNotFound` |  |
| 8 | `InvalidSchema` |  |
| 9 | `CheckpointNotFound` |  |
| 10 | `ConsumerGroupNotFound` |  |
| 11 | `WebhookLimitExceeded` |  |
| 12 | `DuplicateSubscription` |  |
| 13 | `EventNotFound` |  |
| 14 | `DeadLetterFull` |  |
| 15 | `InvalidTopicPattern` |  |

### `fhir`

Can also return shared `CommonError` codes (see `common`).

`FhirError` ([contracts/fhir/src/types.rs](../contracts/fhir/src/types.rs))

| Code | Variant | Meaning |
|---:|---|---|
| 1 | `AlreadyInitialized` |  |
| 2 | `RecordNotFound` |  |
| 3 | `ExternalCallFailed` |  |
| 4 | `InvalidRecordData` |  |
| 5 | `RecordAlreadyExists` |  |
| 6 | `Unauthorized` |  |
| 7 | `InvalidPayload` |  |
| 8 | `MigrationFailed` |  |

### `governor`

Can also return shared `CommonError` codes (see `common`).

`ContractError` ([contracts/governor/src/lib.rs](../contracts/governor/src/lib.rs))

| Code | Variant | Meaning |
|---:|---|---|
| 1 | `NotInitialized` |  |
| 2 | `AlreadyInitialized` |  |
| 3 | `Unauthorized` |  |
| 4 | `InvalidInput` |  |
| 5 | `ProposalNotFound` |  |
| 6 | `WrongPhase` |  |
| 7 | `AlreadyCommitted` |  |
| 8 | `AlreadyRevealed` |  |
| 9 | `CommitmentMismatch` |  |
| 10 | `NoCommitFound` |  |
| 11 | `QuorumNotMet` |  |
| 12 | `TimelockNotExpired` |  |
| 13 | `VetoThresholdMet` |  |
| 14 | `HasDelegated` |  |
| 15 | `NotADelegate` |  |
| 16 | `SelfDelegation` |  |
| 17 | `InsufficientStake` |  |
| 18 | `PhaseNotAdvanceable` |  |
| 19 | `StakingUnavailable` |  |

### `identity`

`CredentialError` ([contracts/identity/src/credential.rs](../contracts/identity/src/credential.rs))

| Code | Variant | Meaning |
|---:|---|---|
| 100 | `Unauthorized` | Caller is not authorized to perform the requested credential operation. |
| 101 | `VerifierNotSet` | The ZK verifier contract address has not been configured in contract storage. |
| 102 | `ZkVerificationFailed` | ZK proof verification failed, malformed proof buffers, or invalid public inputs. |
| 103 | `InvalidNonce` | Nonce provided is invalid or has already been consumed (replay protection). |
| 104 | `CredentialExpired` | Credential expiration timestamp (`expires_at`) is in the past relative to current ledger time. |

`RecoveryError` ([contracts/identity/src/recovery.rs](../contracts/identity/src/recovery.rs))

| Code | Variant | Meaning |
|---:|---|---|
| 1 | `AlreadyInitialized` | Contract has already been initialized with an owner. |
| 2 | `NotInitialized` | Contract is not initialized yet. |
| 3 | `Unauthorized` | Caller lacks authorization, is not the active owner, or provided invalid 2PC context. |
| 4 | `MaxGuardiansReached` | Identity has reached the maximum allowed number of guardians (5). |
| 5 | `DuplicateGuardian` | The specified guardian is already registered for this identity owner. |
| 6 | `GuardianNotFound` | The specified guardian is not found in this owner's guardian set. |
| 7 | `InvalidThreshold` | Specified recovery threshold is invalid (must be between 1 and current guardian count). |
| 8 | `InsufficientGuardians` | Insufficient guardians registered to initiate recovery (minimum 3 required). |
| 9 | `NotAGuardian` | Caller is not a registered guardian for the target identity owner. |
| 10 | `RecoveryAlreadyActive` | An active recovery request is already in progress for this owner. |
| 11 | `NoActiveRecovery` | No active recovery request exists for this owner. |
| 12 | `AlreadyApproved` | Guardian has already submitted an approval for the active recovery request. |
| 13 | `InsufficientApprovals` | Required approval threshold has not been reached yet. |
| 14 | `CooldownNotExpired` | 48-hour recovery cooldown period has not elapsed. |
| 15 | `OwnerDeactivated` | Identity owner account has been deactivated (e.g. |
| 16 | `InvalidInput` | A DID identifier or document value is invalid. |
| 17 | `AlreadyExists` | A DID or DID document already exists. |
| 18 | `RecordNotFound` | The requested DID document was not found. |
| 19 | `LimitExceeded` | A per-DID limit (verification keys or services) has been reached. |

### `key_manager`

Can also return shared `CommonError` codes (see `common`).

`ContractError` ([contracts/key_manager/src/lib.rs](../contracts/key_manager/src/lib.rs))

| Code | Variant | Meaning |
|---:|---|---|
| 1 | `NotInitialized` | Contract instance has not been initialized with admin and identity addresses. |
| 2 | `AlreadyInitialized` | Contract instance is already initialized and cannot be re-initialized. |
| 3 | `Unauthorized` | Caller is not authorized to perform the requested operation. |
| 4 | `KeyNotFound` | Requested key identifier does not exist in persistent storage. |
| 5 | `InvalidHierarchy` | Parent-child key level hierarchy transition is invalid. |
| 6 | `InvalidPolicy` | Key policy configuration is malformed or invalid. |
| 7 | `PolicyViolation` | Requested operation violates the key's usage policy or validity bounds. |
| 8 | `RotationNotDue` | Key rotation was attempted before the required interval elapsed. |
| 9 | `RecoveryAlreadyActive` | A recovery request is already active for this key. |
| 10 | `RecoveryNotActive` | No active recovery request exists for this key. |
| 11 | `NotAGuardian` | Caller is not registered as a trusted guardian in the identity contract. |
| 12 | `AlreadyApproved` | Guardian has already submitted approval for this recovery request. |
| 13 | `InsufficientApprovals` | Recovery request has not reached the required guardian approval threshold. |
| 14 | `CooldownNotExpired` | Timelock cooldown period has not elapsed for recovery execution. |
| 15 | `KeyRevoked` | Operation failed because the key has been permanently revoked. |
| 16 | `Paused` | The contract is paused; key creation, use, rotation and recovery are disabled. |

### `metering`

Can also return shared `CommonError` codes (see `common`).

`MeteringError` ([contracts/metering/src/lib.rs](../contracts/metering/src/lib.rs))

| Code | Variant | Meaning |
|---:|---|---|
| 1 | `NotInitialized` |  |
| 2 | `AlreadyInitialized` |  |
| 3 | `Unauthorized` |  |
| 4 | `TenantNotFound` |  |
| 5 | `TenantAlreadyExists` |  |
| 6 | `TenantInactive` |  |
| 7 | `QuotaExceeded` |  |
| 8 | `InvalidInput` |  |
| 9 | `CycleAlreadyOpen` |  |
| 10 | `NoCycleOpen` |  |
| 11 | `InvoiceNotFound` |  |
| 12 | `AlreadySettled` |  |
| 13 | `InsufficientPrepaidBalance` |  |
| 14 | `GasTokenAccountFrozen` |  |
| 15 | `GasTokenInsufficientBalance` |  |
| 16 | `ZeroMintAmount` |  |
| 17 | `PlanNotFound` |  |

### `orchestrator`

Can also return shared `CommonError` codes (see `common`).

`OrchestratorError` ([contracts/orchestrator/src/errors.rs](../contracts/orchestrator/src/errors.rs))

| Code | Variant | Meaning |
|---:|---|---|
| 1000 | `NotInitialized` |  |
| 1001 | `AlreadyInitialized` |  |
| 1002 | `Unauthorized` |  |
| 1003 | `Paused` |  |
| 1100 | `TransactionNotFound` |  |
| 1101 | `TransactionExists` |  |
| 1102 | `InvalidPhase` |  |
| 1103 | `TransactionTimeout` |  |
| 1104 | `DeadlockDetected` |  |
| 1105 | `RollbackFailed` |  |
| 1200 | `OperationNotFound` |  |
| 1201 | `InvalidInput` |  |
| 1202 | `ContractCallFailed` |  |
| 1203 | `ResourceLocked` |  |
| 1300 | `ValidationError` |  |
| 1301 | `InvalidAddress` |  |
| 1302 | `InvalidTimeout` |  |
| 1303 | `InvalidOperation` |  |
| 1400 | `StorageError` |  |
| 1401 | `SerializationError` |  |
| 1402 | `DeserializationError` |  |

### `staking`

Can also return shared `CommonError` codes (see `common`).

`ContractError` ([contracts/staking/src/lib.rs](../contracts/staking/src/lib.rs))

| Code | Variant | Meaning |
|---:|---|---|
| 1 | `NotInitialized` |  |
| 2 | `AlreadyInitialized` |  |
| 3 | `Unauthorized` |  |
| 4 | `InvalidInput` |  |
| 5 | `InsufficientBalance` |  |
| 6 | `TimelockNotExpired` |  |
| 7 | `AlreadyWithdrawn` |  |
| 8 | `RequestNotFound` |  |
| 9 | `TokensIdentical` |  |
| 10 | `SlashingUnauthorized` |  |
| 11 | `RateChangeNotReady` |  |
| 12 | `NoPendingRateChange` |  |
| 13 | `MultisigRequired` |  |
| 14 | `MultisigError` |  |
| 15 | `Paused` |  |
| 16 | `SlippageExceeded` |  |
| 17 | `AppealNotFound` |  |
| 18 | `AppealAlreadyExists` |  |
| 19 | `AppealNotPending` |  |
| 20 | `SlashRecordNotFound` |  |
| 21 | `RecoveryExceedsSlash` |  |
| 22 | `AppealAmountInvalid` |  |
| 23 | `EvidenceNotFound` |  |
| 24 | `EvidenceNotPending` |  |
| 25 | `EvidenceBondInvalid` |  |

### `timelock`

`TimelockError` ([contracts/timelock/src/lib.rs](../contracts/timelock/src/lib.rs))

| Code | Variant | Meaning |
|---:|---|---|
| 1 | `AlreadyInitialized` |  |
| 2 | `NotInitialized` |  |
| 3 | `Unauthorized` |  |
| 4 | `TxAlreadyQueued` |  |
| 5 | `TxNotFound` |  |
| 6 | `TooEarly` |  |
| 7 | `DelayTooShort` |  |
| 8 | `Expired` | The grace period after `execute_after` has passed; the transaction can no longer be executed and should be removed with `expire_tx`. |
| 9 | `NotExpired` | `expire_tx` was called on a transaction that is still executable. |
| 10 | `InvalidGracePeriod` | `set_grace_period` was called with a zero grace period. |

### `treasury`

Can also return shared `CommonError` codes (see `common`).

`ContractError` ([contracts/treasury/src/lib.rs](../contracts/treasury/src/lib.rs))

| Code | Variant | Meaning |
|---:|---|---|
| 1 | `AlreadyInitialized` |  |
| 2 | `NotInitialized` |  |
| 3 | `NoSigners` |  |
| 4 | `InvalidThreshold` |  |
| 5 | `PositiveAmountRequired` |  |
| 6 | `UnauthorisedProposer` |  |
| 7 | `FutureExpiryRequired` |  |
| 8 | `UnauthorisedSigner` |  |
| 9 | `ProposalNotFound` |  |
| 10 | `ProposalNotPending` |  |
| 11 | `ProposalExpired` |  |
| 12 | `InsufficientApprovals` |  |
| 13 | `NotAuthorizedCaller` |  |
| 14 | `UnauthorisedAdmin` |  |
| 15 | `LimitExceeded` |  |
| 16 | `InvalidPath` |  |
| 17 | `DexRouterNotConfigured` |  |
| 18 | `SwapFailed` |  |
| 19 | `StreamNotFound` |  |
| 20 | `StreamAlreadyCanceled` |  |
| 21 | `CliffNotReached` |  |
| 22 | `NoClaimableTokens` |  |
| 23 | `InvalidStreamSchedule` |  |
| 24 | `Paused` | The contract is paused; fund-moving entry points are disabled. |

### `vault`

Can also return shared `CommonError` codes (see `common`).

`VaultError` ([contracts/vault/src/lib.rs](../contracts/vault/src/lib.rs))

| Code | Variant | Meaning |
|---:|---|---|
| 1 | `NotInitialized` |  |
| 2 | `AlreadyInitialized` |  |
| 3 | `Unauthorized` |  |
| 4 | `InvalidConfig` |  |
| 5 | `VaultNotFound` |  |
| 6 | `InsufficientShares` |  |
| 7 | `InvalidShare` |  |
| 8 | `EmergencyThresholdNotMet` |  |
| 9 | `DeadmanNotReady` |  |
| 10 | `UnsupportedAsset` | The token has not been approved by the admin, or has been delisted. |
| 11 | `InvalidAmount` | Amount must be positive and must not overflow a balance. |
| 12 | `InsufficientBalance` | The vault's balance in the asset is lower than the requested amount. |
| 13 | `SelfTransfer` | Source and destination vault are the same. |
| 14 | `AssetLimitReached` | The supported-asset registry is full (`accounting::MAX_SUPPORTED_ASSETS`). |
| 15 | `DepositNotReceived` | The token reported no increase in custody for a deposit. |
| 16 | `Paused` | The contract is paused; key and fund operations are disabled. |

### `vision_records`

Can also return shared `CommonError` codes (see `common`).

`ContractError` ([contracts/vision_records/src/errors.rs](../contracts/vision_records/src/errors.rs))

| Code | Variant | Meaning |
|---:|---|---|
| 1 | `NotInitialized` |  |
| 2 | `AlreadyInitialized` |  |
| 3 | `Unauthorized` |  |
| 4 | `UserNotFound` |  |
| 5 | `RecordNotFound` |  |
| 6 | `InvalidInput` |  |
| 7 | `AccessDenied` |  |
| 8 | `Paused` |  |
| 9 | `ProviderNotFound` |  |
| 10 | `ProviderAlreadyRegistered` |  |
| 11 | `InvalidVerificationStatus` |  |
| 12 | `InvalidAddress` |  |
| 13 | `InvalidTimestamp` |  |
| 14 | `StorageError` |  |
| 15 | `RateLimitExceeded` |  |
| 16 | `ExpiredAccess` |  |
| 17 | `InvalidRole` |  |
| 18 | `InvalidPermission` |  |
| 19 | `DelegationExpired` |  |
| 20 | `InvalidDataHash` |  |
| 21 | `DuplicateRecord` |  |
| 22 | `InvalidRecordType` |  |
| 23 | `ContractPaused` |  |
| 24 | `InsufficientPermissions` |  |
| 25 | `TransientFailure` |  |
| 26 | `MetaTxExpired` |  |
| 27 | `NonceAlreadyUsed` |  |
| 28 | `ConsentRequired` |  |
| 29 | `ConsentExpired` |  |
| 30 | `EmergencyAccessNotFound` |  |
| 31 | `AppointmentNotFound` |  |
| 32 | `AppointmentNotVerified` |  |
| 33 | `InvalidEmergencyCondition` |  |
| 34 | `InvalidAttestation` |  |
| 35 | `InvalidAppointmentTime` |  |
| 36 | `InvalidAppointmentStatus` |  |
| 37 | `VersionConflict` |  |
| 38 | `ConflictQueued` |  |
| 39 | `ConflictNotFound` |  |
| 40 | `LineageNodeNotFound` | Lineage node for the given record does not exist in the DAG. |
| 41 | `LineageAncestorMissing` | A required ancestor is missing — the chain has a gap. |
| 42 | `LineageTampered` | Commitment mismatch — provenance chain has been tampered with. |
| 43 | `LineageAccessDenied` | Lineage-based access denied (no path granting access found). |
| 44 | `LineageCycleDetected` | The operation would create a cycle in the provenance DAG. |
| 45 | `UserAlreadyExists` |  |
| 46 | `InvalidPhase` |  |
| 47 | `RecordArchived` | The record is archived and hidden from non-admin reads. |
| 48 | `RecordNotArchived` | The record is not archived, so it cannot be restored. |
| 49 | `RecordExpired` | The record has expired according to its data class retention policy. |

### `zk_verifier`

Can also return shared `CommonError` codes (see `common`).

`ContractError` ([contracts/zk_verifier/src/lib.rs](../contracts/zk_verifier/src/lib.rs))

| Code | Variant | Meaning |
|---:|---|---|
| 1 | `Unauthorized` | Caller is not authorized to invoke the privileged administrative or verification method. |
| 2 | `RateLimited` | Caller has exceeded their allotted request quota within the active rate limiting window. |
| 3 | `InvalidConfig` | Contract configuration is invalid (e.g. |
| 4 | `EmptyPublicInputs` | Verification was invoked with an empty public input vector (at least one input required). |
| 5 | `TooManyPublicInputs` | Public input count exceeds `MAX_PUBLIC_INPUTS` (16), exceeding compute budget. |
| 6 | `DegenerateProof` | A required proof component is degenerate (all zero coordinates / point at infinity). |
| 7 | `OversizedProofComponent` | A proof component coordinate is saturated (`0xFF`), violating canonical field modulus encoding. |
| 8 | `MalformedG1Point` | $G_1$ point $A$ or $C$ contains an inconsistent zero/non-zero coordinate structure. |
| 9 | `MalformedG2Point` | $G_2$ point $B$ contains an inconsistent limb structure in $\mathbb{F}_{p^2}$. |
| 10 | `ZeroedPublicInput` | A public input element consists entirely of zero bytes. |
| 11 | `MalformedProofData` | Submitted proof data or anti-replay nonce does not match current state. |
| 12 | `Paused` | The contract is paused and cannot process state-mutating access requests. |
| 13 | `InvalidAuthLevel` | The specified authentication level is outside the supported range (1 to 4). |
| 14 | `ProofRequiredForAuthLevel` | Public inputs are insufficient for the required authentication level (e.g. |
| 15 | `InvalidProofSystem` | The requested proof system identifier is invalid, unsupported, or unrecognized. |

### `zk_voting`

`VoteError` ([contracts/zk_voting/src/ballot.rs](../contracts/zk_voting/src/ballot.rs))

| Code | Variant | Meaning |
|---:|---|---|
| 1 | `BallotNotOpen` |  |
| 2 | `InvalidProof` |  |
| 3 | `NullifierAlreadyUsed` |  |
| 4 | `InvalidOption` |  |
| 5 | `Unauthorized` |  |
| 6 | `MerkleRootNotSet` |  |

<!-- END GENERATED ERROR CODES -->
