#![no_std]
// Retain the existing Soroban event topics and payload layouts for deployed consumers.
#![allow(deprecated)]
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used))]

pub mod audit;
pub mod events;
pub mod rewards;
pub mod timelock;

#[cfg(test)]
mod test_slash;

#[cfg(test)]
mod test_appeal;

#[cfg(test)]
mod test_evidence;

extern crate alloc;
use alloc::string::ToString;

use common::admin_tiers::{self, AdminTier};
use common::multisig;
use soroban_sdk::{
    contract, contractimpl, contracttype, symbol_short, token, Address, BytesN, Env, String, Symbol,
};

use timelock::{RateChangeProposal, UnstakeRequest};

/// Preparation data for staking operation
#[contracttype]
#[derive(Clone, Debug)]
pub struct PrepareStake {
    pub staker: Address,
    pub amount: i128,
    pub timestamp: u64,
}

/// Preparation data for withdrawal operation
#[contracttype]
#[derive(Clone, Debug)]
pub struct PrepareWithdraw {
    pub staker: Address,
    pub request_id: u64,
    pub timestamp: u64,
}

// ── Storage key constants ────────────────────────────────────────────────────

const ADMIN: Symbol = symbol_short!("ADMIN");
const PENDING_ADMIN: Symbol = symbol_short!("PEND_ADM");
const INITIALIZED: Symbol = symbol_short!("INIT");
const STAKE_TOKEN: Symbol = symbol_short!("STK_TOK");
const REWARD_TOKEN: Symbol = symbol_short!("RWD_TOK");
const REWARD_RATE: Symbol = symbol_short!("RWD_RATE");
const TOTAL_STAKED: Symbol = symbol_short!("TOT_STK");
const REWARD_PER_TOKEN: Symbol = symbol_short!("RPT");
const LAST_UPDATE: Symbol = symbol_short!("LAST_UPD");
const LOCK_PERIOD: Symbol = symbol_short!("LOCK_PER");
const RATE_DELAY: Symbol = symbol_short!("RATE_DLY");

// Per-user persistent storage uses tuple keys:  (prefix, user_address)
const USER_STAKE: Symbol = symbol_short!("STK");
const USER_RPT_PAID: Symbol = symbol_short!("RPT_PAID");
const USER_EARNED: Symbol = symbol_short!("ERND");
// Records the ledger timestamp of a user's first-ever stake deposit.
// Used by the Governor DAO to compute the time-weighted loyalty multiplier.
const USER_SINCE: Symbol = symbol_short!("SINCE");

// Slash recovery / appeals
const SLASH_CTR: Symbol = symbol_short!("SLSH_CTR");
const SLASH_REC: Symbol = symbol_short!("SLSH_REC");
const APPEAL_CTR: Symbol = symbol_short!("APL_CTR");
const APPEAL: Symbol = symbol_short!("APPEAL");
const EVIDENCE_CTR: Symbol = symbol_short!("EVD_CTR");
const EVIDENCE: Symbol = symbol_short!("EVIDENCE");

// Delegated staking. A delegator's stake sits in their own balance; DEL_REC
// records which provider it is delegated through. Provider slashes are applied
// lazily through a per-provider index scaled by DELEG_INDEX_SCALE.
const DEL_REC: Symbol = symbol_short!("DEL_REC");
const PROV_CFG: Symbol = symbol_short!("PROV_CFG");
const PROV_TOT: Symbol = symbol_short!("PROV_TOT");
const PROV_IDX: Symbol = symbol_short!("PROV_IDX");
/// Starting value of a provider's slash index.
const DELEG_INDEX_SCALE: i128 = 1_000_000_000;
/// Basis-point denominator (10 000 = 100 %).
const MAX_BPS: u32 = 10_000;

// ── Contract errors ──────────────────────────────────────────────────────────

#[soroban_sdk::contracterror]
#[derive(Copy, Clone, Debug, Eq, PartialEq)]
#[repr(u32)]
pub enum ContractError {
    NotInitialized = 1,
    AlreadyInitialized = 2,
    Unauthorized = 3,
    InvalidInput = 4,
    InsufficientBalance = 5,
    TimelockNotExpired = 6,
    AlreadyWithdrawn = 7,
    RequestNotFound = 8,
    TokensIdentical = 9,
    SlashingUnauthorized = 10,
    RateChangeNotReady = 11,
    NoPendingRateChange = 12,
    MultisigRequired = 13,
    MultisigError = 14,
    Paused = 15,
    SlippageExceeded = 16,
    AppealNotFound = 17,
    AppealAlreadyExists = 18,
    AppealNotPending = 19,
    SlashRecordNotFound = 20,
    RecoveryExceedsSlash = 21,
    AppealAmountInvalid = 22,
    EvidenceNotFound = 23,
    EvidenceNotPending = 24,
    EvidenceBondInvalid = 25,
}

// ── Public-facing types (re-exported for test consumers) ─────────────────────

/// Snapshot of a user's staking position returned by `get_staker_info`.
#[contracttype]
#[derive(Clone, Debug)]
pub struct StakerInfo {
    pub staked: i128,
    pub pending_rewards: i128,
}

/// Immutable record of a slash event, created every time `slash` succeeds.
#[contracttype]
#[derive(Clone, Debug)]
pub struct SlashRecord {
    pub id: u64,
    pub validator: Address,
    pub slashed_by: Address,
    pub amount: i128,
    pub timestamp: u64,
}

/// Lifecycle status of a slash-recovery appeal.
#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum AppealStatus {
    /// Filed, awaiting governance resolution.
    Pending,
    /// Governance approved recovery of `approved_amount`.
    Approved,
    /// Governance rejected the appeal; no recovery.
    Rejected,
}

/// A slashed validator's appeal for partial or full recovery.
#[contracttype]
#[derive(Clone, Debug)]
pub struct SlashAppeal {
    pub id: u64,
    pub validator: Address,
    pub slash_id: u64,
    /// Amount the validator asks to recover (≤ original slash amount).
    pub requested_amount: i128,
    /// Amount governance actually approved (0 if rejected).
    pub approved_amount: i128,
    pub status: AppealStatus,
    pub filed_at: u64,
    pub resolved_at: u64,
}

/// Review status for a bonded slashing evidence submission.
#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum EvidenceStatus {
    Pending,
    Confirmed,
    Rejected,
}

/// An independently reviewable allegation, linked to a slash if confirmed.
/// Evidence bytes live off-chain; `evidence_hash` identifies their digest.
#[contracttype]
#[derive(Clone, Debug)]
pub struct SlashEvidence {
    pub id: u64,
    pub reporter: Address,
    pub validator: Address,
    pub evidence_hash: BytesN<32>,
    pub requested_amount: i128,
    pub bond: i128,
    pub status: EvidenceStatus,
    /// Zero until confirmed; thereafter points to an appealable SlashRecord.
    pub slash_id: u64,
    pub submitted_at: u64,
    pub resolved_at: u64,
}

// ── Contract ─────────────────────────────────────────────────────────────────

/// A delegator's stake delegated through a provider.
#[contracttype]
#[derive(Clone, Debug)]
pub struct Delegation {
    pub provider: Address,
    pub amount: i128,
    /// Provider slash index at the delegator's last sync.
    pub index_snapshot: i128,
}

#[contract]
pub struct StakingContract;

#[contractimpl]
impl StakingContract {
    fn emit_access_violation(env: &Env, caller: &Address, action: &str, required_permission: &str) {
        events::publish_access_violation(
            env,
            caller.clone(),
            String::from_str(env, action),
            String::from_str(env, required_permission),
        );
    }

    fn unauthorized<T>(
        env: &Env,
        caller: &Address,
        action: &str,
        required_permission: &str,
    ) -> Result<T, ContractError> {
        Self::emit_access_violation(env, caller, action, required_permission);
        Err(ContractError::Unauthorized)
    }

    // ── Initialisation ──────────────────────────────────────────────────────

    /// Bootstrap the contract.
    ///
    /// * `stake_token`  – SAC address of the token users stake.
    /// * `reward_token` – SAC address of the token distributed as rewards.
    /// * `reward_rate`  – tokens emitted **per second** across all stakers.
    /// * `lock_period`  – seconds a withdrawal must wait after `request_unstake`.
    pub fn initialize(
        env: Env,
        admin: Address,
        stake_token: Address,
        reward_token: Address,
        reward_rate: i128,
        lock_period: u64,
    ) -> Result<(), ContractError> {
        if env.storage().instance().has(&INITIALIZED) {
            return Err(ContractError::AlreadyInitialized);
        }
        if reward_rate < 0 {
            return Err(ContractError::InvalidInput);
        }
        if stake_token == reward_token {
            return Err(ContractError::TokensIdentical);
        }

        let now = env.ledger().timestamp();

        env.storage().instance().set(&ADMIN, &admin);
        env.storage().instance().set(&INITIALIZED, &true);
        env.storage().instance().set(&STAKE_TOKEN, &stake_token);
        env.storage().instance().set(&REWARD_TOKEN, &reward_token);
        env.storage().instance().set(&REWARD_RATE, &reward_rate);
        env.storage().instance().set(&LAST_UPDATE, &now);
        env.storage().instance().set(&LOCK_PERIOD, &lock_period);
        // TOTAL_STAKED, REWARD_PER_TOKEN, and UNSTK_CTR start at zero;
        // unwrap_or(0) handles absent keys, so no explicit init needed.

        // Bootstrap the initializing admin as SuperAdmin in the tier system
        admin_tiers::set_super_admin(&env, &admin);
        admin_tiers::track_admin(&env, &admin);

        events::publish_initialized(
            &env,
            admin.clone(),
            stake_token.clone(),
            reward_token,
            reward_rate,
            lock_period,
        );

        audit::AuditManager::log_event(
            &env,
            admin,
            "staking.initialize",
            stake_token.to_string(),
            "ok",
        );

        Ok(())
    }

