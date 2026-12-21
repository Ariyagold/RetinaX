//! FHIR R4 AllergyIntolerance mapping tests (issue #609).
//!
//! Valid fixtures cover a confirmed drug allergy (eye drops), a contrast-dye
//! allergy with reactions, and an entered-in-error record. Invalid fixtures
//! cover each R4 required field and invariant, unsupported terminology, and
//! attempts to store free text.

#![allow(clippy::unwrap_used)]

use fhir::types::{
    AllergyClinicalStatus, AllergyIntolerance, AllergyIntoleranceCategory,
    AllergyIntoleranceCriticality, AllergyIntoleranceType, AllergyReaction,
    AllergyReactionSeverity, AllergyVerificationStatus, FhirError,
};
use fhir::validation::{
    validate_allergy_intolerance_r4, MAX_ALLERGY_REACTIONS, RXNORM_SYSTEM, SNOMED_SYSTEM,
};
use fhir::{FhirContract, FhirContractClient};
use soroban_sdk::{testutils::Address as _, vec, Address, BytesN, Env, String, Vec};

fn setup() -> (Env, FhirContractClient<'static>) {
    let env = Env::default();
    env.mock_all_auths();
    let contract_id = env.register(FhirContract, ());
    let client = FhirContractClient::new(&env, &contract_id);
    client.initialize(&Address::generate(&env));
    (env, client)
}

fn reaction(env: &Env, code: &str, severity: AllergyReactionSeverity) -> AllergyReaction {
    AllergyReaction {
        manifestation_system: String::from_str(env, SNOMED_SYSTEM),
        manifestation_code: String::from_str(env, code),
        severity,
    }
}

/// Confirmed medication allergy to atropine eye drops (RxNorm 1223).
fn eye_drop_allergy(env: &Env) -> AllergyIntolerance {
    AllergyIntolerance {
        id: String::from_str(env, "allergy-atropine-1"),
        clinical_status: AllergyClinicalStatus::Active,
        verification_status: AllergyVerificationStatus::Confirmed,
        allergy_type: AllergyIntoleranceType::Allergy,
        categories: vec![env, AllergyIntoleranceCategory::Medication],
        criticality: AllergyIntoleranceCriticality::Low,
        code_system: String::from_str(env, RXNORM_SYSTEM),
        code_value: String::from_str(env, "1223"),
        patient_id: String::from_str(env, "pt-7f3a9c"),
        recorded_date: 1_700_000_000,
        // Contact dermatitis of eyelid region.
        reactions: vec![
            env,
            reaction(env, "418290006", AllergyReactionSeverity::Mild),
        ],
        note_hash: None,
    }
}

/// High-criticality allergy to contrast media (SNOMED 385420005).
fn contrast_dye_allergy(env: &Env) -> AllergyIntolerance {
    AllergyIntolerance {
        id: String::from_str(env, "allergy-contrast-1"),
        clinical_status: AllergyClinicalStatus::Active,
        verification_status: AllergyVerificationStatus::Confirmed,
        allergy_type: AllergyIntoleranceType::Allergy,
        categories: vec![
            env,
            AllergyIntoleranceCategory::Medication,
            AllergyIntoleranceCategory::Biologic,
        ],
        criticality: AllergyIntoleranceCriticality::High,
        code_system: String::from_str(env, SNOMED_SYSTEM),
        code_value: String::from_str(env, "385420005"),
        patient_id: String::from_str(env, "pt-7f3a9c"),
        recorded_date: 1_700_000_000,
        reactions: vec![
            env,
            reaction(env, "39579001", AllergyReactionSeverity::Severe),
            reaction(env, "271807003", AllergyReactionSeverity::Unspecified),
        ],
        note_hash: Some(BytesN::from_array(env, &[0xab; 32])),
    }
}

// ── Valid fixtures ───────────────────────────────────────────────────────────

#[test]
fn valid_eye_drop_allergy() {
    let (env, client) = setup();
    let allergy = eye_drop_allergy(&env);
    assert_eq!(validate_allergy_intolerance_r4(&allergy), Ok(()));
    client.validate_allergy_intolerance(&allergy);
}

#[test]
fn valid_contrast_dye_allergy() {
    let (env, client) = setup();
    client.validate_allergy_intolerance(&contrast_dye_allergy(&env));
}

#[test]
fn valid_with_only_required_fields() {
    let env = Env::default();
    let mut allergy = eye_drop_allergy(&env);
    allergy.verification_status = AllergyVerificationStatus::Unspecified;
    allergy.allergy_type = AllergyIntoleranceType::Unspecified;
    allergy.categories = Vec::new(&env);
    allergy.criticality = AllergyIntoleranceCriticality::Unspecified;
    allergy.recorded_date = 0;
    allergy.reactions = Vec::new(&env);
    assert_eq!(validate_allergy_intolerance_r4(&allergy), Ok(()));
}

#[test]
fn valid_every_clinical_status() {
    let env = Env::default();
    for status in [
        AllergyClinicalStatus::Active,
        AllergyClinicalStatus::Inactive,
        AllergyClinicalStatus::Resolved,
    ] {
        let mut allergy = eye_drop_allergy(&env);
        allergy.clinical_status = status;
        assert_eq!(validate_allergy_intolerance_r4(&allergy), Ok(()));
    }
}

