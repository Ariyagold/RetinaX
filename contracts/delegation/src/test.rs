use super::{DelegationContract, DelegationContractClient, DelegationError};
use crate::task_queue::{update_task, TaskStatus};
use soroban_sdk::{
    testutils::{Address as _, Events as _, Ledger as _},
    Address, Bytes, BytesN, Env,
};

fn setup() -> (Env, DelegationContractClient<'static>) {
    let env = Env::default();
    env.mock_all_auths();

    let contract_id = env.register(DelegationContract, ());
    let client = DelegationContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    client.initialize(&admin);

    (env, client)
}

fn zero_hash(env: &Env) -> BytesN<32> {
    BytesN::from_array(env, &[0; 32])
}

fn proof_for(env: &Env, input: &BytesN<32>, result: &BytesN<32>) -> BytesN<32> {
    let mut payload = [0u8; 64];
    payload[..32].copy_from_slice(&input.to_array());
    payload[32..].copy_from_slice(&result.to_array());
    let proof = env.crypto().sha256(&Bytes::from_slice(env, &payload));
    BytesN::from_array(env, &proof.to_array())
}

#[test]
fn test_submit_result_on_completed_task_fails() {
    let (env, client) = setup();
    let creator = Address::generate(&env);
    let executor = Address::generate(&env);
    let input = zero_hash(&env);
    let result = zero_hash(&env);
    let proof = proof_for(&env, &input, &result);

    let task_id = client.submit_task(&creator, &input, &0, &0);
    client.register_executor(&executor);
    client.assign_task(&executor, &task_id);

    // Initial submission succeeds
    client.submit_result(&executor, &task_id, &result, &proof);

    // Second submission should fail because task is no longer in Assigned state (it's Completed)
    let result2 = client.try_submit_result(&executor, &task_id, &result, &proof);
    assert!(result2.is_err());
}

#[test]
fn test_executor_reputation_consistency() {
    let (env, client) = setup();
    let creator = Address::generate(&env);
    let executor = Address::generate(&env);
    let input = zero_hash(&env);
    let result = zero_hash(&env);
    let proof = proof_for(&env, &input, &result);

    let task_id = client.submit_task(&creator, &input, &0, &0);
    client.register_executor(&executor);
    client.assign_task(&executor, &task_id);

    client.submit_result(&executor, &task_id, &result, &proof);

    let info = client.get_executor_info(&executor).unwrap();
    assert_eq!(info.reputation, 101);
    assert_eq!(info.tasks_completed, 1);
}

#[test]
fn test_forged_result_rejected_and_emits_event() {
    extern crate std;
    let (env, client) = setup();
    let creator = Address::generate(&env);
    let executor = Address::generate(&env);
    let input = zero_hash(&env);
    let forged_result = BytesN::from_array(&env, &[42u8; 32]);
    let fake_proof = BytesN::from_array(&env, &[99u8; 32]); // Invalid proof

    let task_id = client.submit_task(&creator, &input, &1, &1000);
    client.register_executor(&executor);
    client.assign_task(&executor, &task_id);

    // Initial reputation is 100
    let info_before = client.get_executor_info(&executor).unwrap();
    assert_eq!(info_before.reputation, 100);

    // Submit forged result -> Verification fails
    client.submit_result(&executor, &task_id, &forged_result, &fake_proof);
    let events_str = std::format!("{:?}", env.events().all());
    assert!(events_str.contains("TSK_REJ"));

    // Verify rejection event TSK_REJ was published (events() only holds the last call's events)
    let events_str = std::format!("{:?}", env.events().all());
    assert!(events_str.contains("TSK_REJ"));

    // Task must transition to Failed, not Completed
    let task = client.get_task(&task_id).unwrap();
    assert_eq!(task.status, crate::task_queue::TaskStatus::Failed);

    // Executor must be penalized (slashed by 10)
    let info_after = client.get_executor_info(&executor).unwrap();
    assert_eq!(info_after.reputation, 90);
}

#[test]
fn test_mismatched_result_rejected() {
    let (env, client) = setup();
    let creator = Address::generate(&env);
    let executor = Address::generate(&env);

    let input_a = BytesN::from_array(&env, &[1u8; 32]);
    let input_b = BytesN::from_array(&env, &[2u8; 32]);
    let result_b = BytesN::from_array(&env, &[3u8; 32]);
    // Proof valid for input_b and result_b, but NOT for input_a
    let proof_b = proof_for(&env, &input_b, &result_b);

    let task_id = client.submit_task(&creator, &input_a, &1, &1000);
    client.register_executor(&executor);
    client.assign_task(&executor, &task_id);

    // Submitting output from task B for task A must fail verification
    client.submit_result(&executor, &task_id, &result_b, &proof_b);

    let task = client.get_task(&task_id).unwrap();
    assert_eq!(task.status, crate::task_queue::TaskStatus::Failed);

    let info = client.get_executor_info(&executor).unwrap();
    assert_eq!(info.reputation, 90);
}

