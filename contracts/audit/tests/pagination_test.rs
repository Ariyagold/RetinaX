#![allow(clippy::unwrap_used, clippy::expect_used)]

//! `get_entries_page` with 1,000 entries in one segment (#608).

use audit::contract::{AuditContract, AuditContractClient, AuditLogEntry, SegmentInfo, MAX_PAGE_SIZE};
use soroban_sdk::{symbol_short, testutils::Address as _, Address, Env, Symbol, Vec};

const N: u32 = 1_000;

#[test]
fn entries_page_through_1000_items() {
    let env = Env::default();
    env.mock_all_auths();
    let id = env.register(AuditContract, ());
    let client = AuditContractClient::new(&env, &id);
    client.initialize(&Address::generate(&env));

    let segment = Symbol::new(&env, "big");
    client.create_segment(&segment);

    let actor = Address::generate(&env);
    let mut entries: Vec<AuditLogEntry> = Vec::new(&env);
    for i in 0..N {
        entries.push_back(AuditLogEntry {
            sequence: u64::from(i) + 1,
            timestamp: 1_000 + u64::from(i),
            actor: actor.clone(),
            action: symbol_short!("read"),
            target: symbol_short!("rec"),
            result: symbol_short!("ok"),
        });
    }
    env.as_contract(&id, || {
        env.storage().persistent().set(
            &(symbol_short!("SEGMENTS"), segment.clone()),
            &SegmentInfo {
                entries,
                next_sequence: u64::from(N) + 1,
            },
        );
    });

    let mut seen = 0u32;
    let mut start = 0u32;
    loop {
        let page = client.get_entries_page(&segment, &start, &MAX_PAGE_SIZE);
        if page.is_empty() {
            break;
        }
        assert!(page.len() <= MAX_PAGE_SIZE);
        assert_eq!(page.get(0).unwrap().sequence, u64::from(start) + 1);
        seen += page.len();
        start += page.len();
    }
    assert_eq!(seen, N);
    assert_eq!(client.get_entries_page(&segment, &0, &5_000).len(), MAX_PAGE_SIZE);
    assert_eq!(client.get_entries_page(&segment, &N, &10).len(), 0);
    assert_eq!(client.get_entries(&segment).len(), N);
}
