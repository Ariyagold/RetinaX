#![no_std]

use soroban_sdk::{
    contract, contractimpl, panic_with_error, symbol_short, Address, Bytes, Env, Map, String,
    Symbol, Vec,
};

pub mod types;
pub mod validation;
pub use types::FhirError;
use types::{
    AllergyIntolerance, DiagnosticReport, Gender, MedicationRequest, MinimalPatient, Observation,
    ObservationStatus, Patient,
};

use common::migration::{self, FieldTransform, Migration};

// Storage keys
const INITIALIZED: Symbol = symbol_short!("INIT");
const ADMIN: Symbol = symbol_short!("ADMIN");
const RESOURCES: Symbol = symbol_short!("RES");
const VERSIONS: Symbol = symbol_short!("VER");

#[contract]
pub struct FhirContract;

#[contractimpl]
impl FhirContract {
    /// Initializes the contract with an admin address.
    pub fn initialize(env: Env, admin: Address) {
        if env.storage().instance().has(&INITIALIZED) {
            panic_with_error!(env, FhirError::AlreadyInitialized);
        }
        env.storage().instance().set(&INITIALIZED, &true);
        env.storage().instance().set(&ADMIN, &admin);

        // Setup FHIR specific migrations
        setup_fhir_migrations(&env);
    }

    /// Registers a new FHIR resource.
    pub fn register_resource(env: Env, admin: Address, id: String, payload: Bytes) {
        admin.require_auth();
        let stored_admin: Address = env.storage().instance().get(&ADMIN).unwrap();
        if admin != stored_admin {
            panic_with_error!(env, FhirError::Unauthorized);
        }

        if id.is_empty() || payload.is_empty() {
            panic_with_error!(env, FhirError::InvalidPayload);
        }

        let key = (RESOURCES, id.clone());
        if env.storage().persistent().has(&key) {
            panic_with_error!(env, FhirError::RecordAlreadyExists);
        }

        let mut data = Map::new(&env);
        data.set(symbol_short!("payload"), payload);
        data.set(
            symbol_short!("updated"),
            Bytes::from_slice(&env, &env.ledger().timestamp().to_be_bytes()),
        );

        {
            let ttl_key = &key;
            env.storage().persistent().set(ttl_key, &data);
            common::ttl::extend_persistent(&env, ttl_key);
        }
        {
            let ttl_key = &(VERSIONS, id);
            env.storage().persistent().set(ttl_key, &1u32);
            common::ttl::extend_persistent(&env, ttl_key);
        }
    }

    /// Get a stored resource, automatically applying lazy migrations.
    pub fn get_resource(env: Env, id: String) -> Bytes {
        let key = (RESOURCES, id.clone());
        let mut data: Map<Symbol, Bytes> = env
            .storage()
            .persistent()
            .get(&key)
            .unwrap_or_else(|| panic_with_error!(env, FhirError::RecordNotFound));

        let version: u32 = env
            .storage()
            .persistent()
            .get(&(VERSIONS, id.clone()))
            .unwrap_or(1);

        // Lazy migration (forward to CURRENT_VERSION defined in common if not specified otherwise)
        let new_version = migration::lazy_read(&env, &mut data, version)
            .unwrap_or_else(|_| panic_with_error!(env, FhirError::MigrationFailed));

        if new_version != version {
            {
                let ttl_key = &key;
                env.storage().persistent().set(ttl_key, &data);
                common::ttl::extend_persistent(&env, ttl_key);
            }
            {
                let ttl_key = &(VERSIONS, id);
                env.storage().persistent().set(ttl_key, &new_version);
                common::ttl::extend_persistent(&env, ttl_key);
            }
        }

        data.get(symbol_short!("payload")).unwrap()
    }

