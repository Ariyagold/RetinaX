use crate::circuit_breaker::{self, PauseScope};
use crate::errors::ContractError;
use crate::events;
use crate::provider;
use crate::rbac::{self, Permission};
use crate::validation;
use soroban_sdk::{contracttype, symbol_short, Address, Env, String, Symbol, Vec};

// ── Storage keys ──────────────────────────────────────────────
pub const EMRG_CTR: Symbol = symbol_short!("EMRG_CTR");
const EMRG_ACCESS: Symbol = symbol_short!("EMRG_ACC");
const EMRG_AUDIT: Symbol = symbol_short!("EMRG_AUD");
const EMRG_PATIENT: Symbol = symbol_short!("EMRG_PAT");
/// Longest single-provider grant, in seconds. `0` (the default) disables the rule.
const EMRG_THR: Symbol = symbol_short!("EMRG_THR");

const TTL_THRESHOLD: u32 = 5184000;
const TTL_EXTEND_TO: u32 = 10368000;

/// Extends the time-to-live (TTL) for emergency access storage keys.
fn extend_ttl_emergency_key(env: &Env, key: &(Symbol, u64)) {
    env.storage()
        .persistent()
        .extend_ttl(key, TTL_THRESHOLD, TTL_EXTEND_TO);
}

/// Extends the time-to-live (TTL) for emergency access by patient keys.
fn extend_ttl_emergency_patient_key(env: &Env, key: &(Symbol, Address)) {
    env.storage()
        .persistent()
        .extend_ttl(key, TTL_THRESHOLD, TTL_EXTEND_TO);
}

// ── Types ─────────────────────────────────────────────────────

/// Conditions that justify emergency access
#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum EmergencyCondition {
    LifeThreatening,
    Unconscious,
    SurgicalEmergency,
    Masscasualties,
}

/// Status of an emergency access request
#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum EmergencyStatus {
    Active,
    Expired,
    Revoked,
    /// A grant longer than the approval threshold, waiting for a second provider.
    /// It gives no access until `approve_emergency_access`.
    PendingApproval,
}

/// An emergency access grant — always time-limited
#[contracttype]
#[derive(Clone, Debug)]
pub struct EmergencyAccess {
    pub id: u64,
    pub patient: Address,
    pub requester: Address,
    pub condition: EmergencyCondition,
    /// Free-text attestation signed off by the requester
    pub attestation: String,
    pub granted_at: u64,
    pub expires_at: u64,
    pub status: EmergencyStatus,
    pub notified_contacts: Vec<Address>,
}

/// Immutable audit entry — written once, never deleted
#[contracttype]
#[derive(Clone, Debug)]
pub struct EmergencyAuditEntry {
    pub access_id: u64,
    pub actor: Address,
    pub action: String, // e.g. "GRANTED", "REVOKED", "ACCESSED", "NOTIFIED", "EXPIRED"
    pub timestamp: u64,
}

/// One emergency access to a patient's data, with everything audited under it
#[contracttype]
#[derive(Clone, Debug)]
pub struct EmergencyAccessReport {
    pub access: EmergencyAccess,
    pub audit_trail: Vec<EmergencyAuditEntry>,
}

// ── Storage Functions ────────────────────────────────────────

/// Increments and returns the next emergency access ID
pub fn increment_emergency_counter(env: &Env) -> u64 {
    let current: u64 = env.storage().instance().get(&EMRG_CTR).unwrap_or(0);
    let next = current.saturating_add(1);
    env.storage().instance().set(&EMRG_CTR, &next);
    next
}

/// Stores an emergency access grant
pub fn set_emergency_access(env: &Env, access: &EmergencyAccess) {
    let key = (EMRG_ACCESS, access.id);
    env.storage().persistent().set(&key, access);
    extend_ttl_emergency_key(env, &key);

    // Also index by patient for full reporting (all statuses, beyond the last 100 grants)
    let patient_key = (EMRG_PATIENT, access.patient.clone());
    let mut access_ids = get_patient_access_ids(env, &access.patient);
    access_ids.push_back(access.id);
    env.storage().persistent().set(&patient_key, &access_ids);
    extend_ttl_emergency_patient_key(env, &patient_key);
}

/// IDs of every emergency access ever granted to a patient's data, oldest first
fn get_patient_access_ids(env: &Env, patient: &Address) -> Vec<u64> {
    env.storage()
        .persistent()
        .get(&(EMRG_PATIENT, patient.clone()))
        .unwrap_or(Vec::new(env))
}

/// Retrieves an emergency access grant by ID
pub fn get_emergency_access(env: &Env, access_id: u64) -> Option<EmergencyAccess> {
    let key = (EMRG_ACCESS, access_id);
    env.storage().persistent().get(&key)
}

/// Checks if emergency access is currently active for a patient-requester pair
pub fn has_active_emergency_access(
    env: &Env,
    patient: &Address,
    requester: &Address,
) -> Option<EmergencyAccess> {
    let now = env.ledger().timestamp();
    for access_id in get_patient_access_ids(env, patient).iter() {
        if let Some(access) = get_emergency_access(env, access_id) {
            if access.requester == *requester
                && access.status == EmergencyStatus::Active
                && access.expires_at > now
            {
                return Some(access);
            }
        }
    }
    None
}

