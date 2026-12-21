use super::*;
use soroban_sdk::{
    testutils::{Address as _, Ledger},
    Address, BytesN, Env,
};

fn create_tx_id(env: &Env, val: u8) -> BytesN<32> {
    let mut arr = [0u8; 32];
    arr[0] = val;
    BytesN::from_array(env, &arr)
}

#[test]
fn test_initialize_and_getters() {
    let env = Env::default();
    let contract_id = env.register(TimelockContract, ());
    let client = TimelockContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let min_delay = 3600u64;

    env.mock_all_auths();
    client.initialize(&admin, &min_delay);

    assert_eq!(client.get_admin(), admin);
    assert_eq!(client.get_min_delay(), min_delay);
    assert_eq!(client.get_queue().len(), 0);

    // Initializing twice should fail
    let res = client.try_initialize(&admin, &min_delay);
    assert_eq!(res, Err(Ok(TimelockError::AlreadyInitialized)));
}

#[test]
fn test_queue_and_get_tx() {
    let env = Env::default();
    let contract_id = env.register(TimelockContract, ());
    let client = TimelockContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let min_delay = 100u64;

    env.mock_all_auths();
    client.initialize(&admin, &min_delay);

    env.ledger().set_timestamp(1000);

    let tx_id = create_tx_id(&env, 1);
    let execute_after = client.queue_tx(&admin, &tx_id, &200);
    assert_eq!(execute_after, 1200);

    let tx = client.get_tx(&tx_id);
    assert_eq!(tx.id, tx_id);
    assert_eq!(tx.execute_after, 1200);
    assert!(!tx.priority);

    // Queueing duplicate tx fails
    let res = client.try_queue_tx(&admin, &tx_id, &200);
    assert_eq!(res, Err(Ok(TimelockError::TxAlreadyQueued)));

    // Queueing with delay < min_delay fails
    let tx_id_2 = create_tx_id(&env, 2);
    let res2 = client.try_queue_tx(&admin, &tx_id_2, &50);
    assert_eq!(res2, Err(Ok(TimelockError::DelayTooShort)));
}

#[test]
fn test_execute_tx_timing() {
    let env = Env::default();
    let contract_id = env.register(TimelockContract, ());
    let client = TimelockContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let min_delay = 100u64;

    env.mock_all_auths();
    client.initialize(&admin, &min_delay);

    env.ledger().set_timestamp(1000);
    let tx_id = create_tx_id(&env, 1);
    client.queue_tx(&admin, &tx_id, &100);

    // At t=1050, execution should fail with TooEarly
    env.ledger().set_timestamp(1050);
    let res = client.try_execute_tx(&admin, &tx_id);
    assert_eq!(res, Err(Ok(TimelockError::TooEarly)));

    // At t=1100, execution succeeds
    env.ledger().set_timestamp(1100);
    client.execute_tx(&admin, &tx_id);

    // Should no longer be in queue
    assert_eq!(client.get_queue().len(), 0);
    let res = client.try_get_tx(&tx_id);
    assert_eq!(res, Err(Ok(TimelockError::TxNotFound)));
}

#[test]
fn test_prioritize_tx_bypasses_delay() {
    let env = Env::default();
    let contract_id = env.register(TimelockContract, ());
    let client = TimelockContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let min_delay = 1000u64;

    env.mock_all_auths();
    client.initialize(&admin, &min_delay);

    env.ledger().set_timestamp(1000);
    let tx_id = create_tx_id(&env, 1);
    client.queue_tx(&admin, &tx_id, &1000);

    // Prioritize tx
    client.prioritize_tx(&admin, &tx_id);
    let tx = client.get_tx(&tx_id);
    assert!(tx.priority);

    // Can execute immediately even before execute_after
    env.ledger().set_timestamp(1005);
    client.execute_tx(&admin, &tx_id);
    assert_eq!(client.get_queue().len(), 0);
}

