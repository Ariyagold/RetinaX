//! Channel settlement: writes the records a channel carried into
//! `vision_records`.
//!
//! While a channel is open, the patient and provider commit to a Merkle root of
//! the record inputs the channel accumulated (`commit_records`). At settlement
//! the caller passes those inputs; the contract recomputes the root, rejects
//! any mismatch, and forwards the batch to `vision_records::add_records`.
//! A failure in `add_records` aborts settlement, so a channel is never marked
//! `Closed` without its records written.

use crate::channel::Channel;
use crate::VISION_RECORDS;
use common::{ChannelStatus, CommonError};
use retinax_common as common;
use soroban_sdk::{symbol_short, xdr::ToXdr, Address, Bytes, BytesN, Env, Symbol, Vec};

/// Persistent key prefix for a channel's committed record root.
const REC_ROOT: Symbol = symbol_short!("REC_ROOT");
/// Persistent key prefix for the vision_records ids written at settlement.
const SETL_IDS: Symbol = symbol_short!("SETL_IDS");

/// Domain separators so a leaf can never be confused with an inner node.
const LEAF_PREFIX: u8 = 0x00;
const NODE_PREFIX: u8 = 0x01;

#[soroban_sdk::contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum RecordType {
    Examination,
    Prescription,
    Diagnosis,
    Treatment,
    Surgery,
    LabResult,
}

#[soroban_sdk::contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct BatchRecordInput {
    pub patient: Address,
    pub record_type: RecordType,
    pub data_hash: soroban_sdk::String,
}

/// Record root committed by both channel parties.
#[soroban_sdk::contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RecordCommitment {
    pub root: BytesN<32>,
    pub count: u32,
}

#[soroban_sdk::contractclient(name = "VisionRecordsClient")]
#[allow(dead_code)]
trait VisionRecordsInterface {
    fn add_records(
        env: Env,
        provider: Address,
        records: Vec<BatchRecordInput>,
    ) -> Result<Vec<u64>, soroban_sdk::Error>;
}

fn channel_key(channel_id: u64) -> (Symbol, u64) {
    (symbol_short!("CHAN"), channel_id)
}

fn load_channel(env: &Env, channel_id: u64) -> Result<Channel, CommonError> {
    env.storage()
        .persistent()
        .get(&channel_key(channel_id))
        .ok_or(CommonError::RecordNotFound)
}

/// Leaf hash: `sha256(0x00 || xdr(record))`.
pub fn record_leaf(env: &Env, record: &BatchRecordInput) -> BytesN<32> {
    let mut payload = Bytes::new(env);
    payload.push_back(LEAF_PREFIX);
    payload.append(&record.clone().to_xdr(env));
    env.crypto().sha256(&payload).into()
}

fn hash_pair(env: &Env, left: &BytesN<32>, right: &BytesN<32>) -> BytesN<32> {
    let mut payload = Bytes::new(env);
    payload.push_back(NODE_PREFIX);
    payload.append(&Bytes::from(left.clone()));
    payload.append(&Bytes::from(right.clone()));
    env.crypto().sha256(&payload).into()
}

/// Merkle root over the ordered record inputs. Inner nodes are
/// `sha256(0x01 || left || right)`; an odd node at the end of a level is
/// carried up unchanged. Returns `None` for an empty list.
pub fn records_root(env: &Env, records: &Vec<BatchRecordInput>) -> Option<BytesN<32>> {
    if records.is_empty() {
        return None;
    }
    let mut level: Vec<BytesN<32>> = Vec::new(env);
    for record in records.iter() {
        level.push_back(record_leaf(env, &record));
    }
    while level.len() > 1 {
        let mut next: Vec<BytesN<32>> = Vec::new(env);
        let mut i = 0u32;
        while i < level.len() {
            let left = level.get_unchecked(i);
            if i + 1 < level.len() {
                let right = level.get_unchecked(i + 1);
                next.push_back(hash_pair(env, &left, &right));
            } else {
                next.push_back(left);
            }
            i += 2;
        }
        level = next;
    }
    level.get(0)
}