/// Adds an audit entry for emergency access actions
pub fn add_audit_entry(env: &Env, entry: &EmergencyAuditEntry) {
    let key = (EMRG_AUDIT, entry.access_id);
    let mut audit_log: Vec<EmergencyAuditEntry> = env
        .storage()
        .persistent()
        .get(&key)
        .unwrap_or(Vec::new(env));

    audit_log.push_back(entry.clone());

    // Limit audit log to 1000 entries per access ID
    if audit_log.len() > 1000 {
        let mut new_log = Vec::new(env);
        for i in 1..audit_log.len() {
            if let Some(entry) = audit_log.get(i) {
                new_log.push_back(entry);
            }
        }
        audit_log = new_log;
    }

    env.storage().persistent().set(&key, &audit_log);
    extend_ttl_emergency_key(env, &key);
}

/// Retrieves audit entries for an emergency access ID
pub fn get_audit_entries(env: &Env, access_id: u64) -> Vec<EmergencyAuditEntry> {
    let key = (EMRG_AUDIT, access_id);
    env.storage()
        .persistent()
        .get(&key)
        .unwrap_or(Vec::new(env))
}

/// Gets all active emergency accesses for a patient
pub fn get_patient_emergency_accesses(env: &Env, patient: &Address) -> Vec<EmergencyAccess> {
    let mut accesses = Vec::new(env);
    for access_id in get_patient_access_ids(env, patient).iter() {
        if let Some(access) = get_emergency_access(env, access_id) {
            if access.status == EmergencyStatus::Active {
                accesses.push_back(access);
            }
        }
    }
    accesses
}

/// Builds a patient's break-glass report: every emergency access to their data, whatever its status
/// and whoever requested it, oldest first, each with its audit trail.
pub fn get_emergency_access_report(env: &Env, patient: &Address) -> Vec<EmergencyAccessReport> {
    let mut report = Vec::new(env);
    for access_id in get_patient_access_ids(env, patient).iter() {
        if let Some(access) = get_emergency_access(env, access_id) {
            report.push_back(EmergencyAccessReport {
                access,
                audit_trail: get_audit_entries(env, access_id),
            });
        }
    }
    report
}

// ── Second-provider approval for long grants (#615) ───────────

/// The longest grant, in seconds, a single provider can make alone. `0` means
/// the rule is off and every grant is immediately active.
pub fn get_approval_threshold(env: &Env) -> u64 {
    env.storage().instance().get(&EMRG_THR).unwrap_or(0)
}

/// Sets the single-provider threshold. Grants whose duration is above it stay
/// `PendingApproval` until a second provider approves. SystemAdmin only.
pub fn set_approval_threshold(
    env: &Env,
    caller: &Address,
    threshold_seconds: u64,
) -> Result<(), ContractError> {
    caller.require_auth();
    if !rbac::has_permission(env, caller, &Permission::SystemAdmin) {
        return Err(ContractError::Unauthorized);
    }
    env.storage().instance().set(&EMRG_THR, &threshold_seconds);
    Ok(())
}

/// A second provider approves a pending long grant. The approver must be a
/// verified provider (or SystemAdmin) other than the requester. The grant
/// becomes `Active` and its window starts at the approval time.
pub fn approve_emergency_access(
    env: &Env,
    approver: &Address,
    access_id: u64,
) -> Result<(), ContractError> {
    circuit_breaker::require_not_paused(env, &PauseScope::Global)?;
    approver.require_auth();

    if !provider::is_provider_verified(env, approver)
        && !rbac::has_permission(env, approver, &Permission::SystemAdmin)
    {
        return Err(ContractError::Unauthorized);
    }

    let key = (EMRG_ACCESS, access_id);
    let mut access = env
        .storage()
        .persistent()
        .get::<_, EmergencyAccess>(&key)
        .ok_or(ContractError::EmergencyAccessNotFound)?;

    if access.status != EmergencyStatus::PendingApproval {
        return Err(ContractError::InvalidInput);
    }
    if *approver == access.requester {
        return Err(ContractError::Unauthorized);
    }

    let now = env.ledger().timestamp();
    let duration = access.expires_at.saturating_sub(access.granted_at);
    access.status = EmergencyStatus::Active;
    access.granted_at = now;
    access.expires_at = now.saturating_add(duration);
    env.storage().persistent().set(&key, &access);
    extend_ttl_emergency_key(env, &key);

    add_audit_entry(
        env,
        &EmergencyAuditEntry {
            access_id,
            actor: approver.clone(),
            action: String::from_str(env, "APPROVED"),
            timestamp: now,
        },
    );

    events::publish_emergency_access_granted(
        env,
        access_id,
        access.patient.clone(),
        access.requester.clone(),
        access.condition.clone(),
        access.expires_at,
    );
    for contact in access.notified_contacts.iter() {
        events::publish_emergency_contact_notified(env, access_id, access.patient.clone(), contact);
    }

    Ok(())
}

// ── Business Logic & Event Emission Functions ─────────────────

