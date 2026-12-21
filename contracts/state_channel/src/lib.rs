#![no_std]

use common::CommonError;
use soroban_sdk::{contract, contractimpl, symbol_short, Address, Bytes, BytesN, Env, Symbol};
use retinax_common as common;
use soroban_sdk::{contract, contractimpl, symbol_short, Address, Env, Symbol};

pub mod channel;
pub mod dispute;
pub mod settlement;

#[cfg(test)]
mod test;
#[cfg(test)]
mod test_signature_validation;
#[cfg(test)]
mod test_support;

const VISION_RECORDS: Symbol = symbol_short!("V_REC");
const ADMIN: Symbol = symbol_short!("ADMIN");

#[contract]
pub struct StateChannelContract;

#[contractimpl]
impl StateChannelContract {
    pub fn initialize(
        env: Env,
        admin: Address,
        vision_records: Address,
    ) -> Result<(), CommonError> {
        if env.storage().instance().has(&ADMIN) {
            return Err(CommonError::AlreadyInitialized);
        }
        env.storage().instance().set(&ADMIN, &admin);
        env.storage()
            .instance()
            .set(&VISION_RECORDS, &vision_records);
        env.storage()
            .instance()
            .set(&symbol_short!("DISP_WIN"), &86_400u64);
        Ok(())
    }

    pub fn set_dispute_window(
        env: Env,
        admin: Address,
        window_secs: u64,
    ) -> Result<(), CommonError> {
        admin.require_auth();
        let stored_admin: Address = env
            .storage()
            .instance()
            .get(&ADMIN)
            .ok_or(CommonError::NotInitialized)?;
        if admin != stored_admin {
            return Err(CommonError::AccessDenied);
        }
        if window_secs == 0 {
            return Err(CommonError::InvalidInput);
        }
        env.storage()
            .instance()
            .set(&symbol_short!("DISP_WIN"), &window_secs);
        Ok(())
    }

    pub fn get_dispute_window(env: Env) -> u64 {
        env.storage()
            .instance()
            .get(&symbol_short!("DISP_WIN"))
            .unwrap_or(86_400)
    }

    pub fn open_channel(
        env: Env,
        patient: Address,
        provider: Address,
        capacity: u64,
        patient_key: BytesN<32>,
        provider_key: BytesN<32>,
    ) -> Result<u64, CommonError> {
        patient.require_auth();
        channel::open(&env, patient, provider, capacity, patient_key, provider_key)
    }

    /// The canonical message each party signs for `op` (1 = close, 2 =
    /// rebalance, 3 = dispute state) with `value` (balance or capacity) and
    /// `nonce`. For a rebalance the nonce is the channel nonce plus one.
    pub fn signing_message(env: Env, channel_id: u64, op: u8, value: u64, nonce: u64) -> Bytes {
        channel::signing_message(&env, channel_id, op, value, nonce)
    }

    pub fn open_channel_with_timeout(
        env: Env,
        patient: Address,
        provider: Address,
        capacity: u64,
        dispute_window: u64,
        patient_key: BytesN<32>,
        provider_key: BytesN<32>,
    ) -> Result<u64, CommonError> {
        patient.require_auth();
        channel::open_with_timeout(
            &env,
            patient,
            provider,
            capacity,
            dispute_window,
            patient_key,
            provider_key,
        )
    }

    pub fn cooperative_close(
        env: Env,
        channel_id: u64,
        latest_balance: u64,
        latest_nonce: u64,
        patient_sig: soroban_sdk::BytesN<64>,
        provider_sig: soroban_sdk::BytesN<64>,
    ) -> Result<(), CommonError> {
        channel::cooperative_close(
            &env,
            channel_id,
            latest_balance,
            latest_nonce,
            patient_sig,
            provider_sig,
        )
    }

    pub fn unilateral_close(env: Env, channel_id: u64, closer: Address) -> Result<(), CommonError> {
        closer.require_auth();
        dispute::unilateral_close(&env, channel_id, closer)
    }

    pub fn submit_fraud_proof(
        env: Env,
        channel_id: u64,
        invalid_state_nonce: u64,
        invalid_state_balance: u64,
        signature: soroban_sdk::BytesN<64>,
    ) -> Result<(), CommonError> {
        dispute::submit_fraud_proof(
            &env,
            channel_id,
            invalid_state_nonce,
            invalid_state_balance,
            signature,
        )
    }

    /// Commit the channel to a Merkle root of the record inputs it carries.
    /// Both patient and provider must authorize; the channel must be open.
    pub fn commit_records(
        env: Env,
        channel_id: u64,
        root: soroban_sdk::BytesN<32>,
        count: u32,
    ) -> Result<(), CommonError> {
        settlement::commit_records(&env, channel_id, root, count)
    }

    pub fn get_records_commitment(
        env: Env,
        channel_id: u64,
    ) -> Option<settlement::RecordCommitment> {
        settlement::get_commitment(&env, channel_id)
    }

    /// Compute the record root the contract expects for `records`.
    pub fn compute_records_root(
        env: Env,
        records: soroban_sdk::Vec<settlement::BatchRecordInput>,
    ) -> Option<soroban_sdk::BytesN<32>> {
        settlement::records_root(&env, &records)
    }

    /// Settle the channel and write `records` into `vision_records`.
    /// Returns the new vision_records ids (empty if nothing was committed).
    pub fn settle(
        env: Env,
        channel_id: u64,
        records: soroban_sdk::Vec<settlement::BatchRecordInput>,
    ) -> Result<soroban_sdk::Vec<u64>, CommonError> {
        settlement::settle(&env, channel_id, records)
    }

    /// vision_records ids written when the channel settled.
    pub fn get_settled_records(env: Env, channel_id: u64) -> soroban_sdk::Vec<u64> {
        settlement::get_settled_records(&env, channel_id)
    }

    pub fn rebalance(
        env: Env,
        channel_id: u64,
        new_capacity: u64,
        patient_sig: soroban_sdk::BytesN<64>,
        provider_sig: soroban_sdk::BytesN<64>,
    ) -> Result<(), CommonError> {
        channel::rebalance(&env, channel_id, new_capacity, patient_sig, provider_sig)
    }

    /// Return the accumulated penalty for fraudulent dispute submissions.
    pub fn get_fraud_penalty(env: Env, channel_id: u64) -> u64 {
        env.storage()
            .persistent()
            .get(&(symbol_short!("FRD_PEN"), channel_id))
            .unwrap_or(0)
    }

    pub fn open_multi_hop(
        env: Env,
        patient: Address,
        provider: Address,
        intermediary: Address,
        capacity: u64,
        patient_key: BytesN<32>,
        provider_key: BytesN<32>,
    ) -> Result<u64, CommonError> {
        patient.require_auth();
        channel::open_multi_hop(
            &env,
            patient,
            provider,
            intermediary,
            capacity,
            patient_key,
            provider_key,
        )
    }
}
