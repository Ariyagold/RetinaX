#![no_std]
// Retain the existing Soroban event topics and payload layouts for deployed consumers.
#![allow(deprecated)]
#![allow(clippy::too_many_arguments)]

#[cfg(test)]
mod test;

use soroban_sdk::{
    contract, contractimpl, contracttype, symbol_short, token, Address, Env, IntoVal, String,
    Symbol, Vec,
};

// ── Storage keys ────────────────────────────────────────────────────────────────

const STREAM_CTR: Symbol = symbol_short!("STRM_CTR");
const STREAM: Symbol = symbol_short!("STREAM");
const CONFIG: Symbol = symbol_short!("CONFIG");
const PROPOSAL_CTR: Symbol = symbol_short!("PR_CTR");
const PROPOSAL: Symbol = symbol_short!("PROPOSAL");
const ALLOCATION: Symbol = symbol_short!("ALLOC");
const GOVERNOR: Symbol = symbol_short!("GOVERNOR");
const ASSET_LIMIT: Symbol = symbol_short!("LIMIT");
const CATEGORY_LIMIT: Symbol = symbol_short!("CAT_LIM");
const CATEGORY_SPENT: Symbol = symbol_short!("CAT_SPT");
const PERIOD_DURATION: Symbol = symbol_short!("PERIOD");

// ── Types ──────────────────────────────────────────────────────────────────────

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TreasuryConfig {
    pub admin: Address,
    pub signers: Vec<Address>,
    pub threshold: u32,
    pub dex_router: Option<Address>,
}

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ProposalStatus {
    Pending,
    Executed,
    Expired,
}

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TransferProposal {
    pub asset: Address,
    pub to: Address,
    pub amount: i128,
}

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SwapProposal {
    pub path: Vec<Address>,
    pub amount_in: i128,
    pub min_out: i128,
}

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ProposalKind {
    Transfer(TransferProposal),
    Swap(SwapProposal),
}

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Proposal {
    pub id: u64,
    pub proposer: Address,
    pub kind: ProposalKind,
    pub category: Symbol,
    pub description: String,
    pub approvals: Vec<Address>,
    pub status: ProposalStatus,
    pub created_at: u64,
    pub expires_at: u64,
}

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AllocationSummary {
    pub category: Symbol,
    pub total_spent: i128,
}

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Stream {
    pub id: u64,
    pub sender: Address,
    pub recipient: Address,
    pub asset: Address,
    pub deposit: i128,
    pub rate: i128,
    pub start_time: u64,
    pub stop_time: u64,
    pub cliff: u64,
    pub claimed_amount: i128,
    pub canceled: bool,
}

#[soroban_sdk::contracterror]
#[derive(Copy, Clone, Debug, Eq, PartialEq)]
#[repr(u32)]
pub enum ContractError {
    AlreadyInitialized = 1,
    NotInitialized = 2,
    NoSigners = 3,
    InvalidThreshold = 4,
    PositiveAmountRequired = 5,
    UnauthorisedProposer = 6,
    FutureExpiryRequired = 7,
    UnauthorisedSigner = 8,
    ProposalNotFound = 9,
    ProposalNotPending = 10,
    ProposalExpired = 11,
    InsufficientApprovals = 12,
    NotAuthorizedCaller = 13,
    UnauthorisedAdmin = 14,
    LimitExceeded = 15,
    InvalidPath = 16,
    DexRouterNotConfigured = 17,
    SwapFailed = 18,
    StreamNotFound = 19,
    StreamAlreadyCanceled = 20,
    CliffNotReached = 21,
    NoClaimableTokens = 22,
    InvalidStreamSchedule = 23,
    /// The contract is paused; fund-moving entry points are disabled.
    Paused = 24,
}

// ── Helpers ────────────────────────────────────────────────────────────────────

/// Fails with `ContractError::Paused` while the emergency pause is active.
fn ensure_not_paused(env: &Env) -> Result<(), ContractError> {
    common::pausable::require_not_paused(env).map_err(|_| ContractError::Paused)
}

fn require_config_admin(env: &Env, admin: &Address) -> Result<(), ContractError> {
    admin.require_auth();
    let cfg = load_config(env)?;
    if cfg.admin != *admin {
        return Err(ContractError::UnauthorisedAdmin);
    }
    Ok(())
}

