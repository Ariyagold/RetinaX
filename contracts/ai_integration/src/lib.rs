#![no_std]
#![allow(clippy::too_many_arguments)]
#![allow(deprecated)]

#[cfg(test)]
mod test;

#[cfg(test)]
mod reputation_tests {
    use super::*;

    #[test]
    fn decays_one_half_per_complete_period_and_saturates() {
        let score = Reputation {
            score: MAX_BPS,
            updated_at: 100,
        };
        assert_eq!(decayed_score(&score, 99), 10_000);
        assert_eq!(decayed_score(&score, 100 + HALF_LIFE - 1), 10_000);
        assert_eq!(decayed_score(&score, 100 + HALF_LIFE), 5_000);
        assert_eq!(decayed_score(&score, 100 + 2 * HALF_LIFE), 2_500);
        assert_eq!(decayed_score(&score, u64::MAX), 0);
    }
}

use soroban_sdk::{
    contract, contractclient, contracterror, contractimpl, contracttype, symbol_short, Address,
    Env, String, Symbol, Vec,
};

const ADMIN: Symbol = symbol_short!("ADMIN");
const INITIALIZED: Symbol = symbol_short!("INIT");
const ACCESS_CONTROL: Symbol = symbol_short!("AC_ADDR");
const THRESHOLD_BPS: Symbol = symbol_short!("THRESH");
const REQUEST_COUNTER: Symbol = symbol_short!("REQCTR");
const PROVIDER_KEY: Symbol = symbol_short!("PROV");
const REQUEST_KEY: Symbol = symbol_short!("REQ");
const RESULT_KEY: Symbol = symbol_short!("RES");
const FLAGGED_KEY: Symbol = symbol_short!("FLAGGED");

/// Largest page any `*_page` view returns, whatever `limit` the caller asks for.
pub const MAX_PAGE_SIZE: u32 = 100;

/// Slice `[start, start + min(limit, MAX_PAGE_SIZE))` out of `items`, clamped to its length.
fn page_bounds(len: u32, start: u32, limit: u32) -> Option<(u32, u32)> {
    if start >= len {
        return None;
    }
    let end = start.saturating_add(limit.min(MAX_PAGE_SIZE)).min(len);
    if end <= start {
        return None;
    }
    Some((start, end))
}

const EVT_INIT: Symbol = symbol_short!("AI_INIT");
const EVT_THRESH_SET: Symbol = symbol_short!("THR_SET");
const EVT_PROVIDER_REG: Symbol = symbol_short!("PRV_REG");
const EVT_PROVIDER_STATUS: Symbol = symbol_short!("PRV_STS");
const EVT_REQUEST_SUBMITTED: Symbol = symbol_short!("REQ_SUB");
const EVT_RESULT_STORED: Symbol = symbol_short!("RES_STO");
const EVT_RESULT_VERIFIED: Symbol = symbol_short!("RES_VFY");
const EVT_MODEL_VERSION: Symbol = symbol_short!("MDL_VER");

const MAX_BPS: u32 = 10_000;
const REPUTATION: Symbol = symbol_short!("REPUTE");
const HALF_LIFE: u64 = 30 * 24 * 60 * 60;

#[contracttype]
#[derive(Clone)]
struct Reputation {
    score: u32,
    updated_at: u64,
}

fn decayed_score(reputation: &Reputation, now: u64) -> u32 {
    let periods = now.saturating_sub(reputation.updated_at) / HALF_LIFE;
    reputation.score >> periods.min(31) as u32
}