    // ── Staking ─────────────────────────────────────────────────────────────

    /// Deposit `amount` stake tokens.
    ///
    /// The global reward accumulator is updated first so the staker does not
    /// retroactively earn rewards on the newly deposited tokens.
    ///
    /// On a user's very first deposit the current timestamp is recorded under
    /// `USER_SINCE` so the Governor DAO can later compute their loyalty age.
    pub fn stake(env: Env, staker: Address, amount: i128) -> Result<(), ContractError> {
        let _guard = common::ReentrancyGuard::new(&env);
        Self::require_not_paused(&env)?;
        Self::require_initialized(&env)?;
        staker.require_auth();

        if amount <= 0 {
            return Err(ContractError::InvalidInput);
        }

        // 1. Flush global accumulator then snapshot for this user.
        Self::update_reward(&env, &staker);

        // 2. Pull tokens from the staker into the contract.
        let stake_token: Address = env
            .storage()
            .instance()
            .get(&STAKE_TOKEN)
            .ok_or(ContractError::NotInitialized)?;
        token::Client::new(&env, &stake_token).transfer(
            &staker,
            env.current_contract_address(),
            &amount,
        );

        // 3. Increase the user's staked balance and the global total.
        let user_stake_key = (USER_STAKE, staker.clone());
        let prev_stake: i128 = env
            .storage()
            .persistent()
            .get(&user_stake_key)
            .unwrap_or(0i128);
        let new_stake = prev_stake.saturating_add(amount);
        {
            let ttl_key = &user_stake_key;
            env.storage().persistent().set(ttl_key, &new_stake);
            common::ttl::extend_persistent(&env, ttl_key);
        }

        let prev_total: i128 = env.storage().instance().get(&TOTAL_STAKED).unwrap_or(0);
        let new_total = prev_total.saturating_add(amount);
        env.storage().instance().set(&TOTAL_STAKED, &new_total);

        events::publish_staked(&env, staker.clone(), amount, new_total);

        audit::AuditManager::log_event(
            &env,
            staker.clone(),
            "staking.stake",
            soroban_sdk::String::from_str(&env, &amount.to_string()),
            "ok",
        );

        // 4. Record the first-stake timestamp for loyalty age tracking.
        //    Only written once; subsequent top-ups do not reset the clock.
        let since_key = (USER_SINCE, staker.clone());
        if !env.storage().persistent().has(&since_key) {
            let now = env.ledger().timestamp();
            {
                let ttl_key = &since_key;
                env.storage().persistent().set(ttl_key, &now);
                common::ttl::extend_persistent(&env, ttl_key);
            }
        }

        events::publish_staked(&env, staker, amount, new_total);

        Ok(())
    }

    /// Deposit `amount` stake tokens with slippage protection.
    ///
    /// `min_share_bps` specifies the minimum share of the total pool (in basis
    /// points, where 10 000 = 100 %) the staker expects to hold after the
    /// deposit.  If the resulting share is below this threshold — e.g. because
    /// a large deposit was front-run — the transaction reverts with
    /// `SlippageExceeded`.
    ///
    /// Passing `0` disables the check (equivalent to calling `stake` directly).
    pub fn stake_with_tolerance(
        env: Env,
        staker: Address,
        amount: i128,
        min_share_bps: i128,
    ) -> Result<(), ContractError> {
        let _guard = common::ReentrancyGuard::new(&env);
        Self::require_not_paused(&env)?;
        Self::require_initialized(&env)?;
        staker.require_auth();

        if amount <= 0 {
            return Err(ContractError::InvalidInput);
        }
        if !(0..=10_000).contains(&min_share_bps) {
            return Err(ContractError::InvalidInput);
        }

        // 1. Flush global accumulator then snapshot for this user.
        Self::update_reward(&env, &staker);

        // 2. Pull tokens from the staker into the contract.
        let stake_token: Address = env
            .storage()
            .instance()
            .get(&STAKE_TOKEN)
            .ok_or(ContractError::NotInitialized)?;
        token::Client::new(&env, &stake_token).transfer(
            &staker,
            env.current_contract_address(),
            &amount,
        );

        // 3. Increase the user's staked balance and the global total.
        let user_stake_key = (USER_STAKE, staker.clone());
        let prev_stake: i128 = env
            .storage()
            .persistent()
            .get(&user_stake_key)
            .unwrap_or(0i128);
        let new_stake = prev_stake.saturating_add(amount);
        {
            let ttl_key = &user_stake_key;
            env.storage().persistent().set(ttl_key, &new_stake);
            common::ttl::extend_persistent(&env, ttl_key);
        }

        let prev_total: i128 = env.storage().instance().get(&TOTAL_STAKED).unwrap_or(0);
        let new_total = prev_total.saturating_add(amount);
        env.storage().instance().set(&TOTAL_STAKED, &new_total);

        // 4. Slippage check: verify the staker's share meets the minimum.
        if min_share_bps > 0 && new_total > 0 {
            let actual_share_bps = new_stake
                .saturating_mul(10_000)
                .checked_div(new_total)
                .unwrap_or(0);
            if actual_share_bps < min_share_bps {
                events::publish_slippage_exceeded(
                    &env,
                    staker.clone(),
                    min_share_bps,
                    actual_share_bps,
                );
                // Revert all state changes by returning an error.
                // In Soroban, returning Err rolls back the transaction.
                return Err(ContractError::SlippageExceeded);
            }
        }

        // 5. Record the first-stake timestamp for loyalty age tracking.
        let since_key = (USER_SINCE, staker.clone());
        if !env.storage().persistent().has(&since_key) {
            let now = env.ledger().timestamp();
            {
                let ttl_key = &since_key;
                env.storage().persistent().set(ttl_key, &now);
                common::ttl::extend_persistent(&env, ttl_key);
            }
        }

        events::publish_staked(&env, staker.clone(), amount, new_total);

        audit::AuditManager::log_event(
            &env,
            staker,
            "staking.stake_tolerant",
            soroban_sdk::String::from_str(&env, &amount.to_string()),
            "ok",
        );

        Ok(())
    }

    // ── Unstaking ───────────────────────────────────────────────────────────

    /// Queue `amount` tokens for withdrawal after the timelock.
    ///
    /// The staked balance is reduced immediately (preventing reward accrual
    /// on the queued amount) but tokens are only returned after the lock
    /// period via `withdraw`.
    pub fn request_unstake(env: Env, staker: Address, amount: i128) -> Result<u64, ContractError> {
        Self::require_not_paused(&env)?;
        Self::require_initialized(&env)?;
        staker.require_auth();

        if amount <= 0 {
            return Err(ContractError::InvalidInput);
        }

        // 1. Flush rewards before reducing stake.
        Self::update_reward(&env, &staker);

        Self::sync_delegation(&env, &staker);

        // 2. Verify the user has enough free (non-delegated) stake.
        let user_stake_key = (USER_STAKE, staker.clone());
        let prev_stake: i128 = env.storage().persistent().get(&user_stake_key).unwrap_or(0);
        let locked = Self::delegated_amount(&env, &staker);
        if prev_stake.saturating_sub(locked) < amount {
            return Err(ContractError::InsufficientBalance);
        }

        // 3. Reduce staked balance and global total.
        let new_stake = prev_stake.saturating_sub(amount);
        {
            let ttl_key = &user_stake_key;
            env.storage().persistent().set(ttl_key, &new_stake);
            common::ttl::extend_persistent(&env, ttl_key);
        }

        // Fully exiting ends continuous staking, so the loyalty clock resets.
        // Partial unstakes keep the original first-stake timestamp.
        if new_stake == 0 {
            env.storage()
                .persistent()
                .remove(&(USER_SINCE, staker.clone()));
        }

        let prev_total: i128 = env.storage().instance().get(&TOTAL_STAKED).unwrap_or(0);
        let new_total = prev_total.saturating_sub(amount);
        env.storage().instance().set(&TOTAL_STAKED, &new_total);

        // 4. Create the timelock entry.
        let lock_period: u64 = env.storage().instance().get(&LOCK_PERIOD).unwrap_or(0);
        let now = env.ledger().timestamp();
        let unlock_at = now.saturating_add(lock_period);

        let request_id = timelock::next_request_id(&env);
        let request = UnstakeRequest {
            id: request_id,
            staker: staker.clone(),
            amount,
            unlock_at,
            withdrawn: false,
        };
        timelock::store_request(&env, &request);

        events::publish_unstake_requested(&env, request_id, staker.clone(), amount, unlock_at);

        audit::AuditManager::log_event(
            &env,
            staker,
            "staking.unstake_req",
            soroban_sdk::String::from_str(&env, &amount.to_string()),
            "ok",
        );

        Ok(request_id)
    }