fn is_signer(env: &Env, who: &Address) -> Result<bool, ContractError> {
    let cfg: TreasuryConfig = env
        .storage()
        .instance()
        .get(&CONFIG)
        .ok_or(ContractError::NotInitialized)?;
    Ok(cfg.signers.iter().any(|s| s == *who))
}

fn load_config(env: &Env) -> Result<TreasuryConfig, ContractError> {
    env.storage()
        .instance()
        .get(&CONFIG)
        .ok_or(ContractError::NotInitialized)
}

fn next_proposal_id(env: &Env) -> u64 {
    let current: u64 = env.storage().instance().get(&PROPOSAL_CTR).unwrap_or(0);
    let next = current.saturating_add(1);
    env.storage().instance().set(&PROPOSAL_CTR, &next);
    next
}

fn next_stream_id(env: &Env) -> u64 {
    let current: u64 = env.storage().instance().get(&STREAM_CTR).unwrap_or(0);
    let next = current.saturating_add(1);
    env.storage().instance().set(&STREAM_CTR, &next);
    next
}

fn stream_key(id: u64) -> (Symbol, u64) {
    (STREAM, id)
}

fn proposal_key(id: u64) -> (Symbol, u64) {
    (PROPOSAL, id)
}

fn allocation_key(asset: &Address, category: &Symbol) -> (Symbol, Address, Symbol) {
    (ALLOCATION, asset.clone(), category.clone())
}

fn asset_limit_key(asset: &Address) -> (Symbol, Address) {
    (ASSET_LIMIT, asset.clone())
}

fn get_asset_limit(env: &Env, asset: &Address) -> i128 {
    env.storage()
        .instance()
        .get(&asset_limit_key(asset))
        .unwrap_or(i128::MAX)
}

fn category_limit_key(category: &Symbol) -> (Symbol, Symbol) {
    (CATEGORY_LIMIT, category.clone())
}

fn get_category_limit(env: &Env, category: &Symbol) -> i128 {
    env.storage()
        .instance()
        .get(&category_limit_key(category))
        .unwrap_or(i128::MAX)
}

fn category_spent_key(category: &Symbol, period_start: u64) -> (Symbol, Symbol, u64) {
    (CATEGORY_SPENT, category.clone(), period_start)
}

fn get_period_start(env: &Env, now: u64) -> u64 {
    let period: u64 = env
        .storage()
        .instance()
        .get(&PERIOD_DURATION)
        .unwrap_or(86400);
    (now / period) * period
}

fn get_category_spent(env: &Env, category: &Symbol, period_start: u64) -> i128 {
    env.storage()
        .instance()
        .get(&category_spent_key(category, period_start))
        .unwrap_or(0)
}

fn has_approval(_env: &Env, proposal: &Proposal, signer: &Address) -> bool {
    proposal.approvals.iter().any(|s| s == *signer)
}

fn count_approvals(proposal: &Proposal) -> u32 {
    proposal.approvals.len()
}

// ── Contract ───────────────────────────────────────────────────────────────────

#[contract]
pub struct TreasuryContract;

#[contractimpl]
impl TreasuryContract {
    pub fn initialize(
        env: Env,
        admin: Address,
        signers: Vec<Address>,
        threshold: u32,
    ) -> Result<(), ContractError> {
        if env.storage().instance().has(&CONFIG) {
            return Err(ContractError::AlreadyInitialized);
        }
        if signers.is_empty() {
            return Err(ContractError::NoSigners);
        }
        if threshold == 0 || threshold > signers.len() {
            return Err(ContractError::InvalidThreshold);
        }

        let cfg = TreasuryConfig {
            admin,
            signers,
            threshold,
            dex_router: None,
        };

        env.storage().instance().set(&CONFIG, &cfg);
        Ok(())
    }

    // ── Emergency pause ─────────────────────────────────────────────────────────

    /// Pause every fund-moving entry point (admin only).
    ///
    /// Blocked while paused: `governor_spend`, proposal creation, approval and
    /// execution, `create_stream` and `cancel_stream`. Read functions and
    /// stream `claim` (a recipient exit) stay available.
    pub fn pause(env: Env, admin: Address) -> Result<(), ContractError> {
        require_config_admin(&env, &admin)?;
        common::pausable::pause(&env, &admin);
        Ok(())
    }

