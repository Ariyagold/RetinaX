#![cfg(test)]

use crate::{
    audit::{
        add_audit_entry, create_audit_entry, get_audit_entry, get_patient_audit_log,
        get_user_audit_log, AccessAction, AccessResult, AuditEntry,
    },
    ContractError, VisionRecordsContract, VisionRecordsContractClient,
};
use soroban_sdk::{contracttype, symbol_short, testutils::Address as _, Address, Env, String};

/// The `AuditEntry` layout as stored before `patient` became optional.
#[contracttype]
#[derive(Clone)]
struct LegacyAuditEntry {
    id: u64,
    timestamp: u64,
    actor: Address,
    patient: Address,
    record_id: Option<u64>,
    action: AccessAction,
    result: AccessResult,
    reason: Option<String>,
    ip_address: Option<String>,
    user_agent: Option<String>,
}

fn setup() -> (Env, Address) {
    let env = Env::default();
    env.mock_all_auths();
    let contract_id = env.register(VisionRecordsContract, ());
    (env, contract_id)
}

#[test]
fn not_found_entry_names_no_patient() {
    let (env, contract_id) = setup();
    env.as_contract(&contract_id, || {
        let caller = Address::generate(&env);
        let entry = create_audit_entry(
            &env,
            caller.clone(),
            None,
            Some(404),
            AccessAction::Read,
            AccessResult::NotFound,
            Some(String::from_str(&env, "Record not found")),
        );
        add_audit_entry(&env, &entry);

        let stored = get_audit_entry(&env, entry.id).unwrap();
        assert_eq!(stored.patient, None);

        // The caller's trail still shows the attempt, but no patient trail does.
        assert_eq!(get_user_audit_log(&env, &caller).len(), 1);
        assert_eq!(get_patient_audit_log(&env, &caller).len(), 0);
    });
}

#[test]
fn known_patient_is_still_indexed() {
    let (env, contract_id) = setup();
    env.as_contract(&contract_id, || {
        let actor = Address::generate(&env);
        let patient = Address::generate(&env);
        let entry = create_audit_entry(
            &env,
            actor,
            patient.clone(),
            Some(1),
            AccessAction::Read,
            AccessResult::Success,
            None,
        );
        add_audit_entry(&env, &entry);

        assert_eq!(
            get_audit_entry(&env, entry.id).unwrap().patient,
            Some(patient.clone())
        );
        assert_eq!(get_patient_audit_log(&env, &patient).len(), 1);
    });
}

#[test]
fn entries_stored_before_the_change_still_decode() {
    let (env, contract_id) = setup();
    env.as_contract(&contract_id, || {
        let patient = Address::generate(&env);
        let legacy = LegacyAuditEntry {
            id: 7,
            timestamp: 1,
            actor: Address::generate(&env),
            patient: patient.clone(),
            record_id: Some(3),
            action: AccessAction::Write,
            result: AccessResult::Success,
            reason: None,
            ip_address: None,
            user_agent: None,
        };
        env.storage()
            .persistent()
            .set(&(symbol_short!("AUD_ENT"), 7u64), &legacy);

        let decoded: AuditEntry = get_audit_entry(&env, 7).unwrap();
        assert_eq!(decoded.patient, Some(patient));
        assert_eq!(decoded.record_id, Some(3));
    });
}

#[test]
fn get_record_on_unknown_id_returns_not_found() {
    let (env, contract_id) = setup();
    let client = VisionRecordsContractClient::new(&env, &contract_id);
    let caller = Address::generate(&env);
    let result = client.try_get_record(&caller, &999);
    assert!(matches!(result, Err(Ok(ContractError::RecordNotFound))));
}