#[contracterror]
#[derive(Copy, Clone, Debug, Eq, PartialEq)]
#[repr(u32)]
pub enum AiIntegrationError {
    NotInitialized = 1,
    AlreadyInitialized = 2,
    Unauthorized = 3,
    ProviderNotFound = 4,
    ProviderAlreadyExists = 5,
    ProviderInactive = 6,
    InvalidInput = 7,
    RequestNotFound = 8,
    InvalidState = 9,
    ResultAlreadyExists = 10,
    ResultNotFound = 11,
    ModelVersionMismatch = 12,
}

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ProviderStatus {
    Active,
    Paused,
    Retired,
}

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AiProvider {
    pub provider_id: u32,
    pub operator: Address,
    pub name: String,
    pub model: String,
    /// The model version the provider currently runs (#465). Starts at 1; changed by the admin.
    pub model_version: u32,
    pub endpoint_hash: String,
    pub status: ProviderStatus,
    pub registered_at: u64,
}

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum RequestStatus {
    Pending,
    Completed,
    Flagged,
    Rejected,
}

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AnalysisRequest {
    pub request_id: u64,
    pub provider_id: u32,
    pub requester: Address,
    pub patient: Address,
    pub record_id: u64,
    pub input_hash: String,
    pub task_type: String,
    /// The provider's model version when the request was made (#465).
    pub model_version: u32,
    /// The version the caller pinned the request to, if it pinned one.
    pub pinned_model_version: Option<u32>,
    pub requested_at: u64,
    pub status: RequestStatus,
}

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum VerificationState {
    Unverified,
    Verified,
    Rejected,
}

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AnalysisResult {
    pub request_id: u64,
    pub provider_id: u32,
    /// The model version the request was made against, copied from the request (#465).
    pub model_version: u32,
    pub output_hash: String,
    pub confidence_bps: u32,
    pub anomaly_score_bps: u32,
    pub completed_at: u64,
    pub verification_state: VerificationState,
    pub verification_hash: Option<String>,
    pub verified_at: Option<u64>,
    pub verified_by: Option<Address>,
}

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq, Copy)]
#[repr(u32)]
pub enum Role {
    None = 0,
    Patient = 1,
    Staff = 2,
    Optometrist = 3,
    Ophthalmologist = 4,
    Admin = 5,
}

#[contractclient(name = "AccessControlClient")]
#[allow(dead_code)]
trait AccessControlInterface {
    fn get_role(env: Env, user: Address) -> Role;
}

#[contract]
pub struct AiIntegrationContract;

#[contractimpl]
impl AiIntegrationContract {
    pub fn initialize(
        env: Env,
        admin: Address,
        anomaly_threshold_bps: u32,
    ) -> Result<(), AiIntegrationError> {
        if env.storage().instance().has(&INITIALIZED) {
            return Err(AiIntegrationError::AlreadyInitialized);
        }
        if anomaly_threshold_bps > MAX_BPS {
            return Err(AiIntegrationError::InvalidInput);
        }

        admin.require_auth();
        env.storage().instance().set(&ADMIN, &admin);
        env.storage()
            .instance()
            .set(&THRESHOLD_BPS, &anomaly_threshold_bps);
        env.storage().instance().set(&INITIALIZED, &true);
        env.storage().instance().set(&REQUEST_COUNTER, &0u64);
        env.events()
            .publish((EVT_INIT, admin.clone()), anomaly_threshold_bps);

        Ok(())
    }

    pub fn get_admin(env: Env) -> Result<Address, AiIntegrationError> {
        Self::require_initialized(&env)?;
        env.storage()
            .instance()
            .get(&ADMIN)
            .ok_or(AiIntegrationError::NotInitialized)
    }

    pub fn is_initialized(env: Env) -> bool {
        env.storage().instance().has(&INITIALIZED)
    }

    /// Admin-only: sets the `access_control` contract used to verify clinician sign-off (#619).
    pub fn set_access_control(
        env: Env,
        caller: Address,
        access_control: Address,
    ) -> Result<(), AiIntegrationError> {
        Self::require_initialized(&env)?;
        Self::require_admin(&env, &caller)?;
        env.storage().instance().set(&ACCESS_CONTROL, &access_control);
        Ok(())
    }

    pub fn get_access_control(env: Env) -> Option<Address> {
        env.storage().instance().get(&ACCESS_CONTROL)
    }