    /// Lift the emergency pause (admin only).
    pub fn unpause(env: Env, admin: Address) -> Result<(), ContractError> {
        require_config_admin(&env, &admin)?;
        common::pausable::unpause(&env, &admin);
        Ok(())
    }

    /// Returns `true` while the emergency pause is active.
    pub fn is_paused(env: Env) -> bool {
        common::pausable::is_paused(&env)
    }

    pub fn set_dex_router(env: Env, admin: Address, router: Address) -> Result<(), ContractError> {
        admin.require_auth();
        let mut cfg = load_config(&env)?;
        if cfg.admin != admin {
            return Err(ContractError::UnauthorisedAdmin);
        }
        cfg.dex_router = Some(router);
        env.storage().instance().set(&CONFIG, &cfg);
        Ok(())
    }

    pub fn set_asset_limit(
        env: Env,
        admin: Address,
        asset: Address,
        limit: i128,
    ) -> Result<(), ContractError> {
        admin.require_auth();
        let cfg = load_config(&env)?;
        if cfg.admin != admin {
            return Err(ContractError::UnauthorisedAdmin);
        }
        env.storage()
            .instance()
            .set(&asset_limit_key(&asset), &limit);

        env.events().publish((symbol_short!("limit"), asset), limit);
        Ok(())
    }

    pub fn get_config(env: Env) -> Result<TreasuryConfig, ContractError> {
        load_config(&env)
    }

    pub fn get_limit(env: Env, asset: Address) -> i128 {
        get_asset_limit(&env, &asset)
    }

    pub fn set_category_limit(
        env: Env,
        admin: Address,
        category: Symbol,
        limit: i128,
    ) -> Result<(), ContractError> {
        admin.require_auth();
        let cfg = load_config(&env)?;
        if cfg.admin != admin {
            return Err(ContractError::UnauthorisedAdmin);
        }
        env.storage()
            .instance()
            .set(&category_limit_key(&category), &limit);

        env.events()
            .publish((symbol_short!("cat_lim"), category), limit);
        Ok(())
    }

    pub fn get_category_limit(env: Env, category: Symbol) -> i128 {
        get_category_limit(&env, &category)
    }

    pub fn set_period_duration(
        env: Env,
        admin: Address,
        duration: u64,
    ) -> Result<(), ContractError> {
        admin.require_auth();
        let cfg = load_config(&env)?;
        if cfg.admin != admin {
            return Err(ContractError::UnauthorisedAdmin);
        }
        if duration == 0 {
            return Err(ContractError::FutureExpiryRequired);
        }
        env.storage().instance().set(&PERIOD_DURATION, &duration);
        env.events().publish((symbol_short!("period"),), duration);
        Ok(())
    }

    pub fn get_period_duration(env: Env) -> u64 {
        env.storage()
            .instance()
            .get(&PERIOD_DURATION)
            .unwrap_or(86400)
    }

    pub fn set_governor(env: Env, caller: Address, governor: Address) -> Result<(), ContractError> {
        caller.require_auth();
        let cfg = load_config(&env)?;
        if caller != cfg.admin {
            return Err(ContractError::UnauthorisedAdmin);
        }
        env.storage().instance().set(&GOVERNOR, &governor);
        Ok(())
    }

    pub fn get_governor(env: Env) -> Option<Address> {
        env.storage().instance().get(&GOVERNOR)
    }

    pub fn governor_spend(
        env: Env,
        caller: Address,
        asset: Address,
        to: Address,
        amount: i128,
        category: Symbol,
    ) -> Result<(), ContractError> {
        ensure_not_paused(&env)?;
        caller.require_auth();

        let governor: Address = env
            .storage()
            .instance()
            .get(&GOVERNOR)
            .ok_or(ContractError::NotAuthorizedCaller)?;
        if caller != governor {
            return Err(ContractError::NotAuthorizedCaller);
        }

        if amount <= 0 {
            return Err(ContractError::PositiveAmountRequired);
        }

        let limit = get_asset_limit(&env, &asset);
        if amount > limit {
            return Err(ContractError::LimitExceeded);
        }

        let category_limit = get_category_limit(&env, &category);
        let now = env.ledger().timestamp();
        let period_start = get_period_start(&env, now);
        let spent = get_category_spent(&env, &category, period_start);
        if spent.saturating_add(amount) > category_limit {
            return Err(ContractError::LimitExceeded);
        }

        token::Client::new(&env, &asset).transfer(&env.current_contract_address(), &to, &amount);

        let key = allocation_key(&asset, &category);
        let mut total_spent: i128 = env.storage().instance().get(&key).unwrap_or(0);
        total_spent = total_spent.saturating_add(amount);
        env.storage().instance().set(&key, &total_spent);

        let spent_key = category_spent_key(&category, period_start);
        let mut period_spent: i128 = env.storage().instance().get(&spent_key).unwrap_or(0);
        period_spent = period_spent.saturating_add(amount);
        env.storage().instance().set(&spent_key, &period_spent);

        env.events()
            .publish((symbol_short!("gov_spend"), asset.clone()), (to, amount));

        Ok(())
    }

