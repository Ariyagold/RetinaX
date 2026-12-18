# Platform Governance

## Overview

This platform implements decentralized governance using:

- Governance token with voting power
- Proposal creation and voting
- Execution timelock for approved proposals
- Delegation support

## Process

1. **Propose**: Any user above the proposal threshold can submit a proposal with an associated category.
2. **Vote**: Token holders vote for or against within the voting period.
3. **Quorum & Thresholds**: Proposals evaluate quorum and pass threshold according to their configured category (`ProposalCategory`).
4. **Timelock & Veto Window**: Approved proposals enter timelock queue. An emergency veto guardian (`guardian`) can cancel malicious proposals during the timelock window.
5. **Execution**: Approved proposals are executed via the timelock contract after the delay expires.
6. **Delegation**: Users can delegate voting power to others.

## Voting Power

Voting power is read from the staking contract the governor was initialised with: `get_staked` and `get_stake_age` are called for the proposer (proposal creation) and for the voter (reveal and `get_vote_power`). Power is `sqrt(staked) × loyalty_multiplier`. If the staking contract is missing or a call fails, the governor returns `StakingUnavailable` rather than treating the voter as having zero power.

## Vote Commitments

Votes are committed and later revealed. The commitment is

```
SHA-256( proposal_id as 8 bytes little-endian
      || voter as XDR ScVal::Address (the voter's Address.to_xdr)
      || choice byte (For = 0, Against = 1, Veto = 2)
      || salt, 32 bytes )
```

Binding the voter means a commitment copied from another address cannot be revealed (`CommitmentMismatch`).

Test vector, for a client to check its own implementation:

| Input | Value |
|---|---|
| `proposal_id` | `1` |
| `voter` | `GAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAWHF` (all-zero ed25519 key) |
| `choice` | `For` (`0x00`) |
| `salt` | 32 bytes of `0x07` |
| voter XDR | `00000012 00000000 00000000` followed by the 32 key bytes (44 bytes) |
| commitment | `c01c561be709d085360bcbc11678054fd52293511f320ba323d2e3db2504a0fe` |

**Commitments made before this change** were computed without the voter. They no longer match, so revealing them fails with `CommitmentMismatch`, and `commit_vote` cannot be repeated for the same proposal and voter (`AlreadyCommitted`). Deploy the change when no proposal is in its Voting phase; votes committed under the old scheme in an open Voting phase are not counted.

## Proposal Categories

Proposals can belong to distinct categories configured with unique quorum and pass threshold parameters:
- `ParameterChange`: Numeric or operational adjustments (e.g. 15% quorum, 51% threshold).
- `TreasurySpend`: Capital distributions and grants (e.g. 10% quorum, 51% threshold).
- `ContractUpgrade`: Smart contract WASM migrations (e.g. 30% quorum, 51% threshold).
- `General`: Access-control and general policies (e.g. 20% quorum, 51% threshold).
- `Emergency`: Fast-path urgent actions (e.g. 5% quorum, 51% threshold).

## Emergency Veto Guardian

A designated guardian role configured on the Governor and Timelock contracts can immediately cancel/veto a proposal while it is queued in the Timelock window, protecting against governance attacks before execution occurs.

## Smart Contracts

- `contracts/governor` — governance logic (proposals, voting, queueing)
- `contracts/timelock` — timelock execution delay