#[test]
fn valid_every_verification_status_except_entered_in_error_with_clinical_status() {
    let env = Env::default();
    for status in [
        AllergyVerificationStatus::Unconfirmed,
        AllergyVerificationStatus::Confirmed,
        AllergyVerificationStatus::Refuted,
    ] {
        let mut allergy = eye_drop_allergy(&env);
        allergy.verification_status = status;
        assert_eq!(validate_allergy_intolerance_r4(&allergy), Ok(()));
    }
}

#[test]
fn valid_entered_in_error_without_clinical_status() {
    let env = Env::default();
    let mut allergy = eye_drop_allergy(&env);
    allergy.verification_status = AllergyVerificationStatus::EnteredInError;
    allergy.clinical_status = AllergyClinicalStatus::Unspecified;
    assert_eq!(validate_allergy_intolerance_r4(&allergy), Ok(()));
}

// ── Invalid fixtures: required fields and invariants ─────────────────────────

#[test]
fn invalid_missing_patient() {
    let (env, client) = setup();
    let mut allergy = eye_drop_allergy(&env);
    allergy.patient_id = String::from_str(&env, "");
    assert_eq!(
        client.try_validate_allergy_intolerance(&allergy),
        Err(Ok(FhirError::InvalidRecordData))
    );
}

#[test]
fn invalid_patient_name_instead_of_opaque_id() {
    let env = Env::default();
    let mut allergy = eye_drop_allergy(&env);
    allergy.patient_id = String::from_str(&env, "Jane Doe");
    assert_eq!(
        validate_allergy_intolerance_r4(&allergy),
        Err(FhirError::InvalidRecordData)
    );
}

#[test]
fn invalid_bad_id() {
    let env = Env::default();
    let mut allergy = eye_drop_allergy(&env);
    allergy.id = String::from_str(&env, "");
    assert_eq!(
        validate_allergy_intolerance_r4(&allergy),
        Err(FhirError::InvalidRecordData)
    );
}

#[test]
fn invalid_ait1_missing_clinical_status() {
    let env = Env::default();
    let mut allergy = eye_drop_allergy(&env);
    allergy.clinical_status = AllergyClinicalStatus::Unspecified;
    assert_eq!(
        validate_allergy_intolerance_r4(&allergy),
        Err(FhirError::InvalidRecordData)
    );
}

#[test]
fn invalid_ait2_clinical_status_on_entered_in_error() {
    let env = Env::default();
    let mut allergy = eye_drop_allergy(&env);
    allergy.verification_status = AllergyVerificationStatus::EnteredInError;
    assert_eq!(
        validate_allergy_intolerance_r4(&allergy),
        Err(FhirError::InvalidRecordData)
    );
}

#[test]
fn invalid_missing_code() {
    let env = Env::default();
    let mut allergy = eye_drop_allergy(&env);
    allergy.code_value = String::from_str(&env, "");
    assert_eq!(
        validate_allergy_intolerance_r4(&allergy),
        Err(FhirError::InvalidRecordData)
    );
}

// ── Invalid fixtures: terminology and free text ──────────────────────────────

#[test]
fn invalid_unsupported_substance_system() {
    let env = Env::default();
    let mut allergy = eye_drop_allergy(&env);
    allergy.code_system = String::from_str(&env, "http://loinc.org");
    assert_eq!(
        validate_allergy_intolerance_r4(&allergy),
        Err(FhirError::InvalidPayload)
    );
}

#[test]
fn invalid_free_text_substance() {
    let env = Env::default();
    let mut allergy = eye_drop_allergy(&env);
    allergy.code_value = String::from_str(&env, "atropine drops, reacted at Dr Smith clinic");
    assert_eq!(
        validate_allergy_intolerance_r4(&allergy),
        Err(FhirError::InvalidPayload)
    );
}

#[test]
fn invalid_duplicate_category() {
    let env = Env::default();
    let mut allergy = eye_drop_allergy(&env);
    allergy.categories = vec![
        &env,
        AllergyIntoleranceCategory::Medication,
        AllergyIntoleranceCategory::Medication,
    ];
    assert_eq!(
        validate_allergy_intolerance_r4(&allergy),
        Err(FhirError::InvalidPayload)
    );
}

#[test]
fn invalid_reaction_manifestation_system() {
    let env = Env::default();
    let mut allergy = eye_drop_allergy(&env);
    allergy.reactions = vec![
        &env,
        AllergyReaction {
            manifestation_system: String::from_str(&env, RXNORM_SYSTEM),
            manifestation_code: String::from_str(&env, "39579001"),
            severity: AllergyReactionSeverity::Unspecified,
        },
    ];
    assert_eq!(
        validate_allergy_intolerance_r4(&allergy),
        Err(FhirError::InvalidPayload)
    );
}

#[test]
fn invalid_free_text_reaction() {
    let env = Env::default();
    let mut allergy = eye_drop_allergy(&env);
    allergy.reactions = vec![
        &env,
        reaction(
            &env,
            "swollen eyes after exam",
            AllergyReactionSeverity::Unspecified,
        ),
    ];
    assert_eq!(
        validate_allergy_intolerance_r4(&allergy),
        Err(FhirError::InvalidPayload)
    );
}

#[test]
fn invalid_too_many_reactions() {
    let env = Env::default();
    let mut allergy = eye_drop_allergy(&env);
    let mut reactions = Vec::new(&env);
    for _ in 0..=MAX_ALLERGY_REACTIONS {
        reactions.push_back(reaction(
            &env,
            "39579001",
            AllergyReactionSeverity::Unspecified,
        ));
    }
    allergy.reactions = reactions;
    assert_eq!(
        validate_allergy_intolerance_r4(&allergy),
        Err(FhirError::InvalidPayload)
    );
}
