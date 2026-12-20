#![no_std]
#![allow(clippy::too_many_arguments)]

pub mod events;
pub mod types;

#[cfg(test)]
mod test;

#[cfg(test)]
mod retry_tests {
    use super::*;
    use soroban_sdk::testutils::{Address as _, Ledger};

    #[test]
    fn claims_only_due_exchanges_and_caps_attempts() {
        let env = Env::default();
        env.mock_all_auths();
        let admin = Address::generate(&env);
        let contract = env.register(EmrBridgeContract, ());
        let client = EmrBridgeContractClient::new(&env, &contract);
        client.initialize(&admin);
        let id = String::from_str(&env, "exchange");
        env.as_contract(&contract, || {
            env.storage().persistent().set(
                &(symbol_short!("EXCHANGE"), id.clone()),
                &DataExchangeRecord {
                    exchange_id: id.clone(),
                    provider_id: id.clone(),
                    patient_id: id.clone(),
                    direction: ExchangeDirection::Export,
                    data_format: DataFormat::FhirR4,
                    resource_type: id.clone(),
                    record_hash: id.clone(),
                    timestamp: 0,
                    status: SyncStatus::Pending,
                },
            );
        });
        let mut now = 0;
        for attempt in 0..MAX_ATTEMPTS {
            client.update_exchange_status(&admin, &id, &SyncStatus::Failed);
            assert!(client.process_retries(&admin, &1).is_empty());
            now += retry_delay(attempt);
            env.ledger().with_mut(|ledger| ledger.timestamp = now);
            assert_eq!(client.process_retries(&admin, &1).get(0), Some(id.clone()));
            assert!(client.process_retries(&admin, &1).is_empty());
        }
        client.update_exchange_status(&admin, &id, &SyncStatus::Failed);
        env.ledger()
            .with_mut(|ledger| ledger.timestamp = now + 3600);
        assert!(client.process_retries(&admin, &1).is_empty());
    }
}

use soroban_sdk::{contract, contractimpl, symbol_short, Address, Env, String, Symbol, Vec};
use types::{
    DataExchangeRecord, DataFormat, EmrProvider, EmrSystem, ExchangeDirection, FieldMapping,
    ProviderStatus, RetryRecord, SyncStatus, SyncVerification,
};

/// Storage keys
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

const ADMIN: Symbol = symbol_short!("ADMIN");
const INITIALIZED: Symbol = symbol_short!("INIT");
const RETRIES: Symbol = symbol_short!("RETRIES");
const RETRY: Symbol = symbol_short!("RETRY");
const MAX_QUEUE: u32 = 64;
const MAX_ATTEMPTS: u32 = 5;

fn retry_delay(attempts: u32) -> u64 {
    60 * (1u64 << attempts.min(MAX_ATTEMPTS - 1))
}

/// TTL constants for persistent storage (in ledgers)
const TTL_THRESHOLD: u32 = 17_280; // ~1 day
const TTL_EXTEND_TO: u32 = 518_400; // ~30 days

#[soroban_sdk::contracterror]
#[derive(Copy, Clone, Debug, Eq, PartialEq)]
#[repr(u32)]
pub enum EmrBridgeError {
    NotInitialized = 1,
    AlreadyInitialized = 2,
    Unauthorized = 3,
    ProviderNotFound = 4,
    ProviderAlreadyExists = 5,
    ProviderNotActive = 6,
    InvalidMapping = 7,
    ExchangeNotFound = 8,
    ExchangeAlreadyExists = 9,
    SyncFailed = 10,
    InvalidDataFormat = 11,
    MappingAlreadyExists = 12,
    VerificationNotFound = 13,
    VerificationAlreadyExists = 14,
    InvalidSyncState = 15,
    RetryQueueFull = 16,
}

#[contract]
pub struct EmrBridgeContract;

#[contractimpl]
impl EmrBridgeContract {
    // ── Initialization ───────────────────────────────────────────────────────