    /// Withdraw tokens for a previously queued unstake request.
    ///
    /// Fails with `TimelockNotExpired` if called before `unlock_at`, and
    /// with `AlreadyWithdrawn` on duplicate calls.
    pub fn withdraw(env: Env, staker: Address, request_id: u64) -> Result<(), ContractError> {
        let _guard = common::ReentrancyGuard::new(&env);
        Self::require_initialized(&env)?;
        staker.require_auth();

        let mut request =
            timelock::get_request(&env, request_id).ok_or(ContractError::RequestNotFound)?;

        // Auth: only the original staker may withdraw.
        if request.staker != staker {
            return Self::unauthorized(&env, &staker, "withdraw", "request_owner");
        }
        if request.withdrawn {
            return Err(ContractError::AlreadyWithdrawn);
        }
        if env.ledger().timestamp() < request.unlock_at {
            return Err(ContractError::TimelockNotExpired);
        }

        // Mark as withdrawn before transfer (checks-effects-interactions).
        request.withdrawn = true;
        timelock::store_request(&env, &request);

        // Return tokens to staker.
        let stake_token: Address = env
            .storage()
            .instance()
            .get(&STAKE_TOKEN)
            .ok_or(ContractError::NotInitialized)?;
        token::Client::new(&env, &stake_token).transfer(
            &env.current_contract_address(),
            &staker,
            &request.amount,
        );

        events::publish_withdrawn(&env, request_id, staker.clone(), request.amount);

        audit::AuditManager::log_event(
            &env,
            staker,
            "staking.withdraw",
            soroban_sdk::String::from_str(&env, &request.amount.to_string()),
            "ok",
        );

        Ok(())
    }

    // ── Rewards ─────────────────────────────────────────────────────────────

    /// Claim all accumulated rewards for `staker`.
    ///
    /// Rewards are transferred from the contract's reward-token balance.
    /// The contract must hold sufficient reward tokens (funded by the admin).
    pub fn claim_rewards(env: Env, staker: Address) -> Result<i128, ContractError> {
        let _guard = common::ReentrancyGuard::new(&env);
        Self::require_not_paused(&env)?;
        Self::require_initialized(&env)?;
        staker.require_auth();

        // 1. Sync the accumulator and any slash on the staker's provider.
        Self::update_reward(&env, &staker);
        Self::sync_delegation(&env, &staker);

        // 2. Read and reset the user's earned balance.
        let earned_key = (USER_EARNED, staker.clone());
        let earned: i128 = env.storage().persistent().get(&earned_key).unwrap_or(0);

        if earned <= 0 {
            // Nothing to claim — return without reverting.
            return Ok(0);
        }

        // A delegator's provider takes its commission out of this claim.
        let commission = Self::take_delegation_commission(&env, &staker, earned);
        let net = earned.saturating_sub(commission);

        {
            let ttl_key = &earned_key;
            env.storage().persistent().set(ttl_key, &0i128);
            common::ttl::extend_persistent(&env, ttl_key);
        }

        // 3. Transfer reward tokens to the staker.
        let reward_token: Address = env
            .storage()
            .instance()
            .get(&REWARD_TOKEN)
            .ok_or(ContractError::NotInitialized)?;
        if net > 0 {
            token::Client::new(&env, &reward_token).transfer(
                &env.current_contract_address(),
                &staker,
                &net,
            );
        }

        events::publish_reward_claimed(&env, staker.clone(), net);

        audit::AuditManager::log_event(
            &env,
            staker,
            "staking.claim",
            soroban_sdk::String::from_str(&env, &net.to_string()),
            "ok",
        );

        Ok(net)
    }

    // ── View functions ───────────────────────────────────────────────────────

    /// Return the user's current staked balance.
    pub fn get_staked(env: Env, staker: Address) -> i128 {
        let key = (USER_STAKE, staker);
        env.storage().persistent().get(&key).unwrap_or(0)
    }

    /// Return real-time pending rewards for a staker without mutating state.
    pub fn get_pending_rewards(env: Env, staker: Address) -> i128 {
        let total_staked: i128 = env.storage().instance().get(&TOTAL_STAKED).unwrap_or(0);
        let reward_rate: i128 = env.storage().instance().get(&REWARD_RATE).unwrap_or(0);
        let stored_rpt: i128 = env.storage().instance().get(&REWARD_PER_TOKEN).unwrap_or(0);
        let last_update: u64 = env.storage().instance().get(&LAST_UPDATE).unwrap_or(0);

        let now = env.ledger().timestamp();
        let elapsed = now.saturating_sub(last_update);
        let current_rpt =
            rewards::compute_reward_per_token(stored_rpt, reward_rate, elapsed, total_staked);

        let staked: i128 = env
            .storage()
            .persistent()
            .get(&(USER_STAKE, staker.clone()))
            .unwrap_or(0);
        let user_rpt_paid: i128 = env
            .storage()
            .persistent()
            .get(&(USER_RPT_PAID, staker.clone()))
            .unwrap_or(0);
        let user_earned: i128 = env
            .storage()
            .persistent()
            .get(&(USER_EARNED, staker))
            .unwrap_or(0);

        rewards::earned(staked, current_rpt, user_rpt_paid, user_earned)
    }

    /// Return the combined staking position for a user.
    ///
    /// Reads persistent storage once for each user key, avoiding the duplicate
    /// reads that calling `get_staked` + `get_pending_rewards` separately would incur.
    pub fn get_staker_info(env: Env, staker: Address) -> StakerInfo {
        let total_staked: i128 = env.storage().instance().get(&TOTAL_STAKED).unwrap_or(0);
        let reward_rate: i128 = env.storage().instance().get(&REWARD_RATE).unwrap_or(0);
        let stored_rpt: i128 = env.storage().instance().get(&REWARD_PER_TOKEN).unwrap_or(0);
        let last_update: u64 = env.storage().instance().get(&LAST_UPDATE).unwrap_or(0);

        let elapsed = env.ledger().timestamp().saturating_sub(last_update);
        let current_rpt =
            rewards::compute_reward_per_token(stored_rpt, reward_rate, elapsed, total_staked);

        let staked: i128 = env
            .storage()
            .persistent()
            .get(&(USER_STAKE, staker.clone()))
            .unwrap_or(0);
        let user_rpt_paid: i128 = env
            .storage()
            .persistent()
            .get(&(USER_RPT_PAID, staker.clone()))
            .unwrap_or(0);
        let user_earned: i128 = env
            .storage()
            .persistent()
            .get(&(USER_EARNED, staker))
            .unwrap_or(0);

        StakerInfo {
            staked,
            pending_rewards: rewards::earned(staked, current_rpt, user_rpt_paid, user_earned),
        }
    }

    /// Return the current global reward rate (tokens per second).
    pub fn get_reward_rate(env: Env) -> i128 {
        env.storage().instance().get(&REWARD_RATE).unwrap_or(0)
    }

    /// Return the sum of all currently staked tokens.
    pub fn get_total_staked(env: Env) -> i128 {
        env.storage().instance().get(&TOTAL_STAKED).unwrap_or(0)
    }

    /// Return the configured unstake lock period in seconds.
    pub fn get_lock_period(env: Env) -> u64 {
        env.storage().instance().get(&LOCK_PERIOD).unwrap_or(0)
    }

    /// Return the configured rate-change delay in seconds.
    pub fn get_rate_change_delay(env: Env) -> u64 {
        env.storage().instance().get(&RATE_DELAY).unwrap_or(0)
    }

    /// Return the pending rate-change proposal, if any.
    pub fn get_pending_rate_change(env: Env) -> Result<RateChangeProposal, ContractError> {
        timelock::get_rate_proposal(&env).ok_or(ContractError::NoPendingRateChange)
    }

    /// Return the details of a specific unstake request.
    pub fn get_unstake_request(env: Env, request_id: u64) -> Result<UnstakeRequest, ContractError> {
        timelock::get_request(&env, request_id).ok_or(ContractError::RequestNotFound)
    }

    /// Return the ledger timestamp when `staker` made their first deposit.
    ///
    /// Returns `0` if the address has never staked.
    pub fn get_stake_since(env: Env, staker: Address) -> u64 {
        env.storage()
            .persistent()
            .get(&(USER_SINCE, staker))
            .unwrap_or(0u64)
    }

    /// Return how many seconds `staker` has been continuously staking.
    ///
    /// Used by the Governor DAO to compute the time-weighted loyalty multiplier:
    /// ```text
    /// loyalty_mult = 1.0 + min(stake_age_days / 365, 1.0)   // up to 2×
    /// ```
    /// Returns `0` if the address has never staked.
    pub fn get_stake_age(env: Env, staker: Address) -> u64 {
        let since: u64 = env
            .storage()
            .persistent()
            .get(&(USER_SINCE, staker))
            .unwrap_or(0u64);
        if since == 0 {
            return 0;
        }
        env.ledger().timestamp().saturating_sub(since)
    }

    pub fn is_initialized(env: Env) -> bool {
        env.storage().instance().has(&INITIALIZED)
    }

    pub fn get_admin(env: Env) -> Result<Address, ContractError> {
        env.storage()
            .instance()
            .get(&ADMIN)
            .ok_or(ContractError::NotInitialized)
    }

    // ── Admin transfer (two-step) ──────────────────────────────────────────

    /// Propose a new admin address. Only the current admin can call this.
    /// The new admin must call `accept_admin` to complete the transfer.
    pub fn propose_admin(
        env: Env,
        current_admin: Address,
        new_admin: Address,
    ) -> Result<(), ContractError> {
        Self::require_initialized(&env)?;
        current_admin.require_auth();
        Self::require_admin(&env, &current_admin, "propose_admin")?;

        env.storage().instance().set(&PENDING_ADMIN, &new_admin);

        events::publish_admin_transfer_proposed(&env, current_admin, new_admin);

        Ok(())
    }