    pub fn create_transfer_proposal(
        env: Env,
        proposer: Address,
        asset: Address,
        to: Address,
        amount: i128,
        category: Symbol,
        description: String,
        expires_at: u64,
    ) -> Result<Proposal, ContractError> {
        ensure_not_paused(&env)?;
        proposer.require_auth();

        if amount <= 0 {
            return Err(ContractError::PositiveAmountRequired);
        }

        if !is_signer(&env, &proposer)? {
            return Err(ContractError::UnauthorisedProposer);
        }

        let now = env.ledger().timestamp();
        if expires_at <= now {
            return Err(ContractError::FutureExpiryRequired);
        }

        let limit = get_asset_limit(&env, &asset);
        if amount > limit {
            return Err(ContractError::LimitExceeded);
        }

        let kind = ProposalKind::Transfer(TransferProposal {
            asset: asset.clone(),
            to,
            amount,
        });
        Self::save_new_proposal(env, proposer, kind, category, description, expires_at)
    }

    pub fn create_swap_proposal(
        env: Env,
        proposer: Address,
        path: Vec<Address>,
        amount_in: i128,
        min_out: i128,
        category: Symbol,
        description: String,
        expires_at: u64,
    ) -> Result<Proposal, ContractError> {
        ensure_not_paused(&env)?;
        proposer.require_auth();

        if amount_in <= 0 || min_out <= 0 {
            return Err(ContractError::PositiveAmountRequired);
        }

        if path.len() < 2 {
            return Err(ContractError::InvalidPath);
        }

        if !is_signer(&env, &proposer)? {
            return Err(ContractError::UnauthorisedProposer);
        }

        let now = env.ledger().timestamp();
        if expires_at <= now {
            return Err(ContractError::FutureExpiryRequired);
        }

        let asset_in = path.get(0).unwrap();
        let limit = get_asset_limit(&env, &asset_in);
        if amount_in > limit {
            return Err(ContractError::LimitExceeded);
        }

        let kind = ProposalKind::Swap(SwapProposal {
            path,
            amount_in,
            min_out,
        });
        Self::save_new_proposal(env, proposer, kind, category, description, expires_at)
    }

    fn save_new_proposal(
        env: Env,
        proposer: Address,
        kind: ProposalKind,
        category: Symbol,
        description: String,
        expires_at: u64,
    ) -> Result<Proposal, ContractError> {
        let id = next_proposal_id(&env);

        let mut approvals = Vec::new(&env);
        approvals.push_back(proposer.clone());

        let proposal = Proposal {
            id,
            proposer: proposer.clone(),
            kind: kind.clone(),
            category,
            description,
            approvals,
            status: ProposalStatus::Pending,
            created_at: env.ledger().timestamp(),
            expires_at,
        };

        env.storage().persistent().set(&proposal_key(id), &proposal);

        match kind {
            ProposalKind::Transfer(t) => {
                env.events().publish(
                    (
                        symbol_short!("proposal"),
                        symbol_short!("transfer"),
                        t.asset,
                    ),
                    (id, proposer, t.amount),
                );
            }
            ProposalKind::Swap(s) => {
                let asset_sync = s.path.get(0).unwrap();
                env.events().publish(
                    (symbol_short!("proposal"), symbol_short!("swap"), asset_sync),
                    (id, proposer, s.amount_in),
                );
            }
        }
        Ok(proposal)
    }

