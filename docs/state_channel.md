# State Channel Design: Forced Settlement & Dispute Window

This document defines the dispute resolution mechanism, dispute window lifecycle, and forced settlement protocol in `contracts/state_channel`.

---

## 1. Context & Motivation

State channels allow high-frequency interactions (such as streaming medical telemetry, rapid examination micro-updates, or micropayments) between a patient and a provider without writing every transition to the Stellar ledger.

In normal operation, both parties conclude the channel via `cooperative_close`, which settles balances immediately with mutual digital signatures. However, if a counterparty stalls, disconnects, or refuses to cooperate, the protocol must provide a deterministic **forced settlement** path so that funds and clinical updates are **never locked indefinitely**.

---

## 1.1 Signatures

Every state change that needs the agreement of both parties is verified on-chain with `env.crypto().ed25519_verify`:

- **Keys.** `open_channel`, `open_channel_with_timeout` and `open_multi_hop` take the patient's and the provider's Ed25519 public keys (`patient_key`, `provider_key`) and store them on the channel.
- **One canonical message.** `signing_message(channel_id, op, value, nonce)` returns the bytes both parties sign: `"RetinaX-StateChannel-v1" || op || network_id || contract_address (XDR) || channel_id || value || nonce`, all integers big-endian. `op` is `1` (cooperative close, `value` = final balance), `2` (rebalance, `value` = new capacity) or `3` (dispute state, `value` = balance). Binding the network, contract and channel stops a signature being replayed elsewhere.
- **`cooperative_close(channel_id, balance, nonce, patient_sig, provider_sig)`** needs valid signatures from **both** keys over `op = 1` and a `nonce` greater than the channel's current nonce (otherwise `InvalidNonce`).
- **`rebalance(channel_id, new_capacity, patient_sig, provider_sig)`** needs both signatures over `op = 2` with `nonce = channel nonce + 1`; the channel nonce is then incremented, so the same signatures cannot be used twice.
- **`submit_fraud_proof(channel_id, nonce, balance, signature)`** needs a signature over `op = 3` by the party that started the unilateral close (the closer): a newer state the closer signed proves the closing state was stale. Nonces must still be strictly greater than the channel's.
- An invalid signature makes the call fail (the host traps), so it cannot change state.

Both public keys are chosen by whoever opens the channel, so the provider should check its own key is the one registered before relying on the channel.

## 2. Dispute Window & Protocol Lifecycle

```
[Open] 
  |
  | unilateral_close(closer) by patient OR provider
  v
[Disputed]  (challenge_end = now + dispute_window)
  |
  |--- During dispute window (now < challenge_end):
  |      * settle() is REJECTED with ChallengePeriodActive.
  |      * Counterparty may call submit_fraud_proof(higher_nonce, balance, sig)
  |        -> If nonce > current_nonce: overrides stale state.
  |        -> If nonce <= current_nonce: penalized with capacity deduction.
  |
  v (now >= challenge_end)
[Dispute Window Expired]
  |
  | settle() called by EITHER party (or any relayer)
  v
[Closed] -> Final balances and record updates committed to ledger.
```

### Who Can Start Forced Settlement?
- Either channel participant (`closer == channel.patient` or `closer == channel.provider`) can initiate forced settlement by calling `unilateral_close`.
- Third parties cannot initiate unilateral close (enforced via `CommonError::AccessDenied`).

### What is the Dispute Window?
- The dispute window defines the duration during which the non-closing counterparty can defend against a stale state submission.
- **Configurability**:
  - Global default: `86,400` seconds (1 day), configurable by admin via `set_dispute_window(admin, window_secs)`.
  - Per-channel override: Channels opened via `open_channel_with_timeout(patient, provider, capacity, dispute_window, patient_key, provider_key)` store a custom dispute window.
- During the dispute window, any invocation of `settle` is rejected with `CommonError::ChallengePeriodActive`.

### What Does a Fraud Proof Do During the Window?
- If the closing party submitted a stale state (e.g. earlier nonce), the honest counterparty calls `submit_fraud_proof` within the dispute window.
- If `nonce > channel.nonce`: the contract replaces the stale state with the submitted higher nonce and balance.
- If an invalid or older state (`nonce <= channel.nonce`) is submitted as a dispute, the submitter is assessed a fraud penalty (`FRD_PEN`) deducted from their stake.
- After `challenge_end`, calls to `submit_fraud_proof` are rejected with `CommonError::InvalidChannelState`.

### Guaranteed Liveness (Funds Never Locked Forever)
- Once `env.ledger().timestamp() >= challenge_end`, the channel is eligible for final settlement.
- Either participant (or an automated keeper) calls `settle(env, channel_id)`.
- The contract updates status to `ChannelStatus::Closed`, triggers settlement batch processing, and finalizes balances on-chain.
- **Result**: Even if a counterparty vanishes permanently, the channel unlocks and settles upon dispute window expiry.

---

## 3. Settling Records into `vision_records`

A channel carries record inputs (`BatchRecordInput { patient, record_type, data_hash }`)
off-chain. Settlement writes them into `vision_records` and checks them against a
root both parties agreed to.

1. **Commit** — while the channel is `Open`, patient and provider both authorize
   `commit_records(channel_id, root, count)`. A later commitment replaces an
   earlier one. `compute_records_root(records)` returns the root the contract
   expects.
2. **Close** — `cooperative_close` or `unilateral_close` as before.
3. **Settle** — anyone calls `settle(channel_id, records)`; the `vision_records`
   call needs the channel provider's authorization.
   * With a commitment: `records` must have the committed length, every
     `patient` must be the channel's patient, and the recomputed root must
     match (`InvalidSignature` otherwise). The batch goes to
     `vision_records::add_records`; if that call fails, settlement reverts and
     the channel is not closed, so it can be retried.
   * Without a commitment: `records` must be empty and nothing is written.
4. **Read back** — `settle` returns the new record ids, and
   `get_settled_records(channel_id)` returns them later. `CH_SETL` is emitted
   with the number of records written.

**Merkle root.** Leaves are `sha256(0x00 || xdr(record))`; inner nodes are
`sha256(0x01 || left || right)`; an odd node at the end of a level is carried up
unchanged. Order matters: the same records in a different order give a
different root.

`settle(channel_id)` now takes the records as a second argument and returns
`Vec<u64>`; callers of the old one-argument form must be updated.
