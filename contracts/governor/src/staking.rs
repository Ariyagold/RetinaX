//! Read-only view of the RetinaX staking contract used to weigh votes.

use soroban_sdk::{contractclient, Address, Env};

use crate::{ContractError, STAKING_CONTRACT};

/// The subset of the staking contract ABI the governor depends on.
#[contractclient(name = "StakingClient")]
pub trait StakingInterface {
    fn get_staked(env: Env, staker: Address) -> i128;
    fn get_stake_age(env: Env, staker: Address) -> u64;
}

fn client(env: &Env) -> Result<StakingClient<'_>, ContractError> {
    let address: Address = env
        .storage()
        .instance()
        .get(&STAKING_CONTRACT)
        .ok_or(ContractError::StakingUnavailable)?;
    Ok(StakingClient::new(env, &address))
}

/// Staked balance of `voter`; any failure of the staking contract is `StakingUnavailable`.
pub fn staked_of(env: &Env, voter: &Address) -> Result<i128, ContractError> {
    match client(env)?.try_get_staked(voter) {
        Ok(Ok(amount)) => Ok(amount),
        _ => Err(ContractError::StakingUnavailable),
    }
}

/// Seconds `voter` has been staking; any failure of the staking contract is `StakingUnavailable`.
pub fn stake_age_of(env: &Env, voter: &Address) -> Result<u64, ContractError> {
    match client(env)?.try_get_stake_age(voter) {
        Ok(Ok(age)) => Ok(age),
        _ => Err(ContractError::StakingUnavailable),
    }
}