    /// Manual migration for a specific resource.
    pub fn migrate_resource(env: Env, admin: Address, id: String, target_version: u32) {
        admin.require_auth();
        let stored_admin: Address = env.storage().instance().get(&ADMIN).unwrap();
        if admin != stored_admin {
            panic_with_error!(env, FhirError::Unauthorized);
        }

        let key = (RESOURCES, id.clone());
        let mut data: Map<Symbol, Bytes> = env
            .storage()
            .persistent()
            .get(&key)
            .unwrap_or_else(|| panic_with_error!(env, FhirError::RecordNotFound));

        let version: u32 = env
            .storage()
            .persistent()
            .get(&(VERSIONS, id.clone()))
            .unwrap_or(1);

        let reached = migration::migrate_forward(&env, &mut data, version, target_version)
            .unwrap_or_else(|_| panic_with_error!(env, FhirError::MigrationFailed));

        {
            let ttl_key = &key;
            env.storage().persistent().set(ttl_key, &data);
            common::ttl::extend_persistent(&env, ttl_key);
        }
        {
            let ttl_key = &(VERSIONS, id);
            env.storage().persistent().set(ttl_key, &reached);
            common::ttl::extend_persistent(&env, ttl_key);
        }
    }

    /// Update an existing FHIR resource.
    pub fn update_resource(env: Env, admin: Address, id: String, payload: Bytes) {
        admin.require_auth();
        let stored_admin: Address = env.storage().instance().get(&ADMIN).unwrap();
        if admin != stored_admin {
            panic_with_error!(env, FhirError::Unauthorized);
        }

        let key = (RESOURCES, id.clone());
        let mut data: Map<Symbol, Bytes> = env
            .storage()
            .persistent()
            .get(&key)
            .unwrap_or_else(|| panic_with_error!(env, FhirError::RecordNotFound));

        data.set(symbol_short!("payload"), payload);
        data.set(
            symbol_short!("updated"),
            Bytes::from_slice(&env, &env.ledger().timestamp().to_be_bytes()),
        );

        {
            let ttl_key = &key;
            env.storage().persistent().set(ttl_key, &data);
            common::ttl::extend_persistent(&env, ttl_key);
        }
    }

    /// Deletes a FHIR resource.
    pub fn delete_resource(env: Env, admin: Address, id: String) {
        admin.require_auth();
        let stored_admin: Address = env.storage().instance().get(&ADMIN).unwrap();
        if admin != stored_admin {
            panic_with_error!(env, FhirError::Unauthorized);
        }

        let key = (RESOURCES, id.clone());
        if !env.storage().persistent().has(&key) {
            panic_with_error!(env, FhirError::RecordNotFound);
        }
        env.storage().persistent().remove(&key);
        env.storage().persistent().remove(&(VERSIONS, id));
    }

    /// Projects only the pseudonymous identifier and active flag for FHIR exchange.
    pub fn map_minimal_patient(
        _env: Env,
        id: String,
        active: bool,
    ) -> Result<MinimalPatient, FhirError> {
        if !validation::valid_resource_id(&id) {
            return Err(FhirError::InvalidRecordData);
        }
        Ok(MinimalPatient { id, active })
    }

    /// Creates a FHIR Patient resource (metadata only).
    pub fn create_patient(
        _env: Env,
        id: String,
        identifier: String,
        name: String,
        gender: Gender,
        birth_date: u64,
    ) -> Patient {
        Patient {
            id,
            identifier,
            name,
            active: true,
            gender,
            birth_date,
        }
    }

    /// Validates a FHIR Patient resource.
    pub fn validate_patient(_env: Env, patient: Patient) -> bool {
        !patient.id.is_empty() && !patient.name.is_empty()
    }

    /// Validates and returns a metadata-only FHIR R4 DiagnosticReport projection.
    pub fn map_diagnostic_report(
        _env: Env,
        report: DiagnosticReport,
    ) -> Result<DiagnosticReport, FhirError> {
        if !validation::valid_resource_id(&report.id)
            || !validation::valid_resource_id(&report.subject_id)
            || report.code_system.is_empty()
            || report.code_value.is_empty()
            || report.effective_datetime == 0
            || report.result_ids.len() > 100
            || !report
                .result_ids
                .iter()
                .all(|id| validation::valid_resource_id(&id))
        {
            return Err(FhirError::InvalidRecordData);
        }
        Ok(report)
    }

    /// Creates a FHIR Observation resource (metadata only).
    pub fn create_observation(
        _env: Env,
        id: String,
        status: ObservationStatus,
        code_system: String,
        code_value: String,
        subject_id: String,
        value: String,
        effective_datetime: u64,
    ) -> Observation {
        Observation {
            id,
            status,
            code_system,
            code_value,
            subject_id,
            value,
            effective_datetime,
        }
    }

