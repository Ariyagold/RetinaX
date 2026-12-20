#![allow(clippy::unwrap_used, clippy::expect_used)]

//! `get_flagged_requests_page` with 1,000 flagged requests (#608).

use ai_integration::{AiIntegrationContract, AiIntegrationContractClient, MAX_PAGE_SIZE};
use soroban_sdk::{symbol_short, testutils::Address as _, Address, Env, Vec};

const N: u32 = 1_000;

#[test]
fn flagged_requests_page_through_1000_items() {
    let env = Env::default();
    env.mock_all_auths();
    let id = env.register(AiIntegrationContract, ());
    let client = AiIntegrationContractClient::new(&env, &id);
    client.initialize(&Address::generate(&env), &6_000);

    let mut all: Vec<u64> = Vec::new(&env);
    for i in 0..N {
        all.push_back(u64::from(i) + 1);
    }
    env.as_contract(&id, || {
        env.storage().persistent().set(&symbol_short!("FLAGGED"), &all);
    });

    let mut seen = 0u32;
    let mut start = 0u32;
    loop {
        let page = client.get_flagged_requests_page(&start, &MAX_PAGE_SIZE);
        if page.is_empty() {
            break;
        }
        assert!(page.len() <= MAX_PAGE_SIZE);
        assert_eq!(page.get(0).unwrap(), u64::from(start) + 1);
        seen += page.len();
        start += page.len();
    }
    assert_eq!(seen, N);
    assert_eq!(client.get_flagged_requests_page(&0, &5_000).len(), MAX_PAGE_SIZE);
    assert_eq!(client.get_flagged_requests_page(&N, &10).len(), 0);
    assert_eq!(client.get_flagged_requests().len(), N);
}