    /// Accept the pending admin transfer. Only the proposed new admin can call this.
    /// Completes the two-step admin transfer process.
    pub fn accept_admin(env: Env, new_admin: Address) -> Result<(), ContractError> {
        Self::require_initialized(&env)?;
        new_admin.require_auth();

        let pending: Address = env
            .storage()
            .instance()
            .get(&PENDING_ADMIN)
            .ok_or(ContractError::InvalidInput)?;

        if new_admin != pending {
            return Self::unauthorized(&env, &new_admin, "accept_admin", "pending_admin");
        }

        let old_admin: Address = env
            .storage()
            .instance()
            .get(&ADMIN)
            .ok_or(ContractError::NotInitialized)?;

        env.storage().instance().set(&ADMIN, &new_admin);
        env.storage().instance().remove(&PENDING_ADMIN);

        events::publish_admin_transfer_accepted(&env, old_admin, new_admin);

        Ok(())
    }

    /// Cancel a pending admin transfer. Only the current admin can call this.
    pub fn cancel_admin_transfer(env: Env, current_admin: Address) -> Result<(), ContractError> {
        Self::require_initialized(&env)?;
        current_admin.require_auth();
        Self::require_admin(&env, &current_admin, "cancel_admin_transfer")?;

        let pending: Address = env
            .storage()
            .instance()
            .get(&PENDING_ADMIN)
            .ok_or(ContractError::InvalidInput)?;

        env.storage().instance().remove(&PENDING_ADMIN);

        events::publish_admin_transfer_cancelled(&env, current_admin, pending);

        Ok(())
    }

    /// Get the pending admin address, if any.
    pub fn get_pending_admin(env: Env) -> Option<Address> {
        env.storage().instance().get(&PENDING_ADMIN)
    }

    // ── Multisig management ──────────────────────────────────────────────────

    /// Configure M-of-N multisig for admin operations.
    ///
    /// Only the current admin can call this.  Once configured, critical
    /// admin operations (`set_reward_rate`, `set_lock_period`) require
    /// a fully-approved multisig proposal.
    pub fn configure_multisig(
        env: Env,
        caller: Address,
        signers: soroban_sdk::Vec<Address>,
        threshold: u32,
    ) -> Result<(), ContractError> {
        Self::require_initialized(&env)?;
        caller.require_auth();
        Self::require_admin(&env, &caller, "configure_multisig")?;

        multisig::configure(&env, signers, threshold).map_err(|_| ContractError::InvalidInput)
    }

    /// Create a multisig proposal for an admin action.
    ///
    /// `action` is a short tag (e.g. `symbol_short!("SET_RATE")`).
    /// `data_hash` is a SHA-256 hash of the action parameters so
    /// approvers can verify intent.
    pub fn propose_admin_action(
        env: Env,
        proposer: Address,
        action: Symbol,
        data_hash: BytesN<32>,
    ) -> Result<u64, ContractError> {
        Self::require_initialized(&env)?;
        proposer.require_auth();

        multisig::propose(&env, &proposer, action, data_hash)
            .map_err(|_| ContractError::MultisigError)
    }

    /// Approve a pending multisig proposal.
    pub fn approve_admin_action(
        env: Env,
        approver: Address,
        proposal_id: u64,
    ) -> Result<(), ContractError> {
        Self::require_initialized(&env)?;
        approver.require_auth();

        multisig::approve(&env, &approver, proposal_id).map_err(|_| ContractError::MultisigError)
    }

    /// Return the current multisig configuration, if any.
    pub fn get_multisig_config(env: Env) -> Option<multisig::MultisigConfig> {
        multisig::get_config(&env)
    }

    /// Return a pending proposal by ID.
    pub fn get_proposal(env: Env, proposal_id: u64) -> Option<multisig::Proposal> {
        multisig::get_proposal(&env, proposal_id)
    }

    // ── Admin functions ──────────────────────────────────────────────────────

    /// Propose a reward-rate change.
    ///
    /// The global accumulator is flushed at the current rate *before* the
    /// rate changes, so existing stakers never lose or gain rewards
    /// retroactively.
    ///
    /// When multisig is configured, `proposal_id` must reference a fully
    /// approved proposal with action `"SET_RATE"`.  When multisig is not
    /// configured, pass `0` and the legacy single-admin path is used.
    pub fn set_reward_rate(
        env: Env,
        caller: Address,
        new_rate: i128,
        proposal_id: u64,
    ) -> Result<(), ContractError> {
        Self::require_initialized(&env)?;
        caller.require_auth();
        Self::require_admin_tier(&env, &caller, &AdminTier::ContractAdmin, "set_reward_rate")?;

        if new_rate < 0 {
            return Err(ContractError::InvalidInput);
        }

        // If multisig is configured, require an executable proposal and consume it.
        if !multisig::is_legacy_admin_allowed(&env) {
            if proposal_id == 0 {
                return Err(ContractError::MultisigRequired);
            }
            let proposal =
                multisig::get_proposal(&env, proposal_id).ok_or(ContractError::MultisigRequired)?;
            if proposal.action != symbol_short!("RWD_RATE")
                || !multisig::is_executable(&env, proposal_id)
            {
                return Err(ContractError::MultisigRequired);
            }
            multisig::mark_executed(&env, proposal_id).map_err(|_| ContractError::MultisigError)?;
        } else {
            Self::require_admin_tier(&env, &caller, &AdminTier::ContractAdmin, "set_reward_rate")?;
        }

        let delay: u64 = env.storage().instance().get(&RATE_DELAY).unwrap_or(0);

        if delay == 0 {
            // No delay configured — apply immediately.
            Self::update_global_reward(&env);
            env.storage().instance().set(&REWARD_RATE, &new_rate);
            events::publish_reward_rate_set(&env, new_rate);
        } else {
            let effective_at = env.ledger().timestamp().saturating_add(delay);
            let proposal = RateChangeProposal {
                new_rate,
                effective_at,
            };
            timelock::store_rate_proposal(&env, &proposal);
            events::publish_reward_rate_proposed(&env, new_rate, effective_at);
        }

        Ok(())
    }

    /// Apply a previously proposed reward-rate change after the delay.
    pub fn apply_reward_rate(env: Env, caller: Address) -> Result<(), ContractError> {
        Self::require_initialized(&env)?;
        caller.require_auth();
        Self::require_admin(&env, &caller, "apply_reward_rate")?;

        let proposal =
            timelock::get_rate_proposal(&env).ok_or(ContractError::NoPendingRateChange)?;

        if env.ledger().timestamp() < proposal.effective_at {
            return Err(ContractError::RateChangeNotReady);
        }

        Self::update_global_reward(&env);
        env.storage()
            .instance()
            .set(&REWARD_RATE, &proposal.new_rate);
        timelock::clear_rate_proposal(&env);

        events::publish_reward_rate_applied(&env, proposal.new_rate);

        Ok(())
    }

    /// Set the mandatory delay (in seconds) for reward-rate changes.
    pub fn set_rate_change_delay(
        env: Env,
        caller: Address,
        delay: u64,
    ) -> Result<(), ContractError> {
        Self::require_initialized(&env)?;
        caller.require_auth();
        Self::require_admin(&env, &caller, "set_rate_change_delay")?;

        env.storage().instance().set(&RATE_DELAY, &delay);

        events::publish_rate_change_delay_set(&env, delay);

        Ok(())
    }

    /// Update the unstake lock period (affects only *future* requests).
    ///
    /// When multisig is configured, `proposal_id` must reference a fully
    /// approved proposal with action `"SET_LOCK"`.  When multisig is not
    /// configured, pass `0` and the legacy single-admin path is used.
    pub fn set_lock_period(
        env: Env,
        caller: Address,
        new_period: u64,
        proposal_id: u64,
    ) -> Result<(), ContractError> {
        Self::require_initialized(&env)?;
        caller.require_auth();
        Self::require_admin_tier(&env, &caller, &AdminTier::ContractAdmin, "set_lock_period")?;

        if !multisig::is_legacy_admin_allowed(&env) {
            if proposal_id == 0 {
                return Err(ContractError::MultisigRequired);
            }
            let proposal =
                multisig::get_proposal(&env, proposal_id).ok_or(ContractError::MultisigRequired)?;
            if proposal.action != symbol_short!("SET_LOCK")
                || !multisig::is_executable(&env, proposal_id)
            {
                return Err(ContractError::MultisigRequired);
            }
            multisig::mark_executed(&env, proposal_id).map_err(|_| ContractError::MultisigError)?;
        } else {
            Self::require_admin_tier(&env, &caller, &AdminTier::ContractAdmin, "set_lock_period")?;
        }

        env.storage().instance().set(&LOCK_PERIOD, &new_period);

        events::publish_lock_period_set(&env, new_period);

        Ok(())
    }

    // ── Admin tier management ────────────────────────────────────────────────

    /// Promotes or assigns a target address to the specified admin tier.
    ///
    /// Only a `SuperAdmin` may call this.
    pub fn promote_admin(
        env: Env,
        caller: Address,
        target: Address,
        tier: AdminTier,
    ) -> Result<(), ContractError> {
        Self::require_initialized(&env)?;
        caller.require_auth();
        if !admin_tiers::promote_admin(&env, &caller, &target, tier) {
            return Self::unauthorized(&env, &caller, "promote_admin", "admin_tier:SuperAdmin");
        }
        admin_tiers::track_admin(&env, &target);
        Ok(())
    }

    /// Removes the admin tier from the target address entirely.
    ///
    /// Only a `SuperAdmin` may call this.
    pub fn demote_admin(env: Env, caller: Address, target: Address) -> Result<(), ContractError> {
        Self::require_initialized(&env)?;
        caller.require_auth();
        if !admin_tiers::demote_admin(&env, &caller, &target) {
            return Self::unauthorized(&env, &caller, "demote_admin", "admin_tier:SuperAdmin");
        }
        admin_tiers::untrack_admin(&env, &target);
        Ok(())
    }