    /// Initialize the EMR bridge contract with an administrator
    pub fn initialize(env: Env, admin: Address) -> Result<(), EmrBridgeError> {
        if env.storage().instance().has(&INITIALIZED) {
            return Err(EmrBridgeError::AlreadyInitialized);
        }

        admin.require_auth();

        env.storage().instance().set(&ADMIN, &admin);
        env.storage().instance().set(&INITIALIZED, &true);
        env.storage()
            .instance()
            .extend_ttl(TTL_THRESHOLD, TTL_EXTEND_TO);

        events::publish_initialized(&env, admin);

        Ok(())
    }

    /// Get the admin address
    pub fn get_admin(env: Env) -> Result<Address, EmrBridgeError> {
        env.storage()
            .instance()
            .get(&ADMIN)
            .ok_or(EmrBridgeError::NotInitialized)
    }

    // ── Provider Onboarding ──────────────────────────────────────────────────

    /// Register a new EMR provider
    pub fn register_provider(
        env: Env,
        caller: Address,
        provider_id: String,
        name: String,
        emr_system: EmrSystem,
        endpoint_url: String,
        data_format: DataFormat,
    ) -> Result<EmrProvider, EmrBridgeError> {
        caller.require_auth();
        Self::require_admin(&env, &caller)?;

        let provider_key = (symbol_short!("PROVIDER"), provider_id.clone());
        if env.storage().persistent().has(&provider_key) {
            return Err(EmrBridgeError::ProviderAlreadyExists);
        }

        let provider = EmrProvider {
            provider_id: provider_id.clone(),
            name,
            emr_system,
            endpoint_url,
            data_format,
            status: ProviderStatus::Pending,
            registered_by: caller.clone(),
            registered_at: env.ledger().timestamp(),
        };

        env.storage().persistent().set(&provider_key, &provider);
        env.storage()
            .persistent()
            .extend_ttl(&provider_key, TTL_THRESHOLD, TTL_EXTEND_TO);

        // Track provider in the list
        let list_key = symbol_short!("PRV_LIST");
        let mut providers: Vec<String> = env
            .storage()
            .persistent()
            .get(&list_key)
            .unwrap_or(Vec::new(&env));
        providers.push_back(provider_id.clone());
        env.storage().persistent().set(&list_key, &providers);
        env.storage()
            .persistent()
            .extend_ttl(&list_key, TTL_THRESHOLD, TTL_EXTEND_TO);

        events::publish_provider_registered(&env, provider_id, caller);

        Ok(provider)
    }

    /// Activate a pending EMR provider
    pub fn activate_provider(
        env: Env,
        caller: Address,
        provider_id: String,
    ) -> Result<(), EmrBridgeError> {
        caller.require_auth();
        Self::require_admin(&env, &caller)?;

        let provider_key = (symbol_short!("PROVIDER"), provider_id.clone());
        let mut provider: EmrProvider = env
            .storage()
            .persistent()
            .get(&provider_key)
            .ok_or(EmrBridgeError::ProviderNotFound)?;

        if provider.status == ProviderStatus::Active {
            return Ok(());
        }

        provider.status = ProviderStatus::Active;
        env.storage().persistent().set(&provider_key, &provider);
        env.storage()
            .persistent()
            .extend_ttl(&provider_key, TTL_THRESHOLD, TTL_EXTEND_TO);

        events::publish_provider_status_changed(&env, provider_id, 1); // Active

        Ok(())
    }

    /// Suspend an EMR provider
    pub fn suspend_provider(
        env: Env,
        caller: Address,
        provider_id: String,
    ) -> Result<(), EmrBridgeError> {
        caller.require_auth();
        Self::require_admin(&env, &caller)?;

        let provider_key = (symbol_short!("PROVIDER"), provider_id.clone());
        let mut provider: EmrProvider = env
            .storage()
            .persistent()
            .get(&provider_key)
            .ok_or(EmrBridgeError::ProviderNotFound)?;

        if provider.status == ProviderStatus::Suspended {
            return Ok(());
        }

        provider.status = ProviderStatus::Suspended;
        env.storage().persistent().set(&provider_key, &provider);
        env.storage()
            .persistent()
            .extend_ttl(&provider_key, TTL_THRESHOLD, TTL_EXTEND_TO);

        events::publish_provider_status_changed(&env, provider_id, 2); // Suspended

        Ok(())
    }

