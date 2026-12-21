use super::*;
use crate::settlement::BatchRecordInput;
use crate::test_support::{Party, OP_CLOSE, OP_REBALANCE, OP_STATE};
use soroban_sdk::{
    testutils::{Address as _, Ledger},
    Address, BytesN, Env, Vec,
};

extern crate std;

#[soroban_sdk::contract]
pub struct MockVisionRecords;

#[soroban_sdk::contractimpl]
impl MockVisionRecords {
    pub fn add_records(
        _env: Env,
        _provider: Address,
        _records: Vec<BatchRecordInput>,
    ) -> Result<Vec<u64>, common::CommonError> {
        Ok(Vec::new(&_env))
    }
}

struct Fixture<'a> {
    env: Env,
    client: StateChannelContractClient<'a>,
    patient: Address,
    provider: Address,
    patient_party: Party,
    provider_party: Party,
}

fn fixture<'a>() -> Fixture<'a> {
    let env = Env::default();
    env.mock_all_auths();
    let admin = Address::generate(&env);
    let vision_records = env.register(MockVisionRecords, ());
    let contract_id = env.register(StateChannelContract, ());
    let client = StateChannelContractClient::new(&env, &contract_id);
    client.initialize(&admin, &vision_records);
    Fixture {
        patient: Address::generate(&env),
        provider: Address::generate(&env),
        patient_party: Party::new(1),
        provider_party: Party::new(2),
        client,
        env,
    }
}

impl<'a> Fixture<'a> {
    fn open(&self, capacity: u64) -> u64 {
        self.client.open_channel(
            &self.patient,
            &self.provider,
            &capacity,
            &self.patient_party.public(&self.env),
            &self.provider_party.public(&self.env),
        )
    }

    fn open_with_timeout(&self, capacity: u64, window: u64) -> u64 {
        self.client.open_channel_with_timeout(
            &self.patient,
            &self.provider,
            &capacity,
            &window,
            &self.patient_party.public(&self.env),
            &self.provider_party.public(&self.env),
        )
    }

    fn close_sigs(&self, id: u64, balance: u64, nonce: u64) -> (BytesN<64>, BytesN<64>) {
        (
            self.patient_party
                .sign_for(&self.env, &self.client, id, OP_CLOSE, balance, nonce),
            self.provider_party
                .sign_for(&self.env, &self.client, id, OP_CLOSE, balance, nonce),
        )
    }

    /// A dispute state signed by the patient, who closes unilaterally in these tests.
    fn patient_state_sig(&self, id: u64, balance: u64, nonce: u64) -> BytesN<64> {
        self.patient_party
            .sign_for(&self.env, &self.client, id, OP_STATE, balance, nonce)
    }
}

#[test]
fn test_initialize() {
    let env = Env::default();
    let admin = Address::generate(&env);
    let vision_records = Address::generate(&env);

    let contract_id = env.register(StateChannelContract, ());
    let client = StateChannelContractClient::new(&env, &contract_id);

    client.initialize(&admin, &vision_records);

    // Check double initialization fails
    let res = client.try_initialize(&admin, &vision_records);
    assert!(res.is_err());
}

#[test]
fn test_cooperative_lifecycle() {
    let f = fixture();
    let channel_id = f.open(1000);
    assert_eq!(channel_id, 1);

    let (patient_sig, provider_sig) = f.close_sigs(channel_id, 400, 5);
    f.client
        .cooperative_close(&channel_id, &400, &5, &patient_sig, &provider_sig);

    f.client.settle(&channel_id);
    // 3. Settle
    client.settle(&channel_id, &Vec::new(&env));
}

#[test]
fn test_dispute_lifecycle() {
    let f = fixture();
    let channel_id = f.open(1000);

    // 1. Unilateral Close by patient
    f.client.unilateral_close(&channel_id, &f.patient);

    // 2. Submit a later state signed by the closer
    let sig = f.patient_state_sig(channel_id, 600, 10);
    f.client.submit_fraud_proof(&channel_id, &10, &600, &sig);

    // 3. Try settle too early
    let res = f.client.try_settle(&channel_id);
    let res = client.try_settle(&channel_id, &Vec::new(&env));
    assert!(res.is_err());

    // 4. Advance time
    f.env.ledger().set_timestamp(f.env.ledger().timestamp() + 86401);

    // 5. Settle
    f.client.settle(&channel_id);
    client.settle(&channel_id, &Vec::new(&env));
}

#[test]
fn test_rebalance() {
    let f = fixture();
    let channel_id = f.open(1000);

    // The rebalance is signed for the next nonce (current nonce 0, so 1).
    let patient_sig = f
        .patient_party
        .sign_for(&f.env, &f.client, channel_id, OP_REBALANCE, 2000, 1);
    let provider_sig = f
        .provider_party
        .sign_for(&f.env, &f.client, channel_id, OP_REBALANCE, 2000, 1);
    f.client
        .rebalance(&channel_id, &2000, &patient_sig, &provider_sig);
}

#[test]
fn test_multi_hop() {
    let f = fixture();
    let intermediary = Address::generate(&f.env);

    let channel_id = f.client.open_multi_hop(
        &f.patient,
        &f.provider,
        &intermediary,
        &1000,
        &f.patient_party.public(&f.env),
        &f.provider_party.public(&f.env),
    );
    assert_eq!(channel_id, 1);
}