    pub fn get_proposal(env: Env, id: u64) -> Option<Proposal> {
        let mut proposal: Proposal = env.storage().persistent().get(&proposal_key(id))?;
        if matches!(proposal.status, ProposalStatus::Pending)
            && env.ledger().timestamp() >= proposal.expires_at
        {
            proposal.status = ProposalStatus::Expired;
        }
        Some(proposal)
    }

    pub fn approve_proposal(env: Env, signer: Address, id: u64) -> Result<(), ContractError> {
        ensure_not_paused(&env)?;
        signer.require_auth();

        if !is_signer(&env, &signer)? {
            return Err(ContractError::UnauthorisedSigner);
        }

        let mut proposal: Proposal = env
            .storage()
            .persistent()
            .get(&proposal_key(id))
            .ok_or(ContractError::ProposalNotFound)?;

        if !matches!(proposal.status, ProposalStatus::Pending) {
            return Err(ContractError::ProposalNotPending);
        }

        let now = env.ledger().timestamp();
        if now >= proposal.expires_at {
            proposal.status = ProposalStatus::Expired;
            env.storage().persistent().set(&proposal_key(id), &proposal);
            return Err(ContractError::ProposalExpired);
        }

        if has_approval(&env, &proposal, &signer) {
            return Ok(());
        }

        proposal.approvals.push_back(signer.clone());
        env.storage().persistent().set(&proposal_key(id), &proposal);

        env.events()
            .publish((symbol_short!("approve"), id, signer), ());

        Ok(())
    }

    pub fn execute_proposal(env: Env, signer: Address, id: u64) -> Result<(), ContractError> {
        ensure_not_paused(&env)?;
        signer.require_auth();

        if !is_signer(&env, &signer)? {
            return Err(ContractError::UnauthorisedSigner);
        }

        let mut proposal: Proposal = env
            .storage()
            .persistent()
            .get(&proposal_key(id))
            .ok_or(ContractError::ProposalNotFound)?;

        if !matches!(proposal.status, ProposalStatus::Pending) {
            return Err(ContractError::ProposalNotPending);
        }

        let now = env.ledger().timestamp();
        if now >= proposal.expires_at {
            proposal.status = ProposalStatus::Expired;
            env.storage().persistent().set(&proposal_key(id), &proposal);
            return Err(ContractError::ProposalExpired);
        }

        let cfg = load_config(&env)?;
        let approvals = count_approvals(&proposal);
        if approvals < cfg.threshold {
            return Err(ContractError::InsufficientApprovals);
        }

        match &proposal.kind {
            ProposalKind::Transfer(t) => {
                let limit = get_asset_limit(&env, &t.asset);
                if t.amount > limit {
                    return Err(ContractError::LimitExceeded);
                }

                let category_limit = get_category_limit(&env, &proposal.category);
                let period_start = get_period_start(&env, now);
                let spent = get_category_spent(&env, &proposal.category, period_start);
                if spent.saturating_add(t.amount) > category_limit {
                    return Err(ContractError::LimitExceeded);
                }

                let token_client = token::Client::new(&env, &t.asset);
                token_client.transfer(&env.current_contract_address(), &t.to, &t.amount);

                let key = allocation_key(&t.asset, &proposal.category);
                let mut total_spent: i128 = env.storage().instance().get(&key).unwrap_or(0);
                total_spent = total_spent.saturating_add(t.amount);
                env.storage().instance().set(&key, &total_spent);

                let spent_key = category_spent_key(&proposal.category, period_start);
                let mut period_spent: i128 = env.storage().instance().get(&spent_key).unwrap_or(0);
                period_spent = period_spent.saturating_add(t.amount);
                env.storage().instance().set(&spent_key, &period_spent);

                env.events().publish(
                    (
                        symbol_short!("executed"),
                        symbol_short!("transfer"),
                        t.asset.clone(),
                    ),
                    (id, t.to.clone(), t.amount),
                );
            }
            ProposalKind::Swap(s) => {
                let asset_in = s.path.get(0).unwrap();
                let limit = get_asset_limit(&env, &asset_in);
                if s.amount_in > limit {
                    return Err(ContractError::LimitExceeded);
                }

                let category_limit = get_category_limit(&env, &proposal.category);
                let period_start = get_period_start(&env, now);
                let spent = get_category_spent(&env, &proposal.category, period_start);
                if spent.saturating_add(s.amount_in) > category_limit {
                    return Err(ContractError::LimitExceeded);
                }

                let router = cfg
                    .dex_router
                    .ok_or(ContractError::DexRouterNotConfigured)?;

                // Authorize Router to spend amount_in.
                let token_client = token::Client::new(&env, &asset_in);
                token_client.approve(
                    &env.current_contract_address(),
                    &router,
                    &s.amount_in,
                    &(env.ledger().sequence() + 100),
                );

                let args = soroban_sdk::vec![
                    &env,
                    env.current_contract_address().into_val(&env),
                    s.path.into_val(&env),
                    s.amount_in.into_val(&env),
                    s.min_out.into_val(&env)
                ];

                let res: i128 = env.invoke_contract(&router, &Symbol::new(&env, "swap"), args);

                if res < s.min_out {
                    return Err(ContractError::SwapFailed);
                }

                let asset_out = s.path.get(s.path.len() - 1).unwrap();

                let key = allocation_key(&asset_in, &proposal.category);
                let mut total_spent: i128 = env.storage().instance().get(&key).unwrap_or(0);
                total_spent = total_spent.saturating_add(s.amount_in);
                env.storage().instance().set(&key, &total_spent);

                let spent_key = category_spent_key(&proposal.category, period_start);
                let mut period_spent: i128 = env.storage().instance().get(&spent_key).unwrap_or(0);
                period_spent = period_spent.saturating_add(s.amount_in);
                env.storage().instance().set(&spent_key, &period_spent);

                env.events().publish(
                    (
                        symbol_short!("executed"),
                        symbol_short!("swap"),
                        asset_in.clone(),
                    ),
                    (id, s.amount_in, asset_out.clone(), res),
                );
            }
        }

        proposal.status = ProposalStatus::Executed;
        env.storage().persistent().set(&proposal_key(id), &proposal);

        Ok(())
    }