    pub fn set_anomaly_threshold(
        env: Env,
        caller: Address,
        anomaly_threshold_bps: u32,
    ) -> Result<(), AiIntegrationError> {
        Self::require_initialized(&env)?;
        Self::require_admin(&env, &caller)?;

        if anomaly_threshold_bps > MAX_BPS {
            return Err(AiIntegrationError::InvalidInput);
        }

        env.storage()
            .instance()
            .set(&THRESHOLD_BPS, &anomaly_threshold_bps);
        env.events()
            .publish((EVT_THRESH_SET, caller), anomaly_threshold_bps);
        Ok(())
    }

    pub fn get_anomaly_threshold(env: Env) -> Result<u32, AiIntegrationError> {
        Self::require_initialized(&env)?;
        env.storage()
            .instance()
            .get(&THRESHOLD_BPS)
            .ok_or(AiIntegrationError::NotInitialized)
    }

    pub fn register_provider(
        env: Env,
        caller: Address,
        provider_id: u32,
        operator: Address,
        name: String,
        model: String,
        endpoint_hash: String,
    ) -> Result<(), AiIntegrationError> {
        Self::require_initialized(&env)?;
        Self::require_admin(&env, &caller)?;

        if provider_id == 0 {
            return Err(AiIntegrationError::InvalidInput);
        }
        Self::validate_non_empty(&name)?;
        Self::validate_non_empty(&model)?;
        Self::validate_non_empty(&endpoint_hash)?;

        let key = (PROVIDER_KEY, provider_id);
        if env.storage().persistent().has(&key) {
            return Err(AiIntegrationError::ProviderAlreadyExists);
        }

        let provider = AiProvider {
            provider_id,
            operator,
            name,
            model,
            model_version: 1,
            endpoint_hash,
            status: ProviderStatus::Active,
            registered_at: env.ledger().timestamp(),
        };

        {
            let ttl_key = &key;
            env.storage().persistent().set(ttl_key, &provider);
            common::ttl::extend_persistent(&env, ttl_key);
        }
        env.events()
            .publish((EVT_PROVIDER_REG, provider_id), provider.clone());
        Ok(())
    }

    pub fn set_provider_status(
        env: Env,
        caller: Address,
        provider_id: u32,
        status: ProviderStatus,
    ) -> Result<(), AiIntegrationError> {
        Self::require_initialized(&env)?;
        Self::require_admin(&env, &caller)?;

        let key = (PROVIDER_KEY, provider_id);
        let mut provider: AiProvider = env
            .storage()
            .persistent()
            .get(&key)
            .ok_or(AiIntegrationError::ProviderNotFound)?;

        provider.status = status;
        {
            let ttl_key = &key;
            env.storage().persistent().set(ttl_key, &provider);
            common::ttl::extend_persistent(&env, ttl_key);
        }
        env.events()
            .publish((EVT_PROVIDER_STATUS, provider_id), provider.clone());

        Ok(())
    }

    pub fn get_provider(env: Env, provider_id: u32) -> Result<AiProvider, AiIntegrationError> {
        Self::require_initialized(&env)?;
        let key = (PROVIDER_KEY, provider_id);
        env.storage()
            .persistent()
            .get(&key)
            .ok_or(AiIntegrationError::ProviderNotFound)
    }

    pub fn submit_analysis_request(
        env: Env,
        caller: Address,
        provider_id: u32,
        patient: Address,
        record_id: u64,
        input_hash: String,
        task_type: String,
    ) -> Result<u64, AiIntegrationError> {
        Self::submit_request_inner(
            env,
            caller,
            provider_id,
            patient,
            record_id,
            input_hash,
            task_type,
            None,
        )
    }

    /// Submits a request pinned to `pinned_model_version` (#465). The request is refused with
    /// `ModelVersionMismatch` unless the provider is currently running exactly that version. The request keeps the
    /// pin, and every result stored for it records the version, so the output can be attributed for audit.
    pub fn submit_pinned_analysis_request(
        env: Env,
        caller: Address,
        provider_id: u32,
        patient: Address,
        record_id: u64,
        input_hash: String,
        task_type: String,
        pinned_model_version: u32,
    ) -> Result<u64, AiIntegrationError> {
        Self::submit_request_inner(
            env,
            caller,
            provider_id,
            patient,
            record_id,
            input_hash,
            task_type,
            Some(pinned_model_version),
        )
    }