    /// Get provider details
    pub fn get_provider(env: Env, provider_id: String) -> Result<EmrProvider, EmrBridgeError> {
        let provider_key = (symbol_short!("PROVIDER"), provider_id);
        let provider: EmrProvider = env
            .storage()
            .persistent()
            .get(&provider_key)
            .ok_or(EmrBridgeError::ProviderNotFound)?;
        env.storage()
            .persistent()
            .extend_ttl(&provider_key, TTL_THRESHOLD, TTL_EXTEND_TO);
        Ok(provider)
    }

    /// One page of registered provider IDs, at most `MAX_PAGE_SIZE` per call.
    pub fn list_providers_page(env: Env, start: u32, limit: u32) -> Vec<String> {
        let providers = Self::list_providers(env.clone());
        match page_bounds(providers.len(), start, limit) {
            Some((a, b)) => providers.slice(a..b),
            None => Vec::new(&env),
        }
    }

    /// List all registered provider IDs. Unbounded: prefer `list_providers_page`.
    pub fn list_providers(env: Env) -> Vec<String> {
        let list_key = symbol_short!("PRV_LIST");
        let providers: Vec<String> = env
            .storage()
            .persistent()
            .get(&list_key)
            .unwrap_or(Vec::new(&env));
        if !providers.is_empty() {
            env.storage()
                .persistent()
                .extend_ttl(&list_key, TTL_THRESHOLD, TTL_EXTEND_TO);
        }
        providers
    }

    // ── Data Exchange Protocols ──────────────────────────────────────────────

    /// Record a data exchange (import or export) with an EMR system
    pub fn record_data_exchange(
        env: Env,
        caller: Address,
        exchange_id: String,
        provider_id: String,
        patient_id: String,
        direction: ExchangeDirection,
        data_format: DataFormat,
        resource_type: String,
        record_hash: String,
    ) -> Result<DataExchangeRecord, EmrBridgeError> {
        caller.require_auth();
        Self::require_admin(&env, &caller)?;

        // Verify provider exists and is active
        Self::require_active_provider(&env, &provider_id)?;

        let exchange_key = (symbol_short!("EXCHANGE"), exchange_id.clone());
        if env.storage().persistent().has(&exchange_key) {
            return Err(EmrBridgeError::ExchangeAlreadyExists);
        }

        let record = DataExchangeRecord {
            exchange_id: exchange_id.clone(),
            provider_id: provider_id.clone(),
            patient_id: patient_id.clone(),
            direction,
            data_format,
            resource_type,
            record_hash,
            timestamp: env.ledger().timestamp(),
            status: SyncStatus::Pending,
        };

        env.storage().persistent().set(&exchange_key, &record);
        env.storage()
            .persistent()
            .extend_ttl(&exchange_key, TTL_THRESHOLD, TTL_EXTEND_TO);

        // Track exchanges per patient
        let patient_ex_key = (symbol_short!("PAT_EX"), patient_id.clone());
        let mut patient_exchanges: Vec<String> = env
            .storage()
            .persistent()
            .get(&patient_ex_key)
            .unwrap_or(Vec::new(&env));
        patient_exchanges.push_back(exchange_id.clone());
        env.storage()
            .persistent()
            .set(&patient_ex_key, &patient_exchanges);
        env.storage()
            .persistent()
            .extend_ttl(&patient_ex_key, TTL_THRESHOLD, TTL_EXTEND_TO);

        events::publish_data_exchanged(&env, exchange_id, provider_id);

        Ok(record)
    }