/// Commit the channel to a root of `count` record inputs. Both parties must
/// authorize. Only allowed while the channel is open; a later commitment
/// replaces an earlier one, mirroring how later channel states replace
/// earlier ones.
pub fn commit_records(
    env: &Env,
    channel_id: u64,
    root: BytesN<32>,
    count: u32,
) -> Result<(), CommonError> {
    let channel = load_channel(env, channel_id)?;
    channel.patient.require_auth();
    channel.provider.require_auth();

    if channel.status != ChannelStatus::Open {
        return Err(CommonError::InvalidChannelState);
    }
    if count == 0 {
        return Err(CommonError::InvalidInput);
    }

    env.storage().persistent().set(
        &(REC_ROOT, channel_id),
        &RecordCommitment {
            root: root.clone(),
            count,
        },
    );

    #[allow(deprecated)]
    env.events()
        .publish((symbol_short!("REC_CMT"), channel_id), (root, count));
    Ok(())
}

pub fn get_commitment(env: &Env, channel_id: u64) -> Option<RecordCommitment> {
    env.storage().persistent().get(&(REC_ROOT, channel_id))
}

pub fn get_settled_records(env: &Env, channel_id: u64) -> Vec<u64> {
    env.storage()
        .persistent()
        .get(&(SETL_IDS, channel_id))
        .unwrap_or(Vec::new(env))
}

/// Settle a channel and write its records into `vision_records`.
///
/// * With a commitment: `records` must be non-empty, belong to the channel's
///   patient, have the committed length and hash to the committed root.
/// * Without a commitment: `records` must be empty and nothing is written.
///
/// `add_records` requires the channel provider's authorization. Any error it
/// returns aborts settlement and the channel stays in its pre-settlement state.
pub fn settle(
    env: &Env,
    channel_id: u64,
    records: Vec<BatchRecordInput>,
) -> Result<Vec<u64>, CommonError> {
    let key = channel_key(channel_id);
    let mut channel = load_channel(env, channel_id)?;

    if channel.status != ChannelStatus::Settled && channel.status != ChannelStatus::Disputed {
        return Err(CommonError::InvalidChannelState);
    }

    if channel.status == ChannelStatus::Disputed {
        if let Some(end) = channel.challenge_end {
            if env.ledger().timestamp() < end {
                return Err(CommonError::ChallengePeriodActive);
            }
        }
    }

    let record_ids = match get_commitment(env, channel_id) {
        None => {
            if !records.is_empty() {
                return Err(CommonError::InvalidInput);
            }
            Vec::new(env)
        }
        Some(commitment) => {
            if records.len() != commitment.count {
                return Err(CommonError::InvalidInput);
            }
            for record in records.iter() {
                if record.patient != channel.patient {
                    return Err(CommonError::InvalidInput);
                }
            }
            match records_root(env, &records) {
                Some(root) if root == commitment.root => {}
                _ => return Err(CommonError::InvalidSignature),
            }

            let vision_records_addr: Address = env
                .storage()
                .instance()
                .get(&VISION_RECORDS)
                .ok_or(CommonError::NotInitialized)?;
            // A plain (non-`try_`) call: if `add_records` fails, the failure
            // propagates and reverts this settlement with the callee's error.
            VisionRecordsClient::new(env, &vision_records_addr)
                .add_records(&channel.provider, &records)
        }
    };

    channel.status = ChannelStatus::Closed;
    env.storage().persistent().set(&key, &channel);
    env.storage()
        .persistent()
        .set(&(SETL_IDS, channel_id), &record_ids);

    #[allow(deprecated)]
    env.events()
        .publish((symbol_short!("CH_SETL"), channel_id), record_ids.len());

    Ok(record_ids)
}
