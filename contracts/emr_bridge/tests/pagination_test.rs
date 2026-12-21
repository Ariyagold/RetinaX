#![allow(clippy::unwrap_used, clippy::expect_used)]

//! Paginated list views with 1,000 items (#608).

use emr_bridge::{EmrBridgeContract, EmrBridgeContractClient, MAX_PAGE_SIZE};
use soroban_sdk::{symbol_short, testutils::Address as _, Address, Env, String, Vec};

const N: u32 = 1_000;

fn setup() -> (Env, Address, EmrBridgeContractClient<'static>) {
    let env = Env::default();
    env.mock_all_auths();
    let id = env.register(EmrBridgeContract, ());
    let client = EmrBridgeContractClient::new(&env, &id);
    client.initialize(&Address::generate(&env));
    (env, id, client)
}

fn names(env: &Env) -> Vec<String> {
    let mut v = Vec::new(env);
    for i in 0..N {
        v.push_back(String::from_str(env, &std::format!("item-{i}")));
    }
    v
}

#[test]
fn list_providers_pages_through_1000_items() {
    let (env, id, client) = setup();
    env.as_contract(&id, || {
        env.storage().persistent().set(&symbol_short!("PRV_LIST"), &names(&env));
    });

    let mut seen = 0u32;
    let mut start = 0u32;
    loop {
        let page = client.list_providers_page(&start, &MAX_PAGE_SIZE);
        if page.is_empty() {
            break;
        }
        assert!(page.len() <= MAX_PAGE_SIZE);
        assert_eq!(page.get(0).unwrap(), String::from_str(&env, &std::format!("item-{start}")));
        seen += page.len();
        start += page.len();
    }
    assert_eq!(seen, N);
    // The page size is capped even when a larger limit is requested.
    assert_eq!(client.list_providers_page(&0, &5_000).len(), MAX_PAGE_SIZE);
    // Past the end is empty.
    assert_eq!(client.list_providers_page(&N, &10).len(), 0);
    // The unpaginated view still returns everything.
    assert_eq!(client.list_providers().len(), N);
}

#[test]
fn patient_exchanges_pages_through_1000_items() {
    let (env, id, client) = setup();
    let patient = String::from_str(&env, "patient-1");
    env.as_contract(&id, || {
        env.storage()
            .persistent()
            .set(&(symbol_short!("PAT_EX"), patient.clone()), &names(&env));
    });

    let first = client.get_patient_exchanges_page(&patient, &0, &10);
    assert_eq!(first.len(), 10);
    let last = client.get_patient_exchanges_page(&patient, &995, &10);
    assert_eq!(last.len(), 5);
    assert_eq!(last.get(4).unwrap(), String::from_str(&env, "item-999"));
    assert_eq!(client.get_patient_exchanges(&patient).len(), N);
}