    pub fn get_allocation_for_category(
        env: Env,
        asset: Address,
        category: Symbol,
    ) -> AllocationSummary {
        let key = allocation_key(&asset, &category);
        let spent: i128 = env.storage().instance().get(&key).unwrap_or(0);
        AllocationSummary {
            category,
            total_spent: spent,
        }
    }

    pub fn get_category_spent_in_period(env: Env, category: Symbol) -> i128 {
        let now = env.ledger().timestamp();
        let period_start = get_period_start(&env, now);
        get_category_spent(&env, &category, period_start)
    }

    pub fn create_stream(
        env: Env,
        caller: Address,
        recipient: Address,
        asset: Address,
        deposit: i128,
        start_time: u64,
        stop_time: u64,
        rate: i128,
        cliff: u64,
    ) -> Result<u64, ContractError> {
        ensure_not_paused(&env)?;
        caller.require_auth();

        let governor: Option<Address> = env.storage().instance().get(&GOVERNOR);
        let cfg = load_config(&env)?;
        if Some(caller.clone()) != governor && caller != cfg.admin {
            return Err(ContractError::NotAuthorizedCaller);
        }

        if deposit <= 0 || rate <= 0 {
            return Err(ContractError::PositiveAmountRequired);
        }

        if start_time >= stop_time || cliff > stop_time || cliff < start_time {
            return Err(ContractError::InvalidStreamSchedule);
        }

        let limit = get_asset_limit(&env, &asset);
        if deposit > limit {
            return Err(ContractError::LimitExceeded);
        }

        let category = symbol_short!("STREAM");
        let period_start = get_period_start(&env, env.ledger().timestamp());
        let spent = get_category_spent(&env, &category, period_start);
        if spent.saturating_add(deposit) > get_category_limit(&env, &category) {
            return Err(ContractError::LimitExceeded);
        }

        let id = next_stream_id(&env);
        let stream = Stream {
            id,
            sender: caller.clone(),
            recipient: recipient.clone(),
            asset: asset.clone(),
            deposit,
            rate,
            start_time,
            stop_time,
            cliff,
            claimed_amount: 0,
            canceled: false,
        };

        env.storage().persistent().set(&stream_key(id), &stream);

        env.storage().instance().set(
            &category_spent_key(&category, period_start),
            &spent.saturating_add(deposit),
        );
        let key = allocation_key(&asset, &category);
        let mut spent: i128 = env.storage().instance().get(&key).unwrap_or(0);
        spent = spent.saturating_add(deposit);
        env.storage().instance().set(&key, &spent);

        env.events().publish(
            (symbol_short!("stream"), symbol_short!("create")),
            (id, recipient, deposit),
        );

        Ok(id)
    }