    /// Returns the admin tier of the given address, if any.
    pub fn get_admin_tier(env: Env, admin: Address) -> Option<AdminTier> {
        admin_tiers::get_admin_tier(&env, &admin)
    }

    // ── Pause management ──────────────────────────────────────────────────

    /// Pause all state-mutating operations.
    ///
    /// Requires at least `ContractAdmin` tier, or legacy admin.
    pub fn pause(env: Env, caller: Address) -> Result<(), ContractError> {
        Self::require_initialized(&env)?;
        caller.require_auth();
        Self::require_admin_tier(&env, &caller, &AdminTier::ContractAdmin, "pause")?;
        common::pausable::pause(&env, &caller);
        Ok(())
    }

    /// Resume all state-mutating operations.
    ///
    /// Requires at least `ContractAdmin` tier, or legacy admin.
    pub fn unpause(env: Env, caller: Address) -> Result<(), ContractError> {
        Self::require_initialized(&env)?;
        caller.require_auth();
        Self::require_admin_tier(&env, &caller, &AdminTier::ContractAdmin, "unpause")?;
        common::pausable::unpause(&env, &caller);
        Ok(())
    }

    /// Returns whether the contract is currently paused.
    pub fn is_paused(env: Env) -> bool {
        common::pausable::is_paused(&env)
    }

    // ── Slashing ─────────────────────────────────────────────────────────────

    /// Slash `amount` tokens from a validator's staked balance.
    ///
    /// Only the admin (or a `ContractAdmin`-tier caller) may slash.
    /// Returns `SlashingUnauthorized` when called by any other address.
    ///
    /// If `amount` exceeds the validator's current staked balance the entire
    /// balance is slashed (no partial-slash revert).  The slashed tokens are
    /// retained by the contract and excluded from staking accounting.
    ///
    /// # Errors
    /// * `NotInitialized`       – contract not yet bootstrapped.
    /// * `SlashingUnauthorized` – caller is not an authorised admin.
    /// * `InvalidInput`         – `amount` is zero or negative.
    /// * `InsufficientBalance`  – validator has nothing staked.
    pub fn slash(
        env: Env,
        caller: Address,
        validator: Address,
        amount: i128,
    ) -> Result<i128, ContractError> {
        Self::require_initialized(&env)?;
        caller.require_auth();

        // Only admin-tier callers may slash.
        if Self::require_admin_tier(&env, &caller, &AdminTier::ContractAdmin, "slash").is_err() {
            events::publish_access_violation(
                &env,
                caller.clone(),
                String::from_str(&env, "slash"),
                String::from_str(&env, "admin_tier:ContractAdmin"),
            );
            return Err(ContractError::SlashingUnauthorized);
        }

        if amount <= 0 {
            return Err(ContractError::InvalidInput);
        }

        let user_stake_key = (USER_STAKE, validator.clone());
        let current_stake: i128 = env.storage().persistent().get(&user_stake_key).unwrap_or(0);
        let delegated = Self::delegated_total(&env, &validator);
        let effective = current_stake.saturating_add(delegated);

        if effective <= 0 {
            return Err(ContractError::InsufficientBalance);
        }

        // Cap the slash at the validator's own stake plus the stake delegated to it.
        let slash_amount = amount.min(effective);
        // Delegated stake takes its pro rata share; the rest comes from the validator's own stake.
        let delegated_loss = slash_amount.saturating_mul(delegated) / effective;
        let own_loss = slash_amount.saturating_sub(delegated_loss);
        let new_validator_stake = current_stake.saturating_sub(own_loss);
        {
            let ttl_key = &user_stake_key;
            env.storage().persistent().set(ttl_key, &new_validator_stake);
            common::ttl::extend_persistent(&env, ttl_key);
        }
        if delegated > 0 {
            Self::apply_delegation_slash(&env, &validator, delegated, delegated_loss);
        }

        let prev_total: i128 = env.storage().instance().get(&TOTAL_STAKED).unwrap_or(0);
        let new_total = prev_total.saturating_sub(slash_amount);
        env.storage().instance().set(&TOTAL_STAKED, &new_total);

        // Record an immutable slash history entry so the validator can appeal
        // against a specific slash event.
        let slash_id: u64 = env
            .storage()
            .instance()
            .get(&SLASH_CTR)
            .unwrap_or(0u64)
            .saturating_add(1);
        env.storage().instance().set(&SLASH_CTR, &slash_id);
        let slash_record = SlashRecord {
            id: slash_id,
            validator: validator.clone(),
            slashed_by: caller.clone(),
            amount: slash_amount,
            timestamp: env.ledger().timestamp(),
        };
        {
            let ttl_key = &(SLASH_REC, slash_id);
            env.storage().persistent().set(ttl_key, &slash_record);
            common::ttl::extend_persistent(&env, ttl_key);
        }

        events::publish_slashed(
            &env,
            caller.clone(),
            validator.clone(),
            slash_amount,
            new_validator_stake,
            new_total,
        );

        audit::AuditManager::log_event(
            &env,
            caller,
            "staking.slash",
            soroban_sdk::String::from_str(&env, &slash_amount.to_string()),
            "ok",
        );

        Ok(slash_amount)
    }

    // ── Bonded slashing evidence ────────────────────────────────────────────

    /// Submit an allegation for governance review. Any authenticated address
    /// may deposit a positive bond in the staking token. No slash occurs yet.
    /// The digest commits to evidence stored outside this contract.
    pub fn submit_evidence(
        env: Env,
        reporter: Address,
        validator: Address,
        evidence_hash: BytesN<32>,
        requested_amount: i128,
        bond: i128,
    ) -> Result<u64, ContractError> {
        Self::require_not_paused(&env)?;
        Self::require_initialized(&env)?;
        reporter.require_auth();

        if requested_amount <= 0 {
            return Err(ContractError::InvalidInput);
        }
        if bond <= 0 {
            return Err(ContractError::EvidenceBondInvalid);
        }
        let current_stake: i128 = env
            .storage()
            .persistent()
            .get(&(USER_STAKE, validator.clone()))
            .unwrap_or(0);
        if current_stake <= 0 {
            return Err(ContractError::InsufficientBalance);
        }

        let id = env
            .storage()
            .instance()
            .get::<_, u64>(&EVIDENCE_CTR)
            .unwrap_or(0)
            .checked_add(1)
            .ok_or(ContractError::InvalidInput)?;
        let stake_token: Address = env.storage().instance().get(&STAKE_TOKEN).unwrap();
        token::Client::new(&env, &stake_token).transfer(
            &reporter,
            &env.current_contract_address(),
            &bond,
        );

        let evidence = SlashEvidence {
            id,
            reporter: reporter.clone(),
            validator,
            evidence_hash,
            requested_amount,
            bond,
            status: EvidenceStatus::Pending,
            slash_id: 0,
            submitted_at: env.ledger().timestamp(),
            resolved_at: 0,
        };
        env.storage().instance().set(&EVIDENCE_CTR, &id);
        {
            let ttl_key = &(EVIDENCE, id);
            env.storage().persistent().set(ttl_key, &evidence);
            common::ttl::extend_persistent(&env, ttl_key);
        }
        events::publish_evidence_submitted(&env, id, reporter, evidence.requested_amount, bond);
        Ok(id)
    }

    /// Confirm a pending allegation and perform the slash atomically. Only
    /// authorized ContractAdmin-tier governance may confirm. The reporter's
    /// bond is returned, and `slash_id` links to the existing appeals flow.
    pub fn confirm_evidence(
        env: Env,
        caller: Address,
        evidence_id: u64,
    ) -> Result<u64, ContractError> {
        Self::require_not_paused(&env)?;
        Self::require_initialized(&env)?;
        caller.require_auth();
        Self::require_admin_tier(&env, &caller, &AdminTier::ContractAdmin, "confirm_evidence")?;

        let mut evidence: SlashEvidence = env
            .storage()
            .persistent()
            .get(&(EVIDENCE, evidence_id))
            .ok_or(ContractError::EvidenceNotFound)?;
        if evidence.status != EvidenceStatus::Pending {
            return Err(ContractError::EvidenceNotPending);
        }

        // Reuse the existing slash accounting, record and event path. A
        // failed slash rolls back the entire evidence confirmation.
        Self::slash(
            env.clone(),
            caller.clone(),
            evidence.validator.clone(),
            evidence.requested_amount,
        )?;
        let slash_id: u64 = env.storage().instance().get(&SLASH_CTR).unwrap();
        evidence.status = EvidenceStatus::Confirmed;
        evidence.slash_id = slash_id;
        evidence.resolved_at = env.ledger().timestamp();
        {
            let ttl_key = &(EVIDENCE, evidence_id);
            env.storage().persistent().set(ttl_key, &evidence);
            common::ttl::extend_persistent(&env, ttl_key);
        }

        let stake_token: Address = env.storage().instance().get(&STAKE_TOKEN).unwrap();
        token::Client::new(&env, &stake_token).transfer(
            &env.current_contract_address(),
            &evidence.reporter,
            &evidence.bond,
        );
        events::publish_evidence_resolved(&env, evidence_id, caller, true, slash_id);
        Ok(slash_id)
    }

