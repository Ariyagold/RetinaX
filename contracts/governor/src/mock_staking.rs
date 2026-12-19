//! Stand-in for the staking contract: same `get_staked` / `get_stake_age` ABI.

#![cfg(test)]

use soroban_sdk::{contract, contractimpl, contracttype, Address, Env};

#[contracttype]
enum Key {
    Staked(Address),
    Since(Address),
    AgeOverride(Address),
}

#[contract]
pub struct MockStaking;

#[contractimpl]
impl MockStaking {
    /// Set the staker's balance; the stake age runs from the current ledger time.
    pub fn stake(env: Env, staker: Address, amount: i128) {
        let store = env.storage().persistent();
        store.set(&Key::Staked(staker.clone()), &amount);
        store.set(&Key::Since(staker), &env.ledger().timestamp());
    }

    /// Pin the stake age so it no longer follows the ledger clock.
    pub fn pin_age(env: Env, staker: Address, age_secs: u64) {
        env.storage()
            .persistent()
            .set(&Key::AgeOverride(staker), &age_secs);
    }

    pub fn get_staked(env: Env, staker: Address) -> i128 {
        env.storage()
            .persistent()
            .get(&Key::Staked(staker))
            .unwrap_or(0)
    }

    pub fn get_stake_age(env: Env, staker: Address) -> u64 {
        let store = env.storage().persistent();
        if let Some(age) = store.get(&Key::AgeOverride(staker.clone())) {
            return age;
        }
        let since: Option<u64> = store.get(&Key::Since(staker));
        since.map_or(0, |s| env.ledger().timestamp().saturating_sub(s))
    }
}