    /// Update the status of a data exchange
    pub fn update_exchange_status(
        env: Env,
        caller: Address,
        exchange_id: String,
        new_status: SyncStatus,
    ) -> Result<(), EmrBridgeError> {
        caller.require_auth();
        Self::require_admin(&env, &caller)?;

        let exchange_key = (symbol_short!("EXCHANGE"), exchange_id.clone());
        let mut record: DataExchangeRecord = env
            .storage()
            .persistent()
            .get(&exchange_key)
            .ok_or(EmrBridgeError::ExchangeNotFound)?;

        if new_status == SyncStatus::Failed {
            let storage = env.storage().persistent();
            let key = (RETRY, exchange_id.clone());
            let mut retry: RetryRecord = storage.get(&key).unwrap_or(RetryRecord {
                attempts: 0,
                due_at: 0,
            });
            let mut queue: Vec<String> = storage.get(&RETRIES).unwrap_or(Vec::new(&env));
            if retry.attempts < MAX_ATTEMPTS && !queue.contains(&exchange_id) {
                if queue.len() >= MAX_QUEUE {
                    return Err(EmrBridgeError::RetryQueueFull);
                }
                retry.due_at = env
                    .ledger()
                    .timestamp()
                    .saturating_add(retry_delay(retry.attempts));
                queue.push_back(exchange_id.clone());
                storage.set(&key, &retry);
                storage.extend_ttl(&key, TTL_THRESHOLD, TTL_EXTEND_TO);
                storage.set(&RETRIES, &queue);
                storage.extend_ttl(&RETRIES, TTL_THRESHOLD, TTL_EXTEND_TO);
            }
        }
        record.status = new_status;
        env.storage().persistent().set(&exchange_key, &record);
        env.storage()
            .persistent()
            .extend_ttl(&exchange_key, TTL_THRESHOLD, TTL_EXTEND_TO);

        Ok(())
    }

    /// Claims due failed exchanges for an authenticated off-chain worker.
    pub fn process_retries(
        env: Env,
        caller: Address,
        limit: u32,
    ) -> Result<Vec<String>, EmrBridgeError> {
        caller.require_auth();
        Self::require_admin(&env, &caller)?;
        let storage = env.storage().persistent();
        let queue: Vec<String> = storage.get(&RETRIES).unwrap_or(Vec::new(&env));
        let now = env.ledger().timestamp();
        let mut remaining = Vec::new(&env);
        let mut claimed = Vec::new(&env);
        for id in queue.iter() {
            let retry_key = (RETRY, id.clone());
            let mut retry: RetryRecord = match storage.get(&retry_key) {
                Some(record) => record,
                None => continue,
            };
            let exchange_key = (symbol_short!("EXCHANGE"), id.clone());
            let mut exchange: DataExchangeRecord = match storage.get(&exchange_key) {
                Some(record) => record,
                None => continue,
            };
            if exchange.status != SyncStatus::Failed || retry.attempts >= MAX_ATTEMPTS {
                continue;
            }
            if retry.due_at > now || claimed.len() >= limit.min(MAX_QUEUE) {
                remaining.push_back(id);
                continue;
            }
            retry.attempts += 1;
            storage.set(&retry_key, &retry);
            storage.extend_ttl(&retry_key, TTL_THRESHOLD, TTL_EXTEND_TO);
            exchange.status = SyncStatus::InProgress;
            storage.set(&exchange_key, &exchange);
            storage.extend_ttl(&exchange_key, TTL_THRESHOLD, TTL_EXTEND_TO);
            claimed.push_back(id);
        }
        storage.set(&RETRIES, &remaining);
        storage.extend_ttl(&RETRIES, TTL_THRESHOLD, TTL_EXTEND_TO);
        Ok(claimed)
    }

    /// Get a data exchange record by ID
    pub fn get_exchange(
        env: Env,
        exchange_id: String,
    ) -> Result<DataExchangeRecord, EmrBridgeError> {
        let exchange_key = (symbol_short!("EXCHANGE"), exchange_id.clone());
        let record: DataExchangeRecord = env
            .storage()
            .persistent()
            .get(&exchange_key)
            .ok_or(EmrBridgeError::ExchangeNotFound)?;
        env.storage()
            .persistent()
            .extend_ttl(&exchange_key, TTL_THRESHOLD, TTL_EXTEND_TO);
        Ok(record)
    }