    /// Reject a pending allegation without slashing. The rejected reporter's
    /// bond is forfeited to the configured admin (governance treasury proxy).
    pub fn reject_evidence(
        env: Env,
        caller: Address,
        evidence_id: u64,
    ) -> Result<(), ContractError> {
        Self::require_not_paused(&env)?;
        Self::require_initialized(&env)?;
        caller.require_auth();
        Self::require_admin_tier(&env, &caller, &AdminTier::ContractAdmin, "reject_evidence")?;

        let mut evidence: SlashEvidence = env
            .storage()
            .persistent()
            .get(&(EVIDENCE, evidence_id))
            .ok_or(ContractError::EvidenceNotFound)?;
        if evidence.status != EvidenceStatus::Pending {
            return Err(ContractError::EvidenceNotPending);
        }

        evidence.status = EvidenceStatus::Rejected;
        evidence.resolved_at = env.ledger().timestamp();
        {
            let ttl_key = &(EVIDENCE, evidence_id);
            env.storage().persistent().set(ttl_key, &evidence);
            common::ttl::extend_persistent(&env, ttl_key);
        }

        let stake_token: Address = env.storage().instance().get(&STAKE_TOKEN).unwrap();
        let admin: Address = env.storage().instance().get(&ADMIN).unwrap();
        token::Client::new(&env, &stake_token).transfer(
            &env.current_contract_address(),
            &admin,
            &evidence.bond,
        );
        events::publish_evidence_resolved(&env, evidence_id, caller, false, 0);
        Ok(())
    }

    /// Inspect evidence status and the associated appealable slash ID.
    pub fn get_evidence(env: Env, evidence_id: u64) -> Result<SlashEvidence, ContractError> {
        env.storage()
            .persistent()
            .get(&(EVIDENCE, evidence_id))
            .ok_or(ContractError::EvidenceNotFound)
    }

    // ── Slash recovery / appeals ────────────────────────────────────────────

    /// File an appeal against a prior slash.
    ///
    /// Only the slashed validator may appeal, and only once per slash.
    /// The appeal enters [`AppealStatus::Pending`] until governance resolves
    /// it via [`resolve_appeal`].  `requested_amount` must be positive and
    /// must not exceed the original slash amount.
    pub fn file_appeal(
        env: Env,
        validator: Address,
        slash_id: u64,
        requested_amount: i128,
    ) -> Result<u64, ContractError> {
        Self::require_not_paused(&env)?;
        Self::require_initialized(&env)?;
        validator.require_auth();

        if requested_amount <= 0 {
            return Err(ContractError::AppealAmountInvalid);
        }

        let slash_record: SlashRecord = env
            .storage()
            .persistent()
            .get(&(SLASH_REC, slash_id))
            .ok_or(ContractError::SlashRecordNotFound)?;

        if slash_record.validator != validator {
            return Err(ContractError::Unauthorized);
        }
        if requested_amount > slash_record.amount {
            return Err(ContractError::RecoveryExceedsSlash);
        }

        // One pending appeal per slash at a time.
        let pending_key = (symbol_short!("APL_SL"), slash_id);
        if env.storage().persistent().has(&pending_key) {
            return Err(ContractError::AppealAlreadyExists);
        }

        let appeal_id: u64 = env
            .storage()
            .instance()
            .get(&APPEAL_CTR)
            .unwrap_or(0u64)
            .saturating_add(1);
        env.storage().instance().set(&APPEAL_CTR, &appeal_id);

        let appeal = SlashAppeal {
            id: appeal_id,
            validator: validator.clone(),
            slash_id,
            requested_amount,
            approved_amount: 0,
            status: AppealStatus::Pending,
            filed_at: env.ledger().timestamp(),
            resolved_at: 0,
        };
        {
            let ttl_key = &(APPEAL, appeal_id);
            env.storage().persistent().set(ttl_key, &appeal);
            common::ttl::extend_persistent(&env, ttl_key);
        }
        {
            let ttl_key = &pending_key;
            env.storage().persistent().set(ttl_key, &true);
            common::ttl::extend_persistent(&env, ttl_key);
        }

        events::publish_appeal_filed(
            &env,
            appeal_id,
            validator.clone(),
            slash_id,
            requested_amount,
        );

        audit::AuditManager::log_event(
            &env,
            validator,
            "staking.appeal_filed",
            soroban_sdk::String::from_str(&env, &appeal_id.to_string()),
            "ok",
        );

        Ok(appeal_id)
    }

    /// Resolve a pending appeal as governance.
    ///
    /// `approved_amount == 0` rejects the appeal.  A positive value restores
    /// that much stake to the validator (partial or full recovery, capped at
    /// the originally slashed amount).  Only admin-tier callers (the Governor
    /// DAO executes approved proposals through an admin/proposer address) may
    /// resolve.
    pub fn resolve_appeal(
        env: Env,
        caller: Address,
        appeal_id: u64,
        approved_amount: i128,
    ) -> Result<(), ContractError> {
        Self::require_not_paused(&env)?;
        Self::require_initialized(&env)?;
        caller.require_auth();
        Self::require_admin_tier(&env, &caller, &AdminTier::ContractAdmin, "resolve_appeal")?;

        if approved_amount < 0 {
            return Err(ContractError::AppealAmountInvalid);
        }

        let mut appeal: SlashAppeal = env
            .storage()
            .persistent()
            .get(&(APPEAL, appeal_id))
            .ok_or(ContractError::AppealNotFound)?;

        if appeal.status != AppealStatus::Pending {
            return Err(ContractError::AppealNotPending);
        }

        let slash_record: SlashRecord = env
            .storage()
            .persistent()
            .get(&(SLASH_REC, appeal.slash_id))
            .ok_or(ContractError::SlashRecordNotFound)?;

        if approved_amount > slash_record.amount {
            return Err(ContractError::RecoveryExceedsSlash);
        }

        if approved_amount == 0 {
            appeal.status = AppealStatus::Rejected;
            appeal.approved_amount = 0;
        } else {
            // Restore stake: credit the validator and bump the global total.
            let user_stake_key = (USER_STAKE, appeal.validator.clone());
            let current: i128 = env.storage().persistent().get(&user_stake_key).unwrap_or(0);
            {
                let ttl_key = &user_stake_key;
                env.storage().persistent().set(ttl_key, &current.saturating_add(approved_amount));
                common::ttl::extend_persistent(&env, ttl_key);
            }

            let prev_total: i128 = env.storage().instance().get(&TOTAL_STAKED).unwrap_or(0);
            env.storage()
                .instance()
                .set(&TOTAL_STAKED, &prev_total.saturating_add(approved_amount));

            appeal.status = AppealStatus::Approved;
            appeal.approved_amount = approved_amount;
        }
        appeal.resolved_at = env.ledger().timestamp();

        {
            let ttl_key = &(APPEAL, appeal_id);
            env.storage().persistent().set(ttl_key, &appeal);
            common::ttl::extend_persistent(&env, ttl_key);
        }
        // Clear the one-pending-appeal lock so future slashes can be appealed.
        env.storage()
            .persistent()
            .remove(&(symbol_short!("APL_SL"), appeal.slash_id));

        events::publish_appeal_resolved(
            &env,
            appeal_id,
            appeal.validator.clone(),
            appeal.slash_id,
            approved_amount,
            appeal.status.clone(),
        );

        audit::AuditManager::log_event(
            &env,
            caller,
            "staking.appeal_resolved",
            soroban_sdk::String::from_str(&env, &appeal_id.to_string()),
            "ok",
        );

        Ok(())
    }

    /// Return a slash record by id.
    pub fn get_slash_record(env: Env, slash_id: u64) -> Result<SlashRecord, ContractError> {
        env.storage()
            .persistent()
            .get(&(SLASH_REC, slash_id))
            .ok_or(ContractError::SlashRecordNotFound)
    }

    /// Return an appeal by id.
    pub fn get_appeal(env: Env, appeal_id: u64) -> Result<SlashAppeal, ContractError> {
        env.storage()
            .persistent()
            .get(&(APPEAL, appeal_id))
            .ok_or(ContractError::AppealNotFound)
    }

    // ── Internal helpers ─────────────────────────────────────────────────────

    /// Guard: revert if the contract is paused.
    fn require_not_paused(env: &Env) -> Result<(), ContractError> {
        common::pausable::require_not_paused(env).map_err(|_| ContractError::Paused)
    }

    /// Guard: revert if the contract is not yet initialized.
    fn require_initialized(env: &Env) -> Result<(), ContractError> {
        if !env.storage().instance().has(&INITIALIZED) {
            return Err(ContractError::NotInitialized);
        }
        Ok(())
    }

    /// Guard: revert if `caller` is not the stored admin.
    /// Kept for backward compatibility.
    fn require_admin(env: &Env, caller: &Address, action: &str) -> Result<(), ContractError> {
        let admin: Address = env
            .storage()
            .instance()
            .get(&ADMIN)
            .ok_or(ContractError::NotInitialized)?;
        if *caller != admin {
            return Self::unauthorized(env, caller, action, "legacy_admin");
        }
        Ok(())
    }

    /// Guard: revert if `caller` does not hold at least `min_tier`.
    /// Falls back to the legacy ADMIN check for backward compatibility.
    fn require_admin_tier(
        env: &Env,
        caller: &Address,
        min_tier: &AdminTier,
        action: &str,
    ) -> Result<(), ContractError> {
        // First check the tiered system
        if admin_tiers::require_tier(env, caller, min_tier) {
            return Ok(());
        }
        // Fall back to legacy admin check
        Self::require_admin(env, caller, action)
    }

    /// Flush the global reward-per-token accumulator without touching any
    /// user-specific state.  Called at the start of every admin mutation that
    /// changes the emission rate.
    fn delegated_total(env: &Env, provider: &Address) -> i128 {
        let key = (PROV_TOT, provider.clone());
        env.storage().persistent().get(&key).unwrap_or(0)
    }

    fn delegated_amount(env: &Env, delegator: &Address) -> i128 {
        let key = (DEL_REC, delegator.clone());
        match env.storage().persistent().get::<_, Delegation>(&key) {
            Some(record) => record.amount,
            None => 0,
        }
    }

