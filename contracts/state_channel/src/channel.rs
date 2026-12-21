use soroban_sdk::{contracttype, symbol_short, xdr::ToXdr, Address, Bytes, BytesN, Env, Symbol};
use retinax_common::{ChannelStatus, CommonError};

#[contracttype]
#[derive(Clone, Debug)]
pub struct Channel {
    pub id: u64,
    pub patient: Address,
    pub provider: Address,
    pub capacity: u64,
    pub balance: u64,
    pub nonce: u64,
    pub status: ChannelStatus,
    pub challenge_end: Option<u64>,
    pub intermediary: Option<Address>,
    /// Ed25519 public key whose signatures speak for the patient.
    pub patient_key: BytesN<32>,
    /// Ed25519 public key whose signatures speak for the provider.
    pub provider_key: BytesN<32>,
    /// The participant that started a unilateral close, if any.
    pub closer: Option<Address>,
}

/// Signed operation: cooperative close (`value` is the final balance).
pub const OP_CLOSE: u8 = 1;
/// Signed operation: rebalance (`value` is the new capacity).
pub const OP_REBALANCE: u8 = 2;
/// Signed operation: a channel state used as dispute evidence (`value` is the balance).
pub const OP_STATE: u8 = 3;

const MESSAGE_DOMAIN: &[u8] = b"RetinaX-StateChannel-v1";

/// The one canonical message both parties sign: a domain tag, the operation,
/// the network id, this contract's address, the channel id, the value (balance or
/// capacity) and the nonce, so a signature cannot be replayed on another
/// channel, contract, network or operation.
pub fn signing_message(env: &Env, channel_id: u64, op: u8, value: u64, nonce: u64) -> Bytes {
    let mut message = Bytes::from_slice(env, MESSAGE_DOMAIN);
    message.push_back(op);
    message.extend_from_array(&env.ledger().network_id().to_array());
    message.append(&env.current_contract_address().to_xdr(env));
    message.extend_from_array(&channel_id.to_be_bytes());
    message.extend_from_array(&value.to_be_bytes());
    message.extend_from_array(&nonce.to_be_bytes());
    message
}

/// Traps (fails the call) unless `signature` is a valid Ed25519 signature of
/// `message` by `public_key`.
fn verify(env: &Env, public_key: &BytesN<32>, message: &Bytes, signature: &BytesN<64>) {
    env.crypto().ed25519_verify(public_key, message, signature);
}

const CHANNEL_CTR: Symbol = symbol_short!("CH_CTR");

pub fn open(
    env: &Env,
    patient: Address,
    provider: Address,
    capacity: u64,
    patient_key: BytesN<32>,
    provider_key: BytesN<32>,
) -> Result<u64, CommonError> {
    let mut id: u64 = env.storage().instance().get(&CHANNEL_CTR).unwrap_or(0);
    id += 1;
    env.storage().instance().set(&CHANNEL_CTR, &id);

    let channel = Channel {
        id,
        patient,
        provider,
        capacity,
        balance: 0,
        nonce: 0,
        status: ChannelStatus::Open,
        challenge_end: None,
        intermediary: None,
        patient_key,
        provider_key,
        closer: None,
    };

    let key = (symbol_short!("CHAN"), id);
    env.storage().persistent().set(&key, &channel);
    Ok(id)
}

pub fn open_with_timeout(
    env: &Env,
    patient: Address,
    provider: Address,
    capacity: u64,
    dispute_window: u64,
    patient_key: BytesN<32>,
    provider_key: BytesN<32>,
) -> Result<u64, CommonError> {
    if dispute_window == 0 {
        return Err(CommonError::InvalidInput);
    }
    let id = open(env, patient, provider, capacity, patient_key, provider_key)?;
    env.storage()
        .persistent()
        .set(&(symbol_short!("CH_WIN"), id), &dispute_window);
    Ok(id)
}

pub fn cooperative_close(
    env: &Env,
    channel_id: u64,
    balance: u64,
    nonce: u64,
    patient_sig: BytesN<64>,
    provider_sig: BytesN<64>,
) -> Result<(), CommonError> {
    let key = (symbol_short!("CHAN"), channel_id);
    let mut channel: Channel = env
        .storage()
        .persistent()
        .get(&key)
        .ok_or(CommonError::RecordNotFound)?;

    if channel.status != ChannelStatus::Open {
        return Err(CommonError::InvalidChannelState);
    }

    if balance > channel.capacity {
        return Err(CommonError::InvalidInput);
    }

    // A close must carry a newer state than the one on record.
    if nonce <= channel.nonce {
        return Err(CommonError::InvalidNonce);
    }

    // Both parties must have signed exactly this channel, balance and nonce.
    let message = signing_message(env, channel_id, OP_CLOSE, balance, nonce);
    verify(env, &channel.patient_key, &message, &patient_sig);
    verify(env, &channel.provider_key, &message, &provider_sig);

    channel.balance = balance;
    channel.nonce = nonce;
    channel.status = ChannelStatus::Settled; // Cooperative close settles immediately
    env.storage().persistent().set(&key, &channel);

    Ok(())
}

pub fn rebalance(
    env: &Env,
    channel_id: u64,
    new_capacity: u64,
    patient_sig: BytesN<64>,
    provider_sig: BytesN<64>,
) -> Result<(), CommonError> {
    let key = (symbol_short!("CHAN"), channel_id);
    let mut channel: Channel = env
        .storage()
        .persistent()
        .get(&key)
        .ok_or(CommonError::RecordNotFound)?;

    if channel.status != ChannelStatus::Open {
        return Err(CommonError::InvalidChannelState);
    }

    // Both parties must have signed this capacity for the next nonce, so a
    // rebalance signature cannot be replayed.
    let next_nonce = channel.nonce.saturating_add(1);
    let message = signing_message(env, channel_id, OP_REBALANCE, new_capacity, next_nonce);
    verify(env, &channel.patient_key, &message, &patient_sig);
    verify(env, &channel.provider_key, &message, &provider_sig);

    channel.capacity = new_capacity;
    channel.nonce = next_nonce;
    env.storage().persistent().set(&key, &channel);
    Ok(())
}

pub fn open_multi_hop(
    env: &Env,
    patient: Address,
    provider: Address,
    intermediary: Address,
    capacity: u64,
    patient_key: BytesN<32>,
    provider_key: BytesN<32>,
) -> Result<u64, CommonError> {
    let mut id: u64 = env.storage().instance().get(&CHANNEL_CTR).unwrap_or(0);
    id += 1;
    env.storage().instance().set(&CHANNEL_CTR, &id);

    let channel = Channel {
        id,
        patient,
        provider,
        capacity,
        balance: 0,
        nonce: 0,
        status: ChannelStatus::Open,
        challenge_end: None,
        intermediary: Some(intermediary),
        patient_key,
        provider_key,
        closer: None,
    };

    let key = (symbol_short!("CHAN"), id);
    env.storage().persistent().set(&key, &channel);
    Ok(id)
}
