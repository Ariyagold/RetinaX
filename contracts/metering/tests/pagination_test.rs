#![allow(clippy::unwrap_used, clippy::expect_used)]

//! `list_tenants_page` with 1,000 tenants (#608).

use metering::{MeteringContract, MeteringContractClient, MAX_PAGE_SIZE};
use soroban_sdk::{symbol_short, testutils::Address as _, Address, Env, Vec};

const N: u32 = 1_000;

#[test]
fn list_tenants_pages_through_1000_items() {
    let env = Env::default();
    env.mock_all_auths();
    let id = env.register(MeteringContract, ());
    let client = MeteringContractClient::new(&env, &id);
    client.initialize(&Address::generate(&env));

    let mut all: Vec<Address> = Vec::new(&env);
    for _ in 0..N {
        all.push_back(Address::generate(&env));
    }
    env.as_contract(&id, || {
        env.storage().persistent().set(&symbol_short!("TEN_LST"), &all);
    });

    let mut seen = 0u32;
    let mut start = 0u32;
    loop {
        let page = client.list_tenants_page(&start, &MAX_PAGE_SIZE);
        if page.is_empty() {
            break;
        }
        assert!(page.len() <= MAX_PAGE_SIZE);
        assert_eq!(page.get(0).unwrap(), all.get(start).unwrap());
        seen += page.len();
        start += page.len();
    }
    assert_eq!(seen, N);
    assert_eq!(client.list_tenants_page(&0, &5_000).len(), MAX_PAGE_SIZE);
    assert_eq!(client.list_tenants_page(&N, &10).len(), 0);
    assert_eq!(client.list_tenants().len(), N);
}