/// Grants an emergency access request, validates requirements, logs audit entry, and emits events.
pub fn grant_emergency_access(
    env: &Env,
    requester: &Address,
    patient: &Address,
    condition: EmergencyCondition,
    attestation: String,
    duration_seconds: u64,
    notified_contacts: Vec<Address>,
) -> Result<u64, ContractError> {
    circuit_breaker::require_not_paused(env, &PauseScope::Global)?;
    requester.require_auth();

    // Verify requester is a registered/verified provider or a SystemAdmin
    if !provider::is_provider_verified(env, requester)
        && !rbac::has_permission(env, requester, &Permission::SystemAdmin)
    {
        return Err(ContractError::Unauthorized);
    }

    // Validate attestation and duration
    validation::validate_emergency_attestation(&attestation)?;
    validation::validate_emergency_duration(duration_seconds)?;

    let now = env.ledger().timestamp();
    let expires_at = now.saturating_add(duration_seconds);
    let access_id = increment_emergency_counter(env);

    // Long grants need a second provider; short ones never block care.
    let threshold = get_approval_threshold(env);
    let pending = threshold > 0 && duration_seconds > threshold;

    let access = EmergencyAccess {
        id: access_id,
        patient: patient.clone(),
        requester: requester.clone(),
        condition: condition.clone(),
        attestation: attestation.clone(),
        granted_at: now,
        expires_at,
        status: if pending {
            EmergencyStatus::PendingApproval
        } else {
            EmergencyStatus::Active
        },
        notified_contacts: notified_contacts.clone(),
    };

    set_emergency_access(env, &access);

    // Audit log entry
    let audit_entry = EmergencyAuditEntry {
        access_id,
        actor: requester.clone(),
        action: String::from_str(env, if pending { "PENDING" } else { "GRANTED" }),
        timestamp: now,
    };
    add_audit_entry(env, &audit_entry);

    // A pending grant gives no access yet: the grant event and contact
    // notifications are published when a second provider approves it.
    if pending {
        return Ok(access_id);
    }

    // Emit Soroban event for granted emergency access
    events::publish_emergency_access_granted(
        env,
        access_id,
        patient.clone(),
        requester.clone(),
        condition,
        expires_at,
    );

    // Emit Soroban events for notified contacts
    for i in 0..notified_contacts.len() {
        if let Some(contact) = notified_contacts.get(i) {
            events::publish_emergency_contact_notified(env, access_id, patient.clone(), contact);
        }
    }

    Ok(access_id)
}

/// Revokes an active emergency access grant, logs audit entry, and emits event.
pub fn revoke_emergency_access(
    env: &Env,
    revoker: &Address,
    access_id: u64,
) -> Result<(), ContractError> {
    circuit_breaker::require_not_paused(env, &PauseScope::Global)?;
    revoker.require_auth();

    let key = (EMRG_ACCESS, access_id);
    let mut access = env
        .storage()
        .persistent()
        .get::<_, EmergencyAccess>(&key)
        .ok_or(ContractError::EmergencyAccessNotFound)?;

    // Authorization: patient, requester, or SystemAdmin can revoke
    if *revoker != access.patient
        && *revoker != access.requester
        && !rbac::has_permission(env, revoker, &Permission::SystemAdmin)
    {
        return Err(ContractError::Unauthorized);
    }

    access.status = EmergencyStatus::Revoked;
    env.storage().persistent().set(&key, &access);
    extend_ttl_emergency_key(env, &key);

    let now = env.ledger().timestamp();
    let audit_entry = EmergencyAuditEntry {
        access_id,
        actor: revoker.clone(),
        action: String::from_str(env, "REVOKED"),
        timestamp: now,
    };
    add_audit_entry(env, &audit_entry);

    // Emit Soroban event for revoked emergency access
    events::publish_emergency_access_revoked(env, access_id, access.patient, revoker.clone());

    Ok(())
}

/// Expires emergency accesses that have passed their expiration time, emits expiration events.
pub fn expire_emergency_accesses(env: &Env) -> u32 {
    let mut expired_count = 0u32;
    let counter: u64 = env.storage().instance().get(&EMRG_CTR).unwrap_or(0);
    let start_id = if counter > 100 { counter - 100 } else { 1 };
    let current_time = env.ledger().timestamp();

    for id in start_id..=counter {
        let key = (EMRG_ACCESS, id);
        if let Some(mut access) = env.storage().persistent().get::<_, EmergencyAccess>(&key) {
            if access.status == EmergencyStatus::Active && access.expires_at <= current_time {
                access.status = EmergencyStatus::Expired;
                env.storage().persistent().set(&key, &access);
                extend_ttl_emergency_key(env, &key);

                let audit_entry = EmergencyAuditEntry {
                    access_id: id,
                    actor: access.patient.clone(),
                    action: String::from_str(env, "EXPIRED"),
                    timestamp: current_time,
                };
                add_audit_entry(env, &audit_entry);

                // Emit Soroban event for expired emergency access
                events::publish_emergency_access_expired(env, id, access.patient);

                expired_count += 1;
            }
        }
    }
    expired_count
}