    /// Admin-only: records that a provider now runs `model_version` (#465). Requests pinned to any other version are
    /// refused from this point on. Results already stored keep the version they were made against.
    pub fn set_model_version(
        env: Env,
        caller: Address,
        provider_id: u32,
        model_version: u32,
    ) -> Result<(), AiIntegrationError> {
        Self::require_initialized(&env)?;
        Self::require_admin(&env, &caller)?;
        if model_version == 0 {
            return Err(AiIntegrationError::InvalidInput);
        }

        let key = (PROVIDER_KEY, provider_id);
        let mut provider: AiProvider = env
            .storage()
            .persistent()
            .get(&key)
            .ok_or(AiIntegrationError::ProviderNotFound)?;

        provider.model_version = model_version;
        {
            let ttl_key = &key;
            env.storage().persistent().set(ttl_key, &provider);
            common::ttl::extend_persistent(&env, ttl_key);
        }
        env.events()
            .publish((EVT_MODEL_VERSION, provider_id), model_version);
        Ok(())
    }

    pub fn store_analysis_result(
        env: Env,
        caller: Address,
        request_id: u64,
        output_hash: String,
        confidence_bps: u32,
        anomaly_score_bps: u32,
    ) -> Result<RequestStatus, AiIntegrationError> {
        Self::require_initialized(&env)?;
        caller.require_auth();

        if confidence_bps > MAX_BPS || anomaly_score_bps > MAX_BPS {
            return Err(AiIntegrationError::InvalidInput);
        }
        Self::validate_non_empty(&output_hash)?;

        let request_key = (REQUEST_KEY, request_id);
        let mut request: AnalysisRequest = env
            .storage()
            .persistent()
            .get(&request_key)
            .ok_or(AiIntegrationError::RequestNotFound)?;

        if request.status != RequestStatus::Pending {
            return Err(AiIntegrationError::InvalidState);
        }

        let provider_key = (PROVIDER_KEY, request.provider_id);
        let provider: AiProvider = env
            .storage()
            .persistent()
            .get(&provider_key)
            .ok_or(AiIntegrationError::ProviderNotFound)?;

        if provider.operator != caller {
            return Err(AiIntegrationError::Unauthorized);
        }
        if provider.status != ProviderStatus::Active {
            return Err(AiIntegrationError::ProviderInactive);
        }

        let result_key = (RESULT_KEY, request_id);
        if env.storage().persistent().has(&result_key) {
            return Err(AiIntegrationError::ResultAlreadyExists);
        }

        let threshold = Self::get_anomaly_threshold(env.clone())?;
        let next_status = if anomaly_score_bps >= threshold {
            RequestStatus::Flagged
        } else {
            RequestStatus::Completed
        };

        let result = AnalysisResult {
            request_id,
            provider_id: request.provider_id,
            model_version: request.model_version,
            output_hash,
            confidence_bps,
            anomaly_score_bps,
            completed_at: env.ledger().timestamp(),
            verification_state: VerificationState::Unverified,
            verification_hash: None,
            verified_at: None,
            verified_by: None,
        };

        request.status = next_status.clone();

        {
            let ttl_key = &result_key;
            env.storage().persistent().set(ttl_key, &result);
            common::ttl::extend_persistent(&env, ttl_key);
        }
        {
            let ttl_key = &request_key;
            env.storage().persistent().set(ttl_key, &request);
            common::ttl::extend_persistent(&env, ttl_key);
        }

        if next_status == RequestStatus::Flagged {
            let mut flagged: Vec<u64> = env
                .storage()
                .persistent()
                .get(&FLAGGED_KEY)
                .unwrap_or(Vec::new(&env));
            flagged.push_back(request_id);
            {
                let ttl_key = &FLAGGED_KEY;
                env.storage().persistent().set(ttl_key, &flagged);
                common::ttl::extend_persistent(&env, ttl_key);
            }
        }
        env.events()
            .publish((EVT_RESULT_STORED, request_id), result.clone());

        Ok(next_status)
    }

