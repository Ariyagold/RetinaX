//! Voting power comes from the staking contract through cross-contract calls (issue #575).

use soroban_sdk::{testutils::Address as _, Address};

use crate::{
    proposal::{ProposalPhase, ProposalType},
    test_helpers::{setup, DAY},
    voting::{compute_vote_power, VoteChoice},
    ContractError, GovernorContractClient,
};

/// Small supply so one 40_000-token voter (power 200) meets quorum.
const SUPPLY: i128 = 500;

#[test]
fn test_stake_vote_and_pass_without_test_only_storage() {
    let gov = setup(SUPPLY);
    let proposer = Address::generate(&gov.env);
    let voter = Address::generate(&gov.env);
    gov.staking.stake(&proposer, &1_000);
    gov.staking.stake(&voter, &40_000);
    let staked_at = gov.now();

    let id = gov.create(&proposer, ProposalType::ParameterChange);
    gov.open_voting(&proposer, id);

    // Stake age accrues from the staking contract's own clock.
    gov.advance(30 * DAY);
    let age = gov.now() - staked_at;
    let power = gov.vote(&voter, id, VoteChoice::For, 1);
    assert_eq!(power, compute_vote_power(40_000, age));
    assert!(power > 200);

    assert_eq!(gov.close_voting(&voter, id), ProposalPhase::Timelock);
    let timelock_ends = gov.client.get_proposal(&id).unwrap().timelock_ends;
    gov.advance_to(timelock_ends);
    assert_eq!(
        gov.client.advance_phase(&voter, &id),
        ProposalPhase::Execution
    );
    gov.client.execute_proposal(&voter, &id);
    assert_eq!(
        gov.client.get_proposal(&id).unwrap().phase,
        ProposalPhase::Completed
    );
}

#[test]
fn test_vote_power_is_read_from_staking_contract() {
    let gov = setup(SUPPLY);
    let voter = Address::generate(&gov.env);
    assert_eq!(gov.client.get_vote_power(&voter), 0);

    gov.staking.stake(&voter, &10_000);
    assert_eq!(gov.client.get_vote_power(&voter), 100);
}

#[test]
fn test_failing_staking_contract_returns_typed_error() {
    let gov = setup(SUPPLY);
    // A governor whose staking address is not a contract.
    let broken =
        GovernorContractClient::new(&gov.env, &gov.env.register(crate::GovernorContract, ()));
    let dead = Address::generate(&gov.env);
    broken.initialize(&gov.admin, &dead, &Address::generate(&gov.env), &SUPPLY);

    let who = Address::generate(&gov.env);
    assert_eq!(
        broken.try_get_vote_power(&who),
        Err(Ok(ContractError::StakingUnavailable))
    );
    assert_eq!(
        broken.try_create_proposal(
            &who,
            &ProposalType::ParameterChange,
            &soroban_sdk::String::from_str(&gov.env, "t"),
            &soroban_sdk::vec![
                &gov.env,
                crate::proposal::ProposalAction {
                    target: dead.clone(),
                    function: soroban_sdk::symbol_short!("GOV_PRM"),
                    params_hash: soroban_sdk::BytesN::from_array(&gov.env, &[0u8; 32]),
                }
            ],
        ),
        Err(Ok(ContractError::StakingUnavailable))
    );
}

#[test]
fn test_missing_staking_config_returns_typed_error() {
    let gov = setup(SUPPLY);
    gov.env.as_contract(&gov.id, || {
        gov.env
            .storage()
            .instance()
            .remove(&crate::STAKING_CONTRACT);
    });
    assert_eq!(
        gov.client.try_get_vote_power(&Address::generate(&gov.env)),
        Err(Ok(ContractError::StakingUnavailable))
    );
}
