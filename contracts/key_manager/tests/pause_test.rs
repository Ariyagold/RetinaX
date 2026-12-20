#![cfg(test)]
#![allow(clippy::unwrap_used)]

//! Emergency pause (#598): guarded entry points fail while paused, revocation
//! and reads stay available.

use key_manager::{
    ContractError, KeyManagerContract, KeyManagerContractClient, KeyPolicy, KeyType,
};
use soroban_sdk::{testutils::Address as _, Address, BytesN, Env, Symbol, Vec};

fn setup() -> (Env, KeyManagerContractClient<'static>, Address, BytesN<32>) {
    let env = Env::default();
    env.mock_all_auths();
    let contract_id = env.register(KeyManagerContract, ());
    let client = KeyManagerContractClient::new(&env, &contract_id);
    let admin = Address::generate(&env);
    client.initialize(&admin, &Address::generate(&env));

    let policy = KeyPolicy {
        max_uses: 0,
        not_before: 0,
        not_after: 0,
        allowed_ops: Vec::new(&env),
    };
    let key_bytes = BytesN::from_array(&env, &[7u8; 32]);
    let key_id = client.create_master_key(&admin, &KeyType::Encryption, &policy, &0u64, &key_bytes);
    (env, client, admin, key_id)
}

#[test]
fn guarded_functions_fail_while_paused() {
    let (env, client, admin, key_id) = setup();
    client.pause(&admin);
    assert!(client.is_paused());

    let policy = KeyPolicy {
        max_uses: 0,
        not_before: 0,
        not_after: 0,
        allowed_ops: Vec::new(&env),
    };
    assert_eq!(
        client.try_create_master_key(
            &admin,
            &KeyType::Signing,
            &policy,
            &0u64,
            &BytesN::from_array(&env, &[8u8; 32]),
        ),
        Err(Ok(ContractError::Paused))
    );
    assert_eq!(
        client.try_use_key(&admin, &key_id, &Symbol::new(&env, "sign")),
        Err(Ok(ContractError::Paused))
    );
    assert_eq!(
        client.try_rotate_key(&admin, &key_id),
        Err(Ok(ContractError::Paused))
    );
    assert_eq!(
        client.try_initiate_recovery(
            &Address::generate(&env),
            &key_id,
            &BytesN::from_array(&env, &[9u8; 32]),
        ),
        Err(Ok(ContractError::Paused))
    );
    assert_eq!(
        client.try_set_identity_contract(&admin, &Address::generate(&env)),
        Err(Ok(ContractError::Paused))
    );

    // Reads stay open.
    assert!(client.get_key_record(&key_id).is_some());

    client.unpause(&admin);
    assert!(!client.is_paused());
    assert_eq!(client.rotate_key(&admin, &key_id), 2);
}

#[test]
fn revoke_stays_available_while_paused() {
    let (_env, client, admin, key_id) = setup();
    client.pause(&admin);
    client.revoke_key(&admin, &key_id);
}

#[test]
fn only_admin_can_pause() {
    let (env, client, _admin, _key_id) = setup();
    let outsider = Address::generate(&env);
    assert_eq!(
        client.try_pause(&outsider),
        Err(Ok(ContractError::Unauthorized))
    );
    assert_eq!(
        client.try_unpause(&outsider),
        Err(Ok(ContractError::Unauthorized))
    );
    assert!(!client.is_paused());
}