    /// One page of a patient's exchange IDs, at most `MAX_PAGE_SIZE` per call.
    pub fn get_patient_exchanges_page(
        env: Env,
        patient_id: String,
        start: u32,
        limit: u32,
    ) -> Vec<String> {
        let exchanges = Self::get_patient_exchanges(env.clone(), patient_id);
        match page_bounds(exchanges.len(), start, limit) {
            Some((a, b)) => exchanges.slice(a..b),
            None => Vec::new(&env),
        }
    }

    /// Get all exchange IDs for a patient. Unbounded: prefer `get_patient_exchanges_page`.
    pub fn get_patient_exchanges(env: Env, patient_id: String) -> Vec<String> {
        let patient_ex_key = (symbol_short!("PAT_EX"), patient_id);
        let exchanges: Vec<String> = env
            .storage()
            .persistent()
            .get(&patient_ex_key)
            .unwrap_or(Vec::new(&env));
        if !exchanges.is_empty() {
            env.storage()
                .persistent()
                .extend_ttl(&patient_ex_key, TTL_THRESHOLD, TTL_EXTEND_TO);
        }
        exchanges
    }

    // ── Data Mapping Utilities ───────────────────────────────────────────────

    /// Create a field mapping between EMR system fields and RetinaX internal fields
    pub fn create_field_mapping(
        env: Env,
        caller: Address,
        mapping_id: String,
        provider_id: String,
        source_field: String,
        target_field: String,
        transform_rule: String,
    ) -> Result<FieldMapping, EmrBridgeError> {
        caller.require_auth();
        Self::require_admin(&env, &caller)?;

        // Verify provider exists
        let provider_key = (symbol_short!("PROVIDER"), provider_id.clone());
        if !env.storage().persistent().has(&provider_key) {
            return Err(EmrBridgeError::ProviderNotFound);
        }

        if source_field.is_empty() || target_field.is_empty() {
            return Err(EmrBridgeError::InvalidMapping);
        }

        let mapping_key = (symbol_short!("MAPPING"), mapping_id.clone());
        if env.storage().persistent().has(&mapping_key) {
            return Err(EmrBridgeError::MappingAlreadyExists);
        }

        let mapping = FieldMapping {
            mapping_id: mapping_id.clone(),
            provider_id: provider_id.clone(),
            source_field,
            target_field,
            transform_rule,
        };

        env.storage().persistent().set(&mapping_key, &mapping);
        env.storage()
            .persistent()
            .extend_ttl(&mapping_key, TTL_THRESHOLD, TTL_EXTEND_TO);

        // Track mappings per provider
        let prv_map_key = (symbol_short!("PRV_MAP"), provider_id.clone());
        let mut provider_mappings: Vec<String> = env
            .storage()
            .persistent()
            .get(&prv_map_key)
            .unwrap_or(Vec::new(&env));
        provider_mappings.push_back(mapping_id.clone());
        env.storage()
            .persistent()
            .set(&prv_map_key, &provider_mappings);
        env.storage()
            .persistent()
            .extend_ttl(&prv_map_key, TTL_THRESHOLD, TTL_EXTEND_TO);

        events::publish_mapping_created(&env, mapping_id, provider_id);

        Ok(mapping)
    }

    /// Get a field mapping by ID
    pub fn get_field_mapping(env: Env, mapping_id: String) -> Result<FieldMapping, EmrBridgeError> {
        let mapping_key = (symbol_short!("MAPPING"), mapping_id);
        let mapping: FieldMapping = env
            .storage()
            .persistent()
            .get(&mapping_key)
            .ok_or(EmrBridgeError::InvalidMapping)?;
        env.storage()
            .persistent()
            .extend_ttl(&mapping_key, TTL_THRESHOLD, TTL_EXTEND_TO);
        Ok(mapping)
    }

    /// Get all mapping IDs for a provider
    pub fn get_provider_mappings(env: Env, provider_id: String) -> Vec<String> {
        let prv_map_key = (symbol_short!("PRV_MAP"), provider_id);
        let mappings: Vec<String> = env
            .storage()
            .persistent()
            .get(&prv_map_key)
            .unwrap_or(Vec::new(&env));
        if !mappings.is_empty() {
            env.storage()
                .persistent()
                .extend_ttl(&prv_map_key, TTL_THRESHOLD, TTL_EXTEND_TO);
        }
        mappings
    }

