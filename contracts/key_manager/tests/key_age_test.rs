//! Key age policy (#600): overdue keys are listed, warned about or refused.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use key_manager::{
    ContractError, KeyManagerContract, KeyManagerContractClient, KeyPolicy, KeyType,
};
use soroban_sdk::{
    symbol_short,
    testutils::{Address as _, Events as _, Ledger},
    Address, BytesN, Env, Vec,
};

const MAX_AGE: u64 = 1_000;

fn setup() -> (Env, KeyManagerContractClient<'static>, Address) {
    let env = Env::default();
    env.mock_all_auths();
    env.ledger().set_timestamp(10_000);
    let contract_id = env.register(KeyManagerContract, ());
    let client = KeyManagerContractClient::new(&env, &contract_id);
    let admin = Address::generate(&env);
    client.initialize(&admin, &Address::generate(&env));
    (env, client, admin)
}

fn aged_key(env: &Env, client: &KeyManagerContractClient, admin: &Address, max_age: u64) -> BytesN<32> {
    let policy = KeyPolicy {
        max_uses: 0,
        not_before: 0,
        not_after: 0,
        max_age,
        allowed_ops: Vec::new(env),
    };
    let key_bytes = BytesN::from_array(env, &[7u8; 32]);
    client.create_master_key(admin, &KeyType::Signing, &policy, &0u64, &key_bytes)
}

#[test]
fn key_within_max_age_is_not_overdue_and_usable() {
    let (env, client, admin) = setup();
    let key = aged_key(&env, &client, &admin, MAX_AGE);

    env.ledger().set_timestamp(10_000 + MAX_AGE);
    assert_eq!(client.get_overdue_keys(&0, &10).len(), 0);
    client.use_key(&admin, &key, &symbol_short!("SIGN"));
}

#[test]
fn overdue_keys_are_listed_and_unlimited_keys_are_not() {
    let (env, client, admin) = setup();
    let aging = aged_key(&env, &client, &admin, MAX_AGE);
    let _forever = aged_key(&env, &client, &admin, 0);

    env.ledger().set_timestamp(10_000 + MAX_AGE + 1);
    let overdue = client.get_overdue_keys(&0, &10);
    assert_eq!(overdue.len(), 1);
    assert_eq!(overdue.get(0).unwrap(), aging);
}

#[test]
fn warning_mode_allows_use_and_emits_an_event() {
    let (env, client, admin) = setup();
    let key = aged_key(&env, &client, &admin, MAX_AGE);
    assert!(!client.is_key_age_strict());

    env.ledger().set_timestamp(10_000 + MAX_AGE + 1);
    client.use_key(&admin, &key, &symbol_short!("SIGN"));

    assert!(!env.events().all().events().is_empty());
}

#[test]
fn strict_mode_refuses_an_overdue_key_until_it_is_rotated() {
    let (env, client, admin) = setup();
    let key = aged_key(&env, &client, &admin, MAX_AGE);
    client.set_key_age_strict(&admin, &true);
    assert!(client.is_key_age_strict());

    env.ledger().set_timestamp(10_000 + MAX_AGE + 1);
    assert_eq!(
        client.try_use_key(&admin, &key, &symbol_short!("SIGN")),
        Err(Ok(ContractError::KeyOverdue))
    );

    // Rotating resets the age, so the key works again and is no longer listed.
    client.rotate_key(&admin, &key);
    assert_eq!(client.get_overdue_keys(&0, &10).len(), 0);
    client.use_key(&admin, &key, &symbol_short!("SIGN"));
}

#[test]
fn only_the_admin_can_change_the_mode() {
    let (env, client, _admin) = setup();
    let other = Address::generate(&env);
    assert_eq!(
        client.try_set_key_age_strict(&other, &true),
        Err(Ok(ContractError::Unauthorized))
    );
}