#[test]
fn test_fraudulent_dispute_penalty_and_valid_evidence() {
    let f = fixture();
    let channel_id = f.open(1000);
    f.client.unilateral_close(&channel_id, &f.patient);

    let stale = f.patient_state_sig(channel_id, 100, 0);
    assert_eq!(
        f.client.try_submit_fraud_proof(&channel_id, &0, &100, &stale),
        Err(Ok(common::CommonError::InvalidNonce))
    );
    let sig = f.patient_state_sig(channel_id, 600, 1);
    f.client.submit_fraud_proof(&channel_id, &1, &600, &sig);
    f.env.ledger().set_timestamp(f.env.ledger().timestamp() + 86401);
    f.client.settle(&channel_id);
    client.submit_fraud_proof(&channel_id, &1, &600, &sig);
    env.ledger().set_timestamp(env.ledger().timestamp() + 86401);
    client.settle(&channel_id, &Vec::new(&env));
}

#[test]
fn test_settlement_rejected_before_timeout_and_succeeds_after_without_fraud_proof() {
    let f = fixture();

    // 1. Open channel with 3600s dispute timeout
    let channel_id = f.open_with_timeout(1000, 3_600);

    // 2. Unilateral close initiates forced settlement
    f.client.unilateral_close(&channel_id, &f.patient);

    // 3. Settlement before timeout expires MUST be rejected with ChallengePeriodActive
    f.env.ledger().set_timestamp(f.env.ledger().timestamp() + 1_800);
    assert_eq!(
        f.client.try_settle(&channel_id),
        client.try_settle(&channel_id, &Vec::new(&env)),
        Err(Ok(common::CommonError::ChallengePeriodActive))
    );

    // 4. Settlement after timeout expires (with no fraud proof) MUST succeed
    f.env.ledger().set_timestamp(f.env.ledger().timestamp() + 1_801);
    f.client.settle(&channel_id);

    // Settled channel cannot be settled again
    assert_eq!(
        f.client.try_settle(&channel_id),
    env.ledger().set_timestamp(env.ledger().timestamp() + 1_801);
    client.settle(&channel_id, &Vec::new(&env));

    // Settled channel cannot be settled again
    assert_eq!(
        client.try_settle(&channel_id, &Vec::new(&env)),
        Err(Ok(common::CommonError::InvalidChannelState))
    );
}

#[test]
fn test_fraud_proof_inside_window_overrides_stale_state() {
    let f = fixture();
    let channel_id = f.open_with_timeout(1000, 3600);
    f.client.unilateral_close(&channel_id, &f.patient);

    // Inside dispute window: submit a later state (nonce = 5, balance = 600)
    let sig = f.patient_state_sig(channel_id, 600, 5);
    f.client.submit_fraud_proof(&channel_id, &5, &600, &sig);

    // Advance time past dispute window
    f.env.ledger().set_timestamp(f.env.ledger().timestamp() + 3601);

    // Finalize forced settlement with the updated state
    f.client.settle(&channel_id);
    client.settle(&channel_id, &Vec::new(&env));
}

#[test]
fn test_fraud_proof_after_window_rejected() {
    let f = fixture();
    let channel_id = f.open_with_timeout(1000, 3600);
    f.client.unilateral_close(&channel_id, &f.patient);

    // Advance time past the dispute window
    f.env.ledger().set_timestamp(f.env.ledger().timestamp() + 3601);

    // Fraud proof submitted after window MUST be rejected
    let sig = f.patient_state_sig(channel_id, 500, 2);
    assert_eq!(
        f.client.try_submit_fraud_proof(&channel_id, &2, &500, &sig),
        Err(Ok(common::CommonError::InvalidChannelState))
    );

    // Settle proceeds normally
    f.client.settle(&channel_id);
    client.settle(&channel_id, &Vec::new(&env));
}

#[test]
fn test_funds_never_locked_forever_when_counterparty_goes_silent() {
    let f = fixture();

    // 1. Patient opens channel with an unresponsive counterparty
    let channel_id = f.open(5000);

    // 2. Provider stalls indefinitely. Patient unilaterally closes to force settlement.
    f.client.unilateral_close(&channel_id, &f.patient);

    // 3. Counterparty never responds or submits proofs. Dispute window passes.
    let dispute_window = f.client.get_dispute_window();
    f.env
        .ledger()
        .set_timestamp(f.env.ledger().timestamp() + dispute_window + 1);

    // 4. Patient invokes settle: channel closes without counterparty participation!
    f.client.settle(&channel_id);
    let dispute_window = client.get_dispute_window();
    env.ledger()
        .set_timestamp(env.ledger().timestamp() + dispute_window + 1);

    // 4. Patient invokes settle: channel closes without counterparty participation!
    client.settle(&channel_id, &Vec::new(&env));
}

#[test]
fn test_admin_configure_dispute_window() {
    let env = Env::default();
    env.mock_all_auths();

    let admin = Address::generate(&env);
    let non_admin = Address::generate(&env);
    let vision_records = env.register(MockVisionRecords, ());

    let contract_id = env.register(StateChannelContract, ());
    let client = StateChannelContractClient::new(&env, &contract_id);
    client.initialize(&admin, &vision_records);

    assert_eq!(client.get_dispute_window(), 86_400);

    // Non-admin cannot set dispute window
    assert_eq!(
        client.try_set_dispute_window(&non_admin, &7_200),
        Err(Ok(common::CommonError::AccessDenied))
    );

    // Admin sets dispute window to 7200s
    client.set_dispute_window(&admin, &7_200);
    assert_eq!(client.get_dispute_window(), 7_200);
}