    // ── Sync Verification ────────────────────────────────────────────────────

    /// Verify data consistency between source and target after a sync operation
    pub fn verify_sync(
        env: Env,
        caller: Address,
        verification_id: String,
        exchange_id: String,
        source_hash: String,
        target_hash: String,
        discrepancies: Vec<String>,
    ) -> Result<SyncVerification, EmrBridgeError> {
        caller.require_auth();
        Self::require_admin(&env, &caller)?;

        // Verify the exchange exists
        let exchange_key = (symbol_short!("EXCHANGE"), exchange_id.clone());
        let exchange: DataExchangeRecord = env
            .storage()
            .persistent()
            .get(&exchange_key)
            .ok_or(EmrBridgeError::ExchangeNotFound)?;

        // Front-running / delayed-execution defense:
        // Only allow verification once an exchange has entered InProgress.
        // This prevents an attacker (or mis-ordered mempool execution) from
        // prematurely finalizing an exchange that hasn't actually synced yet.
        if exchange.status != SyncStatus::InProgress {
            return Err(EmrBridgeError::InvalidSyncState);
        }

        // Prevent duplicate verifications
        let verify_key = (symbol_short!("VERIFY"), verification_id.clone());
        if env.storage().persistent().has(&verify_key) {
            return Err(EmrBridgeError::VerificationAlreadyExists);
        }

        let is_consistent = source_hash == target_hash && discrepancies.is_empty();

        let verification = SyncVerification {
            verification_id: verification_id.clone(),
            exchange_id: exchange_id.clone(),
            source_hash,
            target_hash,
            is_consistent,
            verified_at: env.ledger().timestamp(),
            discrepancies,
        };

        env.storage().persistent().set(&verify_key, &verification);
        env.storage()
            .persistent()
            .extend_ttl(&verify_key, TTL_THRESHOLD, TTL_EXTEND_TO);

        // Update exchange status based on verification
        let mut record: DataExchangeRecord = exchange;
        record.status = if is_consistent {
            SyncStatus::Completed
        } else {
            SyncStatus::PartialSuccess
        };
        env.storage().persistent().set(&exchange_key, &record);
        env.storage()
            .persistent()
            .extend_ttl(&exchange_key, TTL_THRESHOLD, TTL_EXTEND_TO);

        events::publish_sync_verified(&env, verification_id, is_consistent);

        Ok(verification)
    }

    /// Get a sync verification record
    pub fn get_verification(
        env: Env,
        verification_id: String,
    ) -> Result<SyncVerification, EmrBridgeError> {
        let verify_key = (symbol_short!("VERIFY"), verification_id);
        let verification: SyncVerification = env
            .storage()
            .persistent()
            .get(&verify_key)
            .ok_or(EmrBridgeError::VerificationNotFound)?;
        env.storage()
            .persistent()
            .extend_ttl(&verify_key, TTL_THRESHOLD, TTL_EXTEND_TO);
        Ok(verification)
    }

    // ── Internal Helpers ─────────────────────────────────────────────────────

    fn require_admin(env: &Env, caller: &Address) -> Result<(), EmrBridgeError> {
        let admin: Address = env
            .storage()
            .instance()
            .get(&ADMIN)
            .ok_or(EmrBridgeError::NotInitialized)?;
        if *caller != admin {
            return Err(EmrBridgeError::Unauthorized);
        }
        env.storage()
            .instance()
            .extend_ttl(TTL_THRESHOLD, TTL_EXTEND_TO);
        Ok(())
    }

    fn require_active_provider(env: &Env, provider_id: &String) -> Result<(), EmrBridgeError> {
        let provider_key = (symbol_short!("PROVIDER"), provider_id.clone());
        let provider: EmrProvider = env
            .storage()
            .persistent()
            .get(&provider_key)
            .ok_or(EmrBridgeError::ProviderNotFound)?;
        if provider.status != ProviderStatus::Active {
            return Err(EmrBridgeError::ProviderNotActive);
        }
        Ok(())
    }
}
