#![cfg(test)]
#![allow(clippy::unwrap_used, clippy::expect_used)]

//! DID control moves to the recovered account (#599).

extern crate std;

use identity::did::{DidKeyType, PURPOSE_AUTHENTICATION};
use identity::recovery::RecoveryError;
use identity::{IdentityContract, IdentityContractClient};
use soroban_sdk::{
    testutils::{Address as _, Ledger as _},
    Address, Bytes, Env, String,
};

const COOLDOWN_SECONDS: u64 = 172_800;

fn recover(
    env: &Env,
    client: &IdentityContractClient<'_>,
    owner: &Address,
    new_owner: &Address,
    guardians: &[Address; 3],
) {
    env.ledger().set_timestamp(1_000);
    client.initiate_recovery(&guardians[0], owner, new_owner);
    client.approve_recovery(&guardians[1], owner);
    env.ledger().set_timestamp(1_000 + COOLDOWN_SECONDS);
    assert_eq!(client.execute_recovery(&guardians[0], owner), *new_owner);
}

fn setup(env: &Env) -> (IdentityContractClient<'_>, Address, [Address; 3], String) {
    env.mock_all_auths();
    let id = env.register(IdentityContract, ());
    let client = IdentityContractClient::new(env, &id);
    let owner = Address::generate(env);
    client.initialize(&owner);
    let guardians = [
        Address::generate(env),
        Address::generate(env),
        Address::generate(env),
    ];
    for g in guardians.iter() {
        client.add_guardian(&owner, g);
    }
    client.set_recovery_threshold(&owner, &2);
    let did = String::from_str(env, "did:retinax:recover-me");
    client.create_did(&owner, &did);
    (client, owner, guardians, did)
}

#[test]
fn recovered_account_controls_the_did_and_old_account_does_not() {
    let env = Env::default();
    let (client, owner, guardians, did) = setup(&env);
    let new_owner = Address::generate(&env);

    recover(&env, &client, &owner, &new_owner, &guardians);

    assert_eq!(client.resolve_did(&did).unwrap().controller, new_owner);
    // The new account can update the DID.
    client.update_did(&new_owner, &did);
    // The old, deactivated account cannot.
    assert_eq!(
        client.try_update_did(&owner, &did),
        Err(Ok(RecoveryError::Unauthorized))
    );
    // The recovered account already has a DID, so it cannot create another.
    let other = String::from_str(&env, "did:retinax:another");
    assert_eq!(
        client.try_create_did(&new_owner, &other),
        Err(Ok(RecoveryError::AlreadyExists))
    );
}

#[test]
fn keys_registered_by_the_lost_account_are_removed() {
    let env = Env::default();
    let (client, owner, guardians, did) = setup(&env);
    let mut pk = Bytes::new(&env);
    for _ in 0..32 {
        pk.push_back(0x07);
    }
    client.add_did_key(
        &owner,
        &did,
        &String::from_str(&env, "key-1"),
        &DidKeyType::Ed25519,
        &pk,
        &PURPOSE_AUTHENTICATION,
    );
    assert_eq!(client.get_did_keys(&did).len(), 1);

    let new_owner = Address::generate(&env);
    recover(&env, &client, &owner, &new_owner, &guardians);

    assert_eq!(client.get_did_keys(&did).len(), 0);
    // The new controller can register a fresh key under the same fragment.
    client.add_did_key(
        &new_owner,
        &did,
        &String::from_str(&env, "key-1"),
        &DidKeyType::Ed25519,
        &pk,
        &PURPOSE_AUTHENTICATION,
    );
    assert_eq!(client.get_did_keys(&did).len(), 1);
}

#[test]
fn resolution_metadata_reports_the_new_controller() {
    let env = Env::default();
    let (client, owner, guardians, did) = setup(&env);
    let new_owner = Address::generate(&env);

    recover(&env, &client, &owner, &new_owner, &guardians);

    let res = client.resolve_did_document(&did);
    assert_eq!(res.metadata.controller_account, new_owner);
}