#[test]
fn test_direct_state_update_to_completed_rejected() {
    let (env, client) = setup();
    let creator = Address::generate(&env);
    let input = zero_hash(&env);
    let task_id = client.submit_task(&creator, &input, &1, &1000);

    let mut task = client.get_task(&task_id).unwrap();
    task.status = TaskStatus::Completed;

    // Missing result and proof.
    let err = env.as_contract(&client.address, || update_task(&env, task.clone()));
    assert_eq!(err, Err(DelegationError::InvalidCompletion));

    // Present but failing verification.
    task.result = Some(zero_hash(&env));
    task.proof = Some(BytesN::from_array(&env, &[77u8; 32]));
    let err = env.as_contract(&client.address, || update_task(&env, task));
    assert_eq!(err, Err(DelegationError::InvalidCompletion));
}

fn set_time(env: &Env, ts: u64) {
    env.ledger().with_mut(|l| l.timestamp = ts);
}

const DEADLINE: u64 = 1_000;

fn assigned_task(env: &Env, client: &DelegationContractClient) -> (Address, u64) {
    let creator = Address::generate(env);
    let executor = Address::generate(env);
    let task_id = client.submit_task(&creator, &zero_hash(env), &1, &DEADLINE);
    client.register_executor(&executor);
    (executor, task_id)
}

#[test]
fn test_assign_around_deadline() {
    for (ts, ok) in [
        (DEADLINE - 1, true),
        (DEADLINE, true),
        (DEADLINE + 1, false),
    ] {
        let (env, client) = setup();
        let (executor, task_id) = assigned_task(&env, &client);
        set_time(&env, ts);
        let res = client.try_assign_task(&executor, &task_id);
        if ok {
            assert!(res.is_ok());
        } else {
            assert_eq!(res, Err(Ok(DelegationError::DeadlinePassed)));
        }
    }
}

#[test]
fn test_submit_result_around_deadline() {
    for (ts, ok) in [
        (DEADLINE - 1, true),
        (DEADLINE, true),
        (DEADLINE + 1, false),
    ] {
        let (env, client) = setup();
        let (executor, task_id) = assigned_task(&env, &client);
        client.assign_task(&executor, &task_id);
        let result = zero_hash(&env);
        let proof = proof_for(&env, &zero_hash(&env), &result);
        set_time(&env, ts);
        let res = client.try_submit_result(&executor, &task_id, &result, &proof);
        if ok {
            assert!(res.is_ok());
        } else {
            assert_eq!(res, Err(Ok(DelegationError::DeadlinePassed)));
        }
    }
}

#[test]
fn test_expire_task_around_deadline_and_emits_event() {
    extern crate std;
    let (env, client) = setup();
    let (executor, task_id) = assigned_task(&env, &client);
    client.assign_task(&executor, &task_id);

    for ts in [DEADLINE - 1, DEADLINE] {
        set_time(&env, ts);
        assert_eq!(
            client.try_expire_task(&task_id),
            Err(Ok(DelegationError::TaskNotOverdue))
        );
    }

    set_time(&env, DEADLINE + 1);
    client.expire_task(&task_id);
    assert!(std::format!("{:?}", env.events().all()).contains("TSK_EXP"));
    assert_eq!(
        client.get_task(&task_id).unwrap().status,
        TaskStatus::Expired
    );

    assert_eq!(
        client.try_expire_task(&task_id),
        Err(Ok(DelegationError::TaskFinalized))
    );
}

#[test]
fn test_expired_pending_task_cannot_be_assigned() {
    let (env, client) = setup();
    let (executor, task_id) = assigned_task(&env, &client);
    set_time(&env, DEADLINE + 1);
    client.expire_task(&task_id);
    assert_eq!(
        client.try_assign_task(&executor, &task_id),
        Err(Ok(DelegationError::TaskNotPending))
    );
}

#[test]
fn test_typed_errors() {
    let (env, client) = setup();
    let other = Address::generate(&env);

    assert_eq!(
        client.try_initialize(&other),
        Err(Ok(DelegationError::AlreadyInitialized))
    );
    assert_eq!(
        client.try_assign_task(&other, &1),
        Err(Ok(DelegationError::ExecutorNotRegistered))
    );
    client.register_executor(&other);
    assert_eq!(
        client.try_assign_task(&other, &1),
        Err(Ok(DelegationError::TaskNotFound))
    );
    assert_eq!(
        client.try_expire_task(&1),
        Err(Ok(DelegationError::TaskNotFound))
    );

    let (executor, task_id) = assigned_task(&env, &client);
    let result = zero_hash(&env);
    let proof = proof_for(&env, &zero_hash(&env), &result);
    assert_eq!(
        client.try_submit_result(&other, &task_id, &result, &proof),
        Err(Ok(DelegationError::NotAssignedExecutor))
    );
    client.assign_task(&executor, &task_id);
    assert_eq!(
        client.try_assign_task(&other, &task_id),
        Err(Ok(DelegationError::TaskNotPending))
    );
    client.submit_result(&executor, &task_id, &result, &proof);
    assert_eq!(
        client.try_submit_result(&executor, &task_id, &result, &proof),
        Err(Ok(DelegationError::TaskNotAssigned))
    );
}