#[test]
fn test_cancel_tx() {
    let env = Env::default();
    let contract_id = env.register(TimelockContract, ());
    let client = TimelockContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let min_delay = 100u64;

    env.mock_all_auths();
    client.initialize(&admin, &min_delay);

    env.ledger().set_timestamp(1000);
    let tx_id = create_tx_id(&env, 1);
    client.queue_tx(&admin, &tx_id, &100);

    assert_eq!(client.get_queue().len(), 1);

    client.cancel_tx(&admin, &tx_id);
    assert_eq!(client.get_queue().len(), 0);

    let res = client.try_cancel_tx(&admin, &tx_id);
    assert_eq!(res, Err(Ok(TimelockError::TxNotFound)));
}

#[test]
fn test_unauthorized_caller() {
    let env = Env::default();
    let contract_id = env.register(TimelockContract, ());
    let client = TimelockContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let attacker = Address::generate(&env);
    let min_delay = 100u64;

    env.mock_all_auths();
    client.initialize(&admin, &min_delay);

    let tx_id = create_tx_id(&env, 1);

    let res = client.try_queue_tx(&attacker, &tx_id, &100);
    assert_eq!(res, Err(Ok(TimelockError::Unauthorized)));

    client.queue_tx(&admin, &tx_id, &100);

    let res = client.try_prioritize_tx(&attacker, &tx_id);
    assert_eq!(res, Err(Ok(TimelockError::Unauthorized)));

    let res = client.try_cancel_tx(&attacker, &tx_id);
    assert_eq!(res, Err(Ok(TimelockError::Unauthorized)));

    env.ledger().set_timestamp(2000);
    let res = client.try_execute_tx(&attacker, &tx_id);
    assert_eq!(res, Err(Ok(TimelockError::Unauthorized)));
}

#[test]
fn test_guardian_veto_tx() {
    let env = Env::default();
    let contract_id = env.register(TimelockContract, ());
    let client = TimelockContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let guardian = Address::generate(&env);
    let attacker = Address::generate(&env);
    let min_delay = 100u64;

    env.mock_all_auths();
    client.initialize(&admin, &min_delay);

    client.set_guardian(&admin, &guardian);
    assert_eq!(client.get_guardian(), guardian);

    let tx_id = create_tx_id(&env, 42);
    client.queue_tx(&admin, &tx_id, &200);
    assert_eq!(client.get_queue().len(), 1);

    // Attacker cannot veto
    let res = client.try_veto_tx(&attacker, &tx_id);
    assert_eq!(res, Err(Ok(TimelockError::Unauthorized)));

    // Guardian vetoes malicious tx
    client.veto_tx(&guardian, &tx_id);
    assert_eq!(client.get_queue().len(), 0);

    // Transaction is no longer in queue
    let res = client.try_get_tx(&tx_id);
    assert_eq!(res, Err(Ok(TimelockError::TxNotFound)));
}

#[test]
fn test_uninitialized_contract_returns_not_initialized() {
    let env = Env::default();
    let contract_id = env.register(TimelockContract, ());
    let client = TimelockContractClient::new(&env, &contract_id);

    let caller = Address::generate(&env);
    let tx_id = create_tx_id(&env, 1);
    let err = TimelockError::NotInitialized;

    env.mock_all_auths();

    // Every entry point that depends on initialization must report it
    assert_eq!(client.try_get_admin(), Err(Ok(err)));
    assert_eq!(client.try_get_min_delay(), Err(Ok(err)));
    assert_eq!(client.try_get_queue(), Err(Ok(err)));
    assert_eq!(client.try_get_tx(&tx_id), Err(Ok(err)));
    assert_eq!(client.try_get_guardian(), Err(Ok(err)));
    assert_eq!(client.try_queue_tx(&caller, &tx_id, &100), Err(Ok(err)));
    assert_eq!(client.try_prioritize_tx(&caller, &tx_id), Err(Ok(err)));
    assert_eq!(client.try_execute_tx(&caller, &tx_id), Err(Ok(err)));
    assert_eq!(client.try_set_guardian(&caller, &caller), Err(Ok(err)));
    assert_eq!(client.try_cancel_tx(&caller, &tx_id), Err(Ok(err)));
    assert_eq!(client.try_veto_tx(&caller, &tx_id), Err(Ok(err)));
}

