//! Second-provider approval for long emergency grants (#615).

use crate::{
    emergency::{EmergencyCondition, EmergencyStatus},
    errors::ContractError,
    provider::{self, Provider, VerificationStatus},
    VisionRecordsContract, VisionRecordsContractClient,
};
use soroban_sdk::{
    testutils::{Address as _, Ledger as _},
    Address, Env, String, Vec,
};

const THRESHOLD: u64 = 3_600;
const LONG: u64 = 7_200;

fn setup() -> (Env, VisionRecordsContractClient<'static>, Address) {
    let env = Env::default();
    env.mock_all_auths();
    let client = VisionRecordsContractClient::new(&env, &env.register(VisionRecordsContract, ()));
    let admin = Address::generate(&env);
    client.initialize(&admin);
    env.ledger().set_timestamp(1_000);
    (env, client, admin)
}

fn verified_provider(env: &Env, client: &VisionRecordsContractClient) -> Address {
    let address = Address::generate(env);
    env.as_contract(&client.address, || {
        provider::set_provider(
            env,
            &Provider {
                address: address.clone(),
                name: String::from_str(env, "ER"),
                licenses: Vec::new(env),
                specialties: Vec::new(env),
                certifications: Vec::new(env),
                locations: Vec::new(env),
                verification_status: VerificationStatus::Verified,
                registered_at: 0,
                verified_at: None,
                verified_by: None,
                is_active: true,
            },
        )
    });
    address
}

fn request(
    env: &Env,
    client: &VisionRecordsContractClient,
    requester: &Address,
    patient: &Address,
    duration: u64,
) -> u64 {
    client.grant_emergency_access(
        requester,
        patient,
        &EmergencyCondition::LifeThreatening,
        &String::from_str(env, "immediate care needed"),
        &duration,
        &Vec::new(env),
    )
}

#[test]
fn short_grant_is_active_immediately_when_threshold_is_set() {
    let (env, client, admin) = setup();
    client.set_emergency_approval_threshold(&admin, &THRESHOLD);
    let patient = Address::generate(&env);
    let doctor = verified_provider(&env, &client);

    let id = request(&env, &client, &doctor, &patient, THRESHOLD);

    assert_eq!(client.get_emergency_access(&id).unwrap().status, EmergencyStatus::Active);
    assert!(client.check_emergency_access(&patient, &doctor).is_some());
}

#[test]
fn long_grant_stays_pending_until_a_second_provider_approves() {
    let (env, client, admin) = setup();
    client.set_emergency_approval_threshold(&admin, &THRESHOLD);
    assert_eq!(client.get_emergency_approval_threshold(), THRESHOLD);
    let patient = Address::generate(&env);
    let doctor = verified_provider(&env, &client);
    let second = verified_provider(&env, &client);

    let id = request(&env, &client, &doctor, &patient, LONG);

    // Pending: no access yet.
    assert_eq!(
        client.get_emergency_access(&id).unwrap().status,
        EmergencyStatus::PendingApproval
    );
    assert!(client.check_emergency_access(&patient, &doctor).is_none());
    assert!(client.try_access_record_via_emergency(&doctor, &patient, &None).is_err());

    // A second provider approves; the window starts at approval time.
    env.ledger().set_timestamp(1_500);
    client.approve_emergency_access(&second, &id);
    let access = client.get_emergency_access(&id).unwrap();
    assert_eq!(access.status, EmergencyStatus::Active);
    assert_eq!(access.granted_at, 1_500);
    assert_eq!(access.expires_at, 1_500 + LONG);
    assert!(client.check_emergency_access(&patient, &doctor).is_some());
}

#[test]
fn requester_cannot_approve_their_own_grant() {
    let (env, client, admin) = setup();
    client.set_emergency_approval_threshold(&admin, &THRESHOLD);
    let patient = Address::generate(&env);
    let doctor = verified_provider(&env, &client);
    let id = request(&env, &client, &doctor, &patient, LONG);

    assert_eq!(
        client.try_approve_emergency_access(&doctor, &id),
        Err(Ok(ContractError::Unauthorized))
    );
}

#[test]
fn only_verified_providers_can_approve_and_only_pending_grants() {
    let (env, client, admin) = setup();
    client.set_emergency_approval_threshold(&admin, &THRESHOLD);
    let patient = Address::generate(&env);
    let doctor = verified_provider(&env, &client);
    let stranger = Address::generate(&env);
    let second = verified_provider(&env, &client);
    let id = request(&env, &client, &doctor, &patient, LONG);

    assert_eq!(
        client.try_approve_emergency_access(&stranger, &id),
        Err(Ok(ContractError::Unauthorized))
    );
    client.approve_emergency_access(&second, &id);
    // Already active: a second approval is rejected.
    assert_eq!(
        client.try_approve_emergency_access(&second, &id),
        Err(Ok(ContractError::InvalidInput))
    );
}

#[test]
fn rule_is_off_by_default() {
    let (env, client, _admin) = setup();
    assert_eq!(client.get_emergency_approval_threshold(), 0);
    let patient = Address::generate(&env);
    let doctor = verified_provider(&env, &client);

    let id = request(&env, &client, &doctor, &patient, LONG);
    assert_eq!(client.get_emergency_access(&id).unwrap().status, EmergencyStatus::Active);
}

#[test]
fn only_a_system_admin_can_set_the_threshold() {
    let (env, client, _admin) = setup();
    let other = Address::generate(&env);
    assert_eq!(
        client.try_set_emergency_approval_threshold(&other, &THRESHOLD),
        Err(Ok(ContractError::Unauthorized))
    );
}