    pub fn verify_analysis_result(
        env: Env,
        caller: Address,
        request_id: u64,
        accepted: bool,
        verification_hash: String,
    ) -> Result<(), AiIntegrationError> {
        Self::require_initialized(&env)?;
        if let Some(ac_addr) = env.storage().instance().get::<_, Address>(&ACCESS_CONTROL) {
            caller.require_auth();
            let role = AccessControlClient::new(&env, &ac_addr).get_role(&caller);
            if role != Role::Optometrist && role != Role::Ophthalmologist {
                return Err(AiIntegrationError::Unauthorized);
            }
        } else {
            Self::require_admin(&env, &caller)?;
        }
        Self::validate_non_empty(&verification_hash)?;

        let request_key = (REQUEST_KEY, request_id);
        let mut request: AnalysisRequest = env
            .storage()
            .persistent()
            .get(&request_key)
            .ok_or(AiIntegrationError::RequestNotFound)?;
        if request.status == RequestStatus::Pending {
            return Err(AiIntegrationError::InvalidState);
        }

        let result_key = (RESULT_KEY, request_id);
        let mut result: AnalysisResult = env
            .storage()
            .persistent()
            .get(&result_key)
            .ok_or(AiIntegrationError::ResultNotFound)?;

        if result.verification_state == VerificationState::Unverified {
            let key = (REPUTATION, request.provider_id);
            let now = env.ledger().timestamp();
            let sample = if accepted { MAX_BPS } else { 0 };
            let score = env
                .storage()
                .persistent()
                .get::<_, Reputation>(&key)
                .map(|old| (decayed_score(&old, now) + sample) / 2)
                .unwrap_or(sample);
            {
                let ttl_key = &key;
                env.storage().persistent().set(ttl_key, &Reputation {
                    score,
                    updated_at: now,
                });
                common::ttl::extend_persistent(&env, ttl_key);
            }
        }

        result.verification_state = if accepted {
            VerificationState::Verified
        } else {
            VerificationState::Rejected
        };
        result.verified_by = Some(caller);
        result.verified_at = Some(env.ledger().timestamp());
        result.verification_hash = Some(verification_hash);

        if !accepted {
            request.status = RequestStatus::Rejected;
            {
                let ttl_key = &request_key;
                env.storage().persistent().set(ttl_key, &request);
                common::ttl::extend_persistent(&env, ttl_key);
            }
        }

        {
            let ttl_key = &result_key;
            env.storage().persistent().set(ttl_key, &result);
            common::ttl::extend_persistent(&env, ttl_key);
        }
        env.events()
            .publish((EVT_RESULT_VERIFIED, request_id, accepted), result.clone());
        Ok(())
    }

    /// Returns the decayed score in basis points, or None before the first review.
    pub fn get_provider_reputation(
        env: Env,
        provider_id: u32,
    ) -> Result<Option<u32>, AiIntegrationError> {
        Self::get_provider(env.clone(), provider_id)?;
        Ok(env
            .storage()
            .persistent()
            .get::<_, Reputation>(&(REPUTATION, provider_id))
            .map(|value| decayed_score(&value, env.ledger().timestamp())))
    }

    pub fn get_analysis_request(
        env: Env,
        request_id: u64,
    ) -> Result<AnalysisRequest, AiIntegrationError> {
        Self::require_initialized(&env)?;

        let request_key = (REQUEST_KEY, request_id);
        env.storage()
            .persistent()
            .get(&request_key)
            .ok_or(AiIntegrationError::RequestNotFound)
    }

    pub fn get_analysis_result(
        env: Env,
        request_id: u64,
    ) -> Result<AnalysisResult, AiIntegrationError> {
        Self::require_initialized(&env)?;

        let result_key = (RESULT_KEY, request_id);
        env.storage()
            .persistent()
            .get(&result_key)
            .ok_or(AiIntegrationError::ResultNotFound)
    }