    /// Validates a FHIR Observation resource.
    pub fn validate_observation(_env: Env, observation: Observation) -> bool {
        !observation.id.is_empty()
            && !observation.code_system.is_empty()
            && !observation.subject_id.is_empty()
    }

    /// Validates an Observation against FHIR R4 required-field rules:
    /// `status`, `code`, `subject`, and `effective[x]` must be present, and
    /// the coding system must reference LOINC or SNOMED CT.
    ///
    /// # Errors
    /// * `InvalidRecordData` – a required field (`code`, `subject`,
    ///   `effective[x]`) is missing.
    /// * `InvalidPayload`    – the coding system is not LOINC/SNOMED.
    pub fn validate_observation_r4(_env: Env, observation: Observation) -> Result<(), FhirError> {
        validation::validate_observation_r4(&observation)
    }

    /// Validates an eye-examination Observation: full R4 validation plus a
    /// check that the coding references one of the optometry codes used to
    /// represent `EyeExamination` data (LOINC eye/VA/IOP codes or SNOMED
    /// visual-acuity codes).
    ///
    /// # Errors
    /// * `InvalidRecordData` – a required R4 field is missing.
    /// * `InvalidPayload`    – coding system or code value is not an
    ///   eye-examination code.
    pub fn validate_eye_exam_observation(
        _env: Env,
        observation: Observation,
    ) -> Result<(), FhirError> {
        validation::validate_eye_examination_observation(&observation)
    }

    /// Validates a [`MedicationRequest`] against the FHIR R4 required-field
    /// rules and RetinaX lens-prescription terminology: `medication[x]` must
    /// code a SNOMED CT lens device (Eye glasses `50121007` or Contact
    /// lenses `57368009`), `subject` and `authoredOn` must be present, and
    /// `dispenseRequest.validityPeriod` must be well-ordered.
    ///
    /// # Errors
    /// * `InvalidRecordData` – a required R4 field is missing or invalid.
    /// * `InvalidPayload`    – coding system, intent, or device code is not
    ///   a RetinaX lens-prescription value.
    pub fn validate_medication_request(
        _env: Env,
        request: MedicationRequest,
    ) -> Result<(), FhirError> {
        validation::validate_medication_request_r4(&request)
    }

    /// Validates an [`AllergyIntolerance`] against FHIR R4 (`patient`
    /// required, invariants `ait-1`/`ait-2` on clinical and verification
    /// status) and the RetinaX coded-data rules: the substance is a SNOMED CT
    /// or RxNorm code, reaction manifestations are SNOMED CT codes, and no
    /// free text is accepted.
    ///
    /// # Errors
    /// * `InvalidRecordData` – a required field is missing, an id is not an
    ///   opaque resource id, or a status invariant is broken.
    /// * `InvalidPayload`    – unsupported coding system, malformed code,
    ///   duplicate category, or too many reactions.
    pub fn validate_allergy_intolerance(
        _env: Env,
        allergy: AllergyIntolerance,
    ) -> Result<(), FhirError> {
        validation::validate_allergy_intolerance_r4(&allergy)
    }
}

fn setup_fhir_migrations(env: &Env) {
    let m1 = Migration {
        from_version: 1,
        to_version: 2,
        description: String::from_str(env, "Add meta field to resource"),
        forward: {
            let mut v = Vec::new(env);
            v.push_back(FieldTransform::AddField(
                symbol_short!("meta"),
                Bytes::new(env),
            ));
            v
        },
        reverse: {
            let mut v = Vec::new(env);
            v.push_back(FieldTransform::RemoveField(symbol_short!("meta")));
            v
        },
    };
    let _ = migration::register_migration(env, m1);

    let m2 = Migration {
        from_version: 2,
        to_version: 3,
        description: String::from_str(env, "Add audit field to resource"),
        forward: {
            let mut v = Vec::new(env);
            v.push_back(FieldTransform::AddField(
                symbol_short!("audit"),
                Bytes::new(env),
            ));
            v
        },
        reverse: {
            let mut v = Vec::new(env);
            v.push_back(FieldTransform::RemoveField(symbol_short!("audit")));
            v
        },
    };
    let _ = migration::register_migration(env, m2);
}

#[cfg(test)]
mod test;
