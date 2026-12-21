//! Test helpers: Ed25519 parties and signatures over the canonical message.

use ed25519_dalek::{Signer, SigningKey};
use soroban_sdk::{Bytes, BytesN, Env};

use crate::StateChannelContractClient;

/// A channel party with a deterministic Ed25519 key.
pub struct Party {
    key: SigningKey,
}

impl Party {
    pub fn new(seed: u8) -> Self {
        Self {
            key: SigningKey::from_bytes(&[seed; 32]),
        }
    }

    pub fn public(&self, env: &Env) -> BytesN<32> {
        BytesN::from_array(env, &self.key.verifying_key().to_bytes())
    }

    pub fn sign(&self, env: &Env, message: &Bytes) -> BytesN<64> {
        let mut buf = std::vec![0u8; message.len() as usize];
        message.copy_into_slice(&mut buf);
        BytesN::from_array(env, &self.key.sign(&buf).to_bytes())
    }

    /// Signs the canonical message the contract expects for `channel_id`.
    pub fn sign_for(
        &self,
        env: &Env,
        client: &StateChannelContractClient,
        channel_id: u64,
        op: u8,
        value: u64,
        nonce: u64,
    ) -> BytesN<64> {
        let message = client.signing_message(&channel_id, &op, &value, &nonce);
        self.sign(env, &message)
    }
}

pub const OP_CLOSE: u8 = 1;
pub const OP_REBALANCE: u8 = 2;
pub const OP_STATE: u8 = 3;
