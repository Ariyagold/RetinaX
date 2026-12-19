#![cfg(test)]

use crate::{
    rbac::MAX_ACCESS_POLICIES, AccessLevel, ConsentType, ContractError, CredentialType, Role,
    SensitivityLevel, TimeRestriction, VisionRecordsContract, VisionRecordsContractClient,
};
use soroban_sdk::{testutils::Address as _, Address, Env, String};

fn setup() -> (Env, VisionRecordsContractClient<'static>, Address) {
    let env = Env::default();
    env.mock_all_auths();
    let contract_id = env.register(VisionRecordsContract, ());
    let client = VisionRecordsContractClient::new(&env, &contract_id);
    let admin = Address::generate(&env);
    client.initialize(&admin);
    (env, client, admin)
}

fn create_role_policy(
    env: &Env,
    client: &VisionRecordsContractClient,
    admin: &Address,
    id: &str,
    required_role: Role,
) -> Result<(), ContractError> {
    let name = String::from_str(env, "policy");
    match client.try_create_access_policy(
        admin,
        &String::from_str(env, id),
        &name,
        &required_role,
        &TimeRestriction::None,
        &CredentialType::None,
        &SensitivityLevel::Public,
        &false,
    ) {
        Ok(_) => Ok(()),
        Err(Ok(e)) => Err(e),
        Err(Err(_)) => panic!("host error"),
    }
}

/// Registers a user with `role` and gives them consent plus a read grant from `patient`.
fn onboard(
    env: &Env,
    client: &VisionRecordsContractClient,
    admin: &Address,
    patient: &Address,
    role: Role,
) -> Address {
    let user = Address::generate(env);
    client.register_user(admin, &user, &role, &String::from_str(env, "user"));
    client.grant_consent(patient, &user, &ConsentType::Treatment, &86400);
    client.grant_access(patient, patient, &user, &AccessLevel::Read, &86400);
    user
}

#[test]
fn custom_policy_id_changes_the_access_decision() {
    let (env, client, admin) = setup();
    let patient = Address::generate(&env);
    let optometrist = onboard(&env, &client, &admin, &patient, Role::Optometrist);
    let ophthalmologist = onboard(&env, &client, &admin, &patient, Role::Ophthalmologist);

    // No policy configured: consent and grant alone decide.
    assert_eq!(
        client.check_access(&patient, &optometrist),
        AccessLevel::Read
    );

    // A policy under a non-default ID now gates access.
    create_role_policy(
        &env,
        &client,
        &admin,
        "retina_clinic",
        Role::Ophthalmologist,
    )
    .unwrap();
    assert_eq!(
        client.check_access(&patient, &optometrist),
        AccessLevel::None
    );
    assert_eq!(
        client.check_access(&patient, &ophthalmologist),
        AccessLevel::Read
    );
}

#[test]
fn any_permitting_policy_grants_access() {
    let (env, client, admin) = setup();
    let patient = Address::generate(&env);
    let optometrist = onboard(&env, &client, &admin, &patient, Role::Optometrist);

    create_role_policy(&env, &client, &admin, "policy_a", Role::Ophthalmologist).unwrap();
    assert_eq!(
        client.check_access(&patient, &optometrist),
        AccessLevel::None
    );

    create_role_policy(&env, &client, &admin, "policy_b", Role::Optometrist).unwrap();
    assert_eq!(
        client.check_access(&patient, &optometrist),
        AccessLevel::Read
    );
}

#[test]
fn policy_count_is_bounded_and_replacement_is_allowed() {
    let (env, client, admin) = setup();
    for i in 0..MAX_ACCESS_POLICIES {
        let id = alloc::format!("policy_{i}");
        create_role_policy(&env, &client, &admin, &id, Role::Optometrist).unwrap();
    }

    assert_eq!(
        create_role_policy(&env, &client, &admin, "one_too_many", Role::Optometrist),
        Err(ContractError::InvalidInput)
    );
    // Replacing an existing policy does not consume a slot.
    assert_eq!(
        create_role_policy(&env, &client, &admin, "policy_0", Role::Staff),
        Ok(())
    );
}