    pub fn claim(env: Env, recipient: Address, stream_id: u64) -> Result<i128, ContractError> {
        recipient.require_auth();

        let mut stream: Stream = env
            .storage()
            .persistent()
            .get(&stream_key(stream_id))
            .ok_or(ContractError::StreamNotFound)?;

        if recipient != stream.recipient {
            return Err(ContractError::NotAuthorizedCaller);
        }

        if stream.canceled {
            return Err(ContractError::StreamAlreadyCanceled);
        }

        let now = env.ledger().timestamp();
        if now < stream.cliff {
            return Err(ContractError::CliffNotReached);
        }

        let time_elapsed = if now >= stream.stop_time {
            stream.stop_time.saturating_sub(stream.start_time)
        } else {
            now.saturating_sub(stream.start_time)
        };

        let total_vested = (time_elapsed as i128)
            .saturating_mul(stream.rate)
            .min(stream.deposit);

        let claimable = total_vested.saturating_sub(stream.claimed_amount);
        if claimable <= 0 {
            return Err(ContractError::NoClaimableTokens);
        }

        token::Client::new(&env, &stream.asset).transfer(
            &env.current_contract_address(),
            &stream.recipient,
            &claimable,
        );

        stream.claimed_amount = stream.claimed_amount.saturating_add(claimable);
        env.storage()
            .persistent()
            .set(&stream_key(stream_id), &stream);

        env.events().publish(
            (symbol_short!("stream"), symbol_short!("claim")),
            (stream_id, recipient, claimable),
        );

        Ok(claimable)
    }

    pub fn cancel_stream(env: Env, caller: Address, stream_id: u64) -> Result<(), ContractError> {
        ensure_not_paused(&env)?;
        caller.require_auth();

        let mut stream: Stream = env
            .storage()
            .persistent()
            .get(&stream_key(stream_id))
            .ok_or(ContractError::StreamNotFound)?;

        if stream.canceled {
            return Err(ContractError::StreamAlreadyCanceled);
        }

        let cfg = load_config(&env)?;
        let governor: Option<Address> = env.storage().instance().get(&GOVERNOR);
        if caller != stream.sender && caller != cfg.admin && Some(caller.clone()) != governor {
            return Err(ContractError::NotAuthorizedCaller);
        }

        let now = env.ledger().timestamp();
        if now >= stream.cliff {
            let time_elapsed = if now >= stream.stop_time {
                stream.stop_time.saturating_sub(stream.start_time)
            } else {
                now.saturating_sub(stream.start_time)
            };

            let total_vested = (time_elapsed as i128)
                .saturating_mul(stream.rate)
                .min(stream.deposit);

            let claimable = total_vested.saturating_sub(stream.claimed_amount);
            if claimable > 0 {
                token::Client::new(&env, &stream.asset).transfer(
                    &env.current_contract_address(),
                    &stream.recipient,
                    &claimable,
                );
                stream.claimed_amount = stream.claimed_amount.saturating_add(claimable);
            }
        }

        stream.canceled = true;
        env.storage()
            .persistent()
            .set(&stream_key(stream_id), &stream);

        env.events().publish(
            (symbol_short!("stream"), symbol_short!("cancel")),
            (stream_id, caller),
        );

        Ok(())
    }

    pub fn get_stream(env: Env, stream_id: u64) -> Option<Stream> {
        env.storage().persistent().get(&stream_key(stream_id))
    }

    pub fn get_claimable_amount(env: Env, stream_id: u64) -> Result<i128, ContractError> {
        let stream: Stream = env
            .storage()
            .persistent()
            .get(&stream_key(stream_id))
            .ok_or(ContractError::StreamNotFound)?;

        if stream.canceled {
            return Ok(0);
        }

        let now = env.ledger().timestamp();
        if now < stream.cliff {
            return Ok(0);
        }

        let time_elapsed = if now >= stream.stop_time {
            stream.stop_time.saturating_sub(stream.start_time)
        } else {
            now.saturating_sub(stream.start_time)
        };

        let total_vested = (time_elapsed as i128)
            .saturating_mul(stream.rate)
            .min(stream.deposit);

        Ok(total_vested.saturating_sub(stream.claimed_amount))
    }
}