    fn provider_index(env: &Env, provider: &Address) -> i128 {
        let key = (PROV_IDX, provider.clone());
        env.storage()
            .persistent()
            .get(&key)
            .unwrap_or(DELEG_INDEX_SCALE)
    }

    /// Scale a provider's index after `loss` of its `delegated` stake was slashed.
    fn apply_delegation_slash(env: &Env, provider: &Address, delegated: i128, loss: i128) {
        let remaining = delegated.saturating_sub(loss);
        let index = Self::provider_index(env, provider);
        let new_index = index.saturating_mul(remaining) / delegated;
        let store = env.storage().persistent();
        store.set(&(PROV_IDX, provider.clone()), &new_index);
        store.set(&(PROV_TOT, provider.clone()), &remaining);
    }

    /// Bring a delegator's record up to date with slashes applied to their provider.
    ///
    /// Slashes are applied lazily: each slash lowers the provider's index, and the
    /// delegator's amount is scaled by the ratio of the current index to the index
    /// at their last sync. The lost stake is removed from their own balance.
    fn sync_delegation(env: &Env, delegator: &Address) {
        let store = env.storage().persistent();
        let record_key = (DEL_REC, delegator.clone());
        let mut record: Delegation = match store.get(&record_key) {
            Some(record) => record,
            None => return,
        };

        let index = Self::provider_index(env, &record.provider);
        if index == record.index_snapshot {
            return;
        }

        // Flush rewards up to now at the stake they were earned on, then reduce it.
        Self::update_reward(env, delegator);

        let remaining = if record.index_snapshot > 0 {
            record.amount.saturating_mul(index) / record.index_snapshot
        } else {
            0
        };
        let lost = record.amount.saturating_sub(remaining);

        let stake_key = (USER_STAKE, delegator.clone());
        let stake: i128 = store.get(&stake_key).unwrap_or(0);
        store.set(&stake_key, &stake.saturating_sub(lost));

        record.amount = remaining;
        record.index_snapshot = index;
        store.set(&record_key, &record);
    }

    /// Split a delegator's gross reward claim and credit the provider's commission.
    ///
    /// Only the delegated share of the delegator's stake pays commission. Returns
    /// the commission taken, or 0 when there is no active delegation.
    fn take_delegation_commission(env: &Env, delegator: &Address, gross: i128) -> i128 {
        let store = env.storage().persistent();
        let record: Delegation = match store.get(&(DEL_REC, delegator.clone())) {
            Some(record) => record,
            None => return 0,
        };
        let staked: i128 = store.get(&(USER_STAKE, delegator.clone())).unwrap_or(0);
        if record.amount <= 0 || staked <= 0 {
            return 0;
        }

        let commission_key = (PROV_CFG, record.provider.clone());
        let bps: u32 = store.get(&commission_key).unwrap_or(0);
        let delegated_share = gross.saturating_mul(record.amount) / staked;
        let commission = delegated_share.saturating_mul(i128::from(bps)) / i128::from(MAX_BPS);
        if commission <= 0 {
            return 0;
        }

        // Credit the commission to the provider's earned balance.
        Self::update_reward(env, &record.provider);
        let earned_key = (USER_EARNED, record.provider.clone());
        let provider_earned: i128 = store.get(&earned_key).unwrap_or(0);
        store.set(&earned_key, &provider_earned.saturating_add(commission));

        commission
    }

    fn update_global_reward(env: &Env) -> i128 {
        let total_staked: i128 = env.storage().instance().get(&TOTAL_STAKED).unwrap_or(0);
        let reward_rate: i128 = env.storage().instance().get(&REWARD_RATE).unwrap_or(0);
        let stored_rpt: i128 = env.storage().instance().get(&REWARD_PER_TOKEN).unwrap_or(0);
        let last_update: u64 = env.storage().instance().get(&LAST_UPDATE).unwrap_or(0);

        let now = env.ledger().timestamp();
        let elapsed = now.saturating_sub(last_update);

        let new_rpt =
            rewards::compute_reward_per_token(stored_rpt, reward_rate, elapsed, total_staked);

        env.storage().instance().set(&REWARD_PER_TOKEN, &new_rpt);
        env.storage().instance().set(&LAST_UPDATE, &now);
        new_rpt
    }

    /// Full per-user reward flush.
    ///
    /// 1. Update the global RPT accumulator.
    /// 2. Compute everything the user has earned since their last snapshot.
    /// 3. Store the updated snapshot so the user's next interaction starts fresh.
    fn update_reward(env: &Env, user: &Address) {
        let current_rpt = Self::update_global_reward(env);

        let staked: i128 = env
            .storage()
            .persistent()
            .get(&(USER_STAKE, user.clone()))
            .unwrap_or(0);
        let user_rpt_paid: i128 = env
            .storage()
            .persistent()
            .get(&(USER_RPT_PAID, user.clone()))
            .unwrap_or(0);
        let user_earned: i128 = env
            .storage()
            .persistent()
            .get(&(USER_EARNED, user.clone()))
            .unwrap_or(0);

        let new_earned = rewards::earned(staked, current_rpt, user_rpt_paid, user_earned);

        {
            let ttl_key = &(USER_EARNED, user.clone());
            env.storage().persistent().set(ttl_key, &new_earned);
            common::ttl::extend_persistent(&env, ttl_key);
        }
        {
            let ttl_key = &(USER_RPT_PAID, user.clone());
            env.storage().persistent().set(ttl_key, &current_rpt);
            common::ttl::extend_persistent(&env, ttl_key);
        }
    }

    // ===== Delegated staking =====

    /// Register as a provider, or update the commission of an existing provider.
    ///
    /// `commission_bps` is the provider's share of each delegator's reward claim,
    /// in basis points (10 000 = 100 %).
    pub fn register_provider(
        env: Env,
        provider: Address,
        commission_bps: u32,
    ) -> Result<(), ContractError> {
        Self::require_not_paused(&env)?;
        Self::require_initialized(&env)?;
        provider.require_auth();

        if commission_bps > MAX_BPS {
            return Err(ContractError::InvalidInput);
        }

        let store = env.storage().persistent();
        store.set(&(PROV_CFG, provider.clone()), &commission_bps);
        env.events()
            .publish((symbol_short!("PROV_REG"), provider), commission_bps);

        Ok(())
    }

    /// Delegate `amount` stake tokens to a registered provider.
    ///
    /// The tokens are staked under the delegator's own balance, so they earn
    /// rewards pro rata like any other stake. The provider's commission is taken
    /// from those rewards when the delegator claims. A delegator can delegate
    /// through one provider at a time; top-ups to the same provider are allowed.
    pub fn delegate(
        env: Env,
        delegator: Address,
        provider: Address,
        amount: i128,
    ) -> Result<(), ContractError> {
        let _guard = common::ReentrancyGuard::new(&env);
        Self::require_not_paused(&env)?;
        Self::require_initialized(&env)?;
        delegator.require_auth();

        if amount <= 0 || delegator == provider {
            return Err(ContractError::InvalidInput);
        }

        let store = env.storage().persistent();
        if !store.has(&(PROV_CFG, provider.clone())) {
            return Err(ContractError::NotProvider);
        }
        let record_key = (DEL_REC, delegator.clone());
        if let Some(record) = store.get::<_, Delegation>(&record_key) {
            if record.provider != provider {
                return Err(ContractError::DelegationExists);
            }
        }

        // A provider whose index reached zero was fully slashed and takes no new stake.
        let index = Self::provider_index(&env, &provider);
        if index <= 0 {
            return Err(ContractError::InvalidInput);
        }

        // Flush rewards and any pending slash before the delegator's stake changes.
        Self::update_reward(&env, &delegator);
        Self::sync_delegation(&env, &delegator);

        let stake_token: Address = env
            .storage()
            .instance()
            .get(&STAKE_TOKEN)
            .ok_or(ContractError::NotInitialized)?;
        token::Client::new(&env, &stake_token).transfer(
            &delegator,
            env.current_contract_address(),
            &amount,
        );

        let stake_key = (USER_STAKE, delegator.clone());
        let prev_stake: i128 = store.get(&stake_key).unwrap_or(0);
        store.set(&stake_key, &prev_stake.saturating_add(amount));

        let instance = env.storage().instance();
        let prev_total: i128 = instance.get(&TOTAL_STAKED).unwrap_or(0);
        instance.set(&TOTAL_STAKED, &prev_total.saturating_add(amount));

        // sync_delegation has already normalised any existing record to the current index.
        let prev_delegated = Self::delegated_amount(&env, &delegator);
        let record = Delegation {
            provider: provider.clone(),
            amount: prev_delegated.saturating_add(amount),
            index_snapshot: index,
        };
        store.set(&record_key, &record);

        let prov_key = (PROV_TOT, provider.clone());
        let prov_total: i128 = store.get(&prov_key).unwrap_or(0);
        store.set(&prov_key, &prov_total.saturating_add(amount));

        let since_key = (USER_SINCE, delegator.clone());
        if !store.has(&since_key) {
            store.set(&since_key, &env.ledger().timestamp());
        }

        env.events()
            .publish((symbol_short!("DELEG"), provider, delegator), amount);

        Ok(())
    }