// ── Expiry / grace period (#606) ─────────────────────────────────────────────

fn setup_expiry(env: &Env) -> (TimelockContractClient<'_>, Address, BytesN<32>) {
    let contract_id = env.register(TimelockContract, ());
    let client = TimelockContractClient::new(env, &contract_id);
    let admin = Address::generate(env);
    env.mock_all_auths();
    client.initialize(&admin, &100u64);
    client.set_grace_period(&admin, &1_000u64);

    env.ledger().set_timestamp(1_000);
    let tx_id = create_tx_id(env, 42);
    // execute_after = 1_100, expires after 2_100
    client.queue_tx(&admin, &tx_id, &100);
    (client, admin, tx_id)
}

#[test]
fn test_default_grace_period() {
    let env = Env::default();
    let contract_id = env.register(TimelockContract, ());
    let client = TimelockContractClient::new(&env, &contract_id);
    env.mock_all_auths();
    client.initialize(&Address::generate(&env), &100u64);
    assert_eq!(client.get_grace_period(), DEFAULT_GRACE_PERIOD);
}

#[test]
fn test_execute_just_before_expiry_succeeds() {
    let env = Env::default();
    let (client, admin, tx_id) = setup_expiry(&env);
    assert_eq!(client.get_expiry(&tx_id), 2_100);

    env.ledger().set_timestamp(2_100);
    client.execute_tx(&admin, &tx_id);
    assert_eq!(client.get_queue().len(), 0);
}

#[test]
fn test_execute_just_after_expiry_fails() {
    let env = Env::default();
    let (client, admin, tx_id) = setup_expiry(&env);

    env.ledger().set_timestamp(2_101);
    assert_eq!(
        client.try_execute_tx(&admin, &tx_id),
        Err(Ok(TimelockError::Expired))
    );
    // Still queued until someone cleans it up.
    assert_eq!(client.get_queue().len(), 1);
}

#[test]
fn test_prioritized_tx_still_expires() {
    let env = Env::default();
    let (client, admin, tx_id) = setup_expiry(&env);
    client.prioritize_tx(&admin, &tx_id);

    env.ledger().set_timestamp(2_101);
    assert_eq!(
        client.try_execute_tx(&admin, &tx_id),
        Err(Ok(TimelockError::Expired))
    );
}

#[test]
fn test_anyone_can_expire_after_grace_period() {
    let env = Env::default();
    let (client, _admin, tx_id) = setup_expiry(&env);

    // Not yet expired.
    env.ledger().set_timestamp(2_100);
    assert_eq!(
        client.try_expire_tx(&tx_id),
        Err(Ok(TimelockError::NotExpired))
    );

    env.ledger().set_timestamp(2_101);
    client.expire_tx(&tx_id);
    assert_eq!(client.get_queue().len(), 0);
    assert_eq!(
        client.try_expire_tx(&tx_id),
        Err(Ok(TimelockError::TxNotFound))
    );
}

#[test]
fn test_expire_tx_requires_no_auth() {
    let env = Env::default();
    let (client, _admin, tx_id) = setup_expiry(&env);
    env.ledger().set_timestamp(2_101);
    client.expire_tx(&tx_id);
    assert!(env.auths().is_empty());
}

#[test]
fn test_set_grace_period_rules() {
    let env = Env::default();
    let (client, admin, _tx_id) = setup_expiry(&env);
    let outsider = Address::generate(&env);
    assert_eq!(
        client.try_set_grace_period(&outsider, &10u64),
        Err(Ok(TimelockError::Unauthorized))
    );
    assert_eq!(
        client.try_set_grace_period(&admin, &0u64),
        Err(Ok(TimelockError::InvalidGracePeriod))
    );
    client.set_grace_period(&admin, &5_000u64);
    assert_eq!(client.get_grace_period(), 5_000);
}
