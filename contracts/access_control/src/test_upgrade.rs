//! Admin-gated upgrade keeps state (#597).

use crate::{AccessControlContract, AccessControlContractClient, AccessControlError};
use soroban_sdk::{symbol_short, testutils::Address as _, Address, Bytes, Env};

// A real contract build, so the host accepts the upload. Any valid Wasm works:
// only the upgrade call and the surviving storage are checked.
const WASM: &[u8] = include_bytes!("../../clinical_records/tests/fixtures/clinical_records.wasm");

#[test]
fn only_the_admin_can_upgrade_and_state_is_preserved() {
    let env = Env::default();
    env.mock_all_auths();
    let id = env.register(AccessControlContract, ());
    let client = AccessControlContractClient::new(&env, &id);
    let admin = Address::generate(&env);
    client.initialize(&admin);

    let hash = env.deployer().upload_contract_wasm(Bytes::from_slice(&env, WASM));

    let stranger = Address::generate(&env);
    assert_eq!(
        client.try_upgrade(&stranger, &hash),
        Err(Ok(AccessControlError::Unauthorized))
    );

    client.upgrade(&admin, &hash);

    // The code is replaced, so read the preserved state straight from storage.
    let stored: Address = env.as_contract(&id, || {
        env.storage().instance().get(&symbol_short!("ADMIN")).unwrap()
    });
    assert_eq!(stored, admin);
}