    /// Remove `amount` of delegated stake. The tokens stay in the delegator's
    /// staked balance and can then be unstaked through the normal path.
    pub fn undelegate(env: Env, delegator: Address, amount: i128) -> Result<(), ContractError> {
        Self::require_not_paused(&env)?;
        Self::require_initialized(&env)?;
        delegator.require_auth();

        if amount <= 0 {
            return Err(ContractError::InvalidInput);
        }

        Self::sync_delegation(&env, &delegator);

        let store = env.storage().persistent();
        let record_key = (DEL_REC, delegator.clone());
        let mut record: Delegation = match store.get(&record_key) {
            Some(record) => record,
            None => return Err(ContractError::DelegationNotFound),
        };
        if amount > record.amount {
            return Err(ContractError::InsufficientBalance);
        }

        record.amount = record.amount.saturating_sub(amount);
        if record.amount == 0 {
            store.remove(&record_key);
        } else {
            store.set(&record_key, &record);
        }

        let prov_key = (PROV_TOT, record.provider.clone());
        let prov_total: i128 = store.get(&prov_key).unwrap_or(0);
        store.set(&prov_key, &prov_total.saturating_sub(amount));

        env.events().publish(
            (symbol_short!("UNDELEG"), record.provider, delegator),
            amount,
        );

        Ok(())
    }

    /// Return a delegator's delegation record, if any.
    ///
    /// The amount reflects slashes applied up to the delegator's most recent
    /// action on the contract (any stake, unstake, claim, delegate or undelegate).
    pub fn get_delegation(env: Env, delegator: Address) -> Option<Delegation> {
        env.storage().persistent().get(&(DEL_REC, delegator))
    }

    /// Return the commission (basis points) a provider has registered.
    pub fn get_provider_commission(env: Env, provider: Address) -> Option<u32> {
        env.storage().persistent().get(&(PROV_CFG, provider))
    }

    /// Return the total stake currently delegated to a provider.
    pub fn get_delegated_total(env: Env, provider: Address) -> i128 {
        Self::delegated_total(&env, &provider)
    }

    // ===== Two-Phase Commit Hooks =====

    /// Prepare phase for stake operation.
    /// Validates inputs and stores preparation data without making state changes.
    pub fn prepare_stake(env: Env, staker: Address, amount: i128) -> Result<(), ContractError> {
        Self::require_initialized(&env)?;

        if amount <= 0 {
            return Err(ContractError::InvalidInput);
        }

        // Check if staker has sufficient balance (without actually transferring)
        let stake_token: Address = env
            .storage()
            .instance()
            .get(&STAKE_TOKEN)
            .ok_or(ContractError::NotInitialized)?;

        let balance = token::Client::new(&env, &stake_token).balance(&staker);
        if balance < amount {
            return Err(ContractError::InsufficientBalance);
        }

        // Store temporary preparation data keyed by staker
        let prep_key = (symbol_short!("PREP_STK"), staker.clone());
        let prep_data = PrepareStake {
            staker: staker.clone(),
            amount,
            timestamp: env.ledger().timestamp(),
        };
        env.storage().temporary().set(&prep_key, &prep_data);

        Ok(())
    }

    /// Commit phase for stake operation.
    /// Retrieves preparation data and executes the actual stake.
    pub fn commit_stake(env: Env, staker: Address, amount: i128) -> Result<(), ContractError> {
        Self::require_initialized(&env)?;

        // Retrieve and verify preparation data
        let prep_key = (symbol_short!("PREP_STK"), staker.clone());
        let prep_data: PrepareStake = env
            .storage()
            .temporary()
            .get(&prep_key)
            .ok_or(ContractError::InvalidInput)?;

        if prep_data.staker != staker || prep_data.amount != amount {
            return Err(ContractError::InvalidInput);
        }

        // Clean up preparation data before executing (checks-effects-interactions)
        env.storage().temporary().remove(&prep_key);

        // Execute the actual staking
        Self::stake(env, staker, amount)
    }

    /// Rollback for stake operation.
    /// Cleans up preparation data without making state changes.
    pub fn rollback_stake(env: Env, staker: Address, _amount: i128) -> Result<(), ContractError> {
        let prep_key = (symbol_short!("PREP_STK"), staker);
        env.storage().temporary().remove(&prep_key);
        Ok(())
    }

    /// Prepare phase for request_unstake operation.
    /// Validates that the staker has sufficient staked balance.
    pub fn prepare_request_unstake(
        env: Env,
        staker: Address,
        amount: i128,
    ) -> Result<(), ContractError> {
        Self::require_initialized(&env)?;

        if amount <= 0 {
            return Err(ContractError::InvalidInput);
        }

        let user_stake_key = (USER_STAKE, staker.clone());
        let staked: i128 = env.storage().persistent().get(&user_stake_key).unwrap_or(0);
        if staked < amount {
            return Err(ContractError::InsufficientBalance);
        }

        let prep_key = (symbol_short!("PREP_USTK"), staker.clone());
        let prep_data = PrepareStake {
            staker: staker.clone(),
            amount,
            timestamp: env.ledger().timestamp(),
        };
        env.storage().temporary().set(&prep_key, &prep_data);

        Ok(())
    }

    /// Commit phase for request_unstake operation.
    pub fn commit_request_unstake(
        env: Env,
        staker: Address,
        amount: i128,
    ) -> Result<u64, ContractError> {
        Self::require_initialized(&env)?;

        let prep_key = (symbol_short!("PREP_USTK"), staker.clone());
        let prep_data: PrepareStake = env
            .storage()
            .temporary()
            .get(&prep_key)
            .ok_or(ContractError::InvalidInput)?;

        if prep_data.staker != staker || prep_data.amount != amount {
            return Err(ContractError::InvalidInput);
        }

        env.storage().temporary().remove(&prep_key);

        Self::request_unstake(env, staker, amount)
    }

    /// Rollback for request_unstake operation.
    pub fn rollback_request_unstake(
        env: Env,
        staker: Address,
        _amount: i128,
    ) -> Result<(), ContractError> {
        let prep_key = (symbol_short!("PREP_USTK"), staker);
        env.storage().temporary().remove(&prep_key);
        Ok(())
    }

    /// Prepare phase for withdraw operation.
    /// Validates timelock expiry and withdrawal eligibility.
    pub fn prepare_withdraw(
        env: Env,
        staker: Address,
        request_id: u64,
    ) -> Result<(), ContractError> {
        Self::require_initialized(&env)?;

        // Validate via the timelock module's actual storage
        let request =
            timelock::get_request(&env, request_id).ok_or(ContractError::RequestNotFound)?;

        if request.staker != staker {
            return Err(ContractError::Unauthorized);
        }
        if request.withdrawn {
            return Err(ContractError::AlreadyWithdrawn);
        }
        if env.ledger().timestamp() < request.unlock_at {
            return Err(ContractError::TimelockNotExpired);
        }

        let prep_key = (symbol_short!("PREP_WDR"), staker.clone(), request_id);
        let prep_data = PrepareWithdraw {
            staker: staker.clone(),
            request_id,
            timestamp: env.ledger().timestamp(),
        };
        env.storage().temporary().set(&prep_key, &prep_data);

        Ok(())
    }

    /// Commit phase for withdraw operation.
    pub fn commit_withdraw(
        env: Env,
        staker: Address,
        request_id: u64,
    ) -> Result<(), ContractError> {
        Self::require_initialized(&env)?;

        let prep_key = (symbol_short!("PREP_WDR"), staker.clone(), request_id);
        let prep_data: PrepareWithdraw = env
            .storage()
            .temporary()
            .get(&prep_key)
            .ok_or(ContractError::InvalidInput)?;

        if prep_data.staker != staker || prep_data.request_id != request_id {
            return Err(ContractError::InvalidInput);
        }

        env.storage().temporary().remove(&prep_key);

        Self::withdraw(env, staker, request_id)
    }

    /// Rollback for withdraw operation.
    pub fn rollback_withdraw(
        env: Env,
        staker: Address,
        request_id: u64,
    ) -> Result<(), ContractError> {
        let prep_key = (symbol_short!("PREP_WDR"), staker, request_id);
        env.storage().temporary().remove(&prep_key);
        Ok(())
    }

    /// Prepare phase for claim_rewards operation.
    /// Validates that staker has pending rewards.
    pub fn prepare_claim_rewards(env: Env, staker: Address) -> Result<(), ContractError> {
        Self::require_initialized(&env)?;

        // Check pending rewards without mutating state
        let pending = Self::get_pending_rewards(env.clone(), staker.clone());
        if pending <= 0 {
            return Err(ContractError::InvalidInput);
        }

        let prep_key = (symbol_short!("PREP_CLM"), staker.clone());
        env.storage()
            .temporary()
            .set(&prep_key, &env.ledger().timestamp());

        Ok(())
    }

    /// Commit phase for claim_rewards operation.
    pub fn commit_claim_rewards(env: Env, staker: Address) -> Result<i128, ContractError> {
        Self::require_initialized(&env)?;

        let prep_key = (symbol_short!("PREP_CLM"), staker.clone());
        let _timestamp: u64 = env
            .storage()
            .temporary()
            .get(&prep_key)
            .ok_or(ContractError::InvalidInput)?;

        env.storage().temporary().remove(&prep_key);

        Self::claim_rewards(env, staker)
    }

    /// Rollback for claim_rewards operation.
    pub fn rollback_claim_rewards(env: Env, staker: Address) -> Result<(), ContractError> {
        let prep_key = (symbol_short!("PREP_CLM"), staker);
        env.storage().temporary().remove(&prep_key);
        Ok(())
    }
}

// ── Tests ─────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod test;

#[cfg(test)]
mod test_admin_tiers;

#[cfg(test)]
mod test_multisig;

#[cfg(test)]
mod test_late_quorum;
mod test_reward_multiplier;

#[cfg(test)]
mod test_slippage;

#[cfg(test)]
mod test_loyalty_age;
