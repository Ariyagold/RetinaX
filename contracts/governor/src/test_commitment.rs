//! Vote commitments are bound to the voter address (issue #576).

use soroban_sdk::{Address, BytesN, String as SorobanString};

use crate::{
    test_helpers::{commitment_with_salt, setup},
    voting::VoteChoice,
    ContractError, GovernorContract,
};

/// Published test vector; keep in sync with docs/governance.md.
const VECTOR_VOTER: &str = "GAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAWHF";
const VECTOR_COMMITMENT: [u8; 32] = [
    0xc0, 0x1c, 0x56, 0x1b, 0xe7, 0x09, 0xd0, 0x85, 0x36, 0x0b, 0xcb, 0xc1, 0x16, 0x78, 0x05, 0x4f,
    0xd5, 0x22, 0x93, 0x51, 0x1f, 0x32, 0x0b, 0xa3, 0x23, 0xd2, 0xe3, 0xdb, 0x25, 0x04, 0xa0, 0xfe,
];

#[test]
fn test_published_vector_matches_contract() {
    let gov = setup(1_000);
    let voter = Address::from_string(&SorobanString::from_str(&gov.env, VECTOR_VOTER));
    let salt = BytesN::from_array(&gov.env, &[7u8; 32]);

    let on_chain = gov.env.as_contract(&gov.id, || {
        GovernorContract::hash_commitment(&gov.env, 1, &voter, &VoteChoice::For, &salt)
    });
    assert_eq!(on_chain.to_array(), VECTOR_COMMITMENT);
}

#[test]
fn test_same_choice_and_salt_differ_per_voter() {
    let gov = setup(1_000);
    let a = gov.staker(1_000, 0);
    let b = gov.staker(1_000, 0);
    let salt = BytesN::from_array(&gov.env, &[7u8; 32]);

    let ca = commitment_with_salt(&gov.env, 1, &a, &VoteChoice::For, &salt);
    let cb = commitment_with_salt(&gov.env, 1, &b, &VoteChoice::For, &salt);
    assert_ne!(ca, cb);
}

#[test]
fn test_copied_commitment_cannot_be_revealed_by_another_voter() {
    let gov = setup(1_000);
    let proposer = gov.staker(1_000, 0);
    let a = gov.staker(1_000, 0);
    let b = gov.staker(1_000, 0);
    let id = gov.create(&proposer, crate::proposal::ProposalType::ParameterChange);
    gov.open_voting(&proposer, id);

    // `b` copies `a`'s published commitment and learns `a`'s choice and salt.
    gov.commit(&a, id, &VoteChoice::For, 5);
    let copied = commitment_with_salt(
        &gov.env,
        id,
        &a,
        &VoteChoice::For,
        &BytesN::from_array(&gov.env, &[5u8; 32]),
    );
    gov.client.commit_vote(&b, &id, &copied);

    let salt = BytesN::from_array(&gov.env, &[5u8; 32]);
    assert_eq!(
        gov.client.try_reveal_vote(&b, &id, &VoteChoice::For, &salt),
        Err(Ok(ContractError::CommitmentMismatch))
    );
}