    /// One page of flagged request IDs, at most `MAX_PAGE_SIZE` per call.
    pub fn get_flagged_requests_page(
        env: Env,
        start: u32,
        limit: u32,
    ) -> Result<Vec<u64>, AiIntegrationError> {
        let flagged = Self::get_flagged_requests(env.clone())?;
        Ok(match page_bounds(flagged.len(), start, limit) {
            Some((a, b)) => flagged.slice(a..b),
            None => Vec::new(&env),
        })
    }

    /// All flagged request IDs. Unbounded: prefer `get_flagged_requests_page`.
    pub fn get_flagged_requests(env: Env) -> Result<Vec<u64>, AiIntegrationError> {
        Self::require_initialized(&env)?;
        Ok(env
            .storage()
            .persistent()
            .get(&FLAGGED_KEY)
            .unwrap_or(Vec::new(&env)))
    }

    /// Shared body of the two submit entry points. `pinned_model_version` is `None` for an unpinned request.
    #[allow(clippy::arithmetic_side_effects, clippy::too_many_arguments)]
    fn submit_request_inner(
        env: Env,
        caller: Address,
        provider_id: u32,
        patient: Address,
        record_id: u64,
        input_hash: String,
        task_type: String,
        pinned_model_version: Option<u32>,
    ) -> Result<u64, AiIntegrationError> {
        Self::require_initialized(&env)?;
        caller.require_auth();
        Self::ensure_provider_active(&env, provider_id)?;
        let provider: AiProvider = env
            .storage()
            .persistent()
            .get(&(PROVIDER_KEY, provider_id))
            .ok_or(AiIntegrationError::ProviderNotFound)?;
        if let Some(pinned) = pinned_model_version {
            if pinned != provider.model_version {
                return Err(AiIntegrationError::ModelVersionMismatch);
            }
        }
        Self::validate_non_empty(&input_hash)?;
        Self::validate_non_empty(&task_type)?;

        let mut counter: u64 = env
            .storage()
            .instance()
            .get(&REQUEST_COUNTER)
            .unwrap_or(0u64);
        counter = counter.saturating_add(1);
        env.storage().instance().set(&REQUEST_COUNTER, &counter);

        let request = AnalysisRequest {
            request_id: counter,
            provider_id,
            requester: caller,
            patient,
            record_id,
            input_hash,
            task_type,
            model_version: provider.model_version,
            pinned_model_version,
            requested_at: env.ledger().timestamp(),
            status: RequestStatus::Pending,
        };

        let key = (REQUEST_KEY, counter);
        {
            let ttl_key = &key;
            env.storage().persistent().set(ttl_key, &request);
            common::ttl::extend_persistent(&env, ttl_key);
        }
        env.events().publish(
            (EVT_REQUEST_SUBMITTED, counter, provider_id),
            request.clone(),
        );

        Ok(counter)
    }

    fn require_initialized(env: &Env) -> Result<(), AiIntegrationError> {
        if env.storage().instance().has(&INITIALIZED) {
            return Ok(());
        }
        Err(AiIntegrationError::NotInitialized)
    }

    fn require_admin(env: &Env, caller: &Address) -> Result<(), AiIntegrationError> {
        caller.require_auth();
        let admin: Address = env
            .storage()
            .instance()
            .get(&ADMIN)
            .ok_or(AiIntegrationError::NotInitialized)?;

        if caller != &admin {
            return Err(AiIntegrationError::Unauthorized);
        }

        Ok(())
    }

    fn ensure_provider_active(env: &Env, provider_id: u32) -> Result<(), AiIntegrationError> {
        let key = (PROVIDER_KEY, provider_id);
        let provider: AiProvider = env
            .storage()
            .persistent()
            .get(&key)
            .ok_or(AiIntegrationError::ProviderNotFound)?;

        if provider.status != ProviderStatus::Active {
            return Err(AiIntegrationError::ProviderInactive);
        }

        Ok(())
    }

    fn validate_non_empty(value: &String) -> Result<(), AiIntegrationError> {
        if value.is_empty() {
            return Err(AiIntegrationError::InvalidInput);
        }

        Ok(())
    }
}
