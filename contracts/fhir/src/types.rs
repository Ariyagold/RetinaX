use soroban_sdk::{contracttype, Bytes, BytesN, String, Vec};

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum DiagnosticReportStatus {
    Registered,
    Partial,
    Preliminary,
    Final,
    Amended,
    Corrected,
    Appended,
    Cancelled,
    EnteredInError,
    Unknown,
}

/// FHIR R4 DiagnosticReport metadata and opaque Observation IDs.
#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DiagnosticReport {
    pub id: String,
    pub status: DiagnosticReportStatus,
    pub code_system: String,
    pub code_value: String,
    pub subject_id: String,
    pub effective_datetime: u64,
    pub result_ids: Vec<String>,
}

/// FHIR R4 Patient projection using an opaque identifier.
#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MinimalPatient {
    pub id: String,
    pub active: bool,
}

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Gender {
    Male,
    Female,
    Other,
    Unknown,
}

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Patient {
    pub id: String,
    pub identifier: String, // e.g. MRN
    pub name: String,
    pub active: bool,
    pub gender: Gender,
    pub birth_date: u64, // Unix timestamp
}

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ObservationStatus {
    Registered,
    Preliminary,
    Final,
    Amended,
    Corrected,
    Cancelled,
    EnteredInError,
    Unknown,
}

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Observation {
    pub id: String,
    pub status: ObservationStatus,
    pub code_system: String, // e.g., "LOINC", "SNOMED"
    pub code_value: String,
    pub subject_id: String, // Reference to Patient.id
    pub value: String,      // As string for flexibility, could be parsed as needed
    pub effective_datetime: u64,
}

/// FHIR R4 MedicationRequest.status.
#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum MedicationRequestStatus {
    Active,
    OnHold,
    Completed,
    Stopped,
    Draft,
    EnteredInError,
}

/// FHIR R4 MedicationRequest.intent.
#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum MedicationRequestIntent {
    Order,
    Plan,
    Proposal,
}

/// FHIR R4 MedicationRequest (RetinaX lens-prescription subset).
///
/// The required R4 elements are always present: `status`, `intent`,
/// `medication[x]` (as a `CodeableConcept` coding in
/// `medication_system`/`medication_code`/`medication_display`),
/// `subject`, and `authoredOn`. Per-eye lens parameters (sphere,
/// cylinder, axis, addition, PD) are carried in `dosage_text` using the
/// LOINC EYE.GLASSES prescription codes as labels.
#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MedicationRequest {
    pub id: String,
    pub status: MedicationRequestStatus,
    pub intent: MedicationRequestIntent,
    pub medication_system: String,  // medication[x].coding.system
    pub medication_code: String,    // medication[x].coding.code
    pub medication_display: String, // medication[x].coding.display
    pub subject_id: String,         // Reference to Patient.id
    pub requester_id: String,       // Reference to Practitioner
    pub authored_on: u64,           // authoredOn (Unix timestamp)
    pub validity_period_start: u64, // dispenseRequest.validityPeriod.start
    pub validity_period_end: u64,   // dispenseRequest.validityPeriod.end
    pub dosage_text: String,        // dosage[].text (lens parameters)
}

// ── AllergyIntolerance (FHIR R4) ────────────────────────────────────────────

/// FHIR R4 `AllergyIntolerance.clinicalStatus`
/// (`http://terminology.hl7.org/CodeSystem/allergyintolerance-clinical`).
#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum AllergyClinicalStatus {
    Active,
    Inactive,
    Resolved,
    /// The element is absent from the FHIR resource.
    Unspecified,
}

/// FHIR R4 `AllergyIntolerance.verificationStatus`
/// (`http://terminology.hl7.org/CodeSystem/allergyintolerance-verification`).
#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum AllergyVerificationStatus {
    Unconfirmed,
    Confirmed,
    Refuted,
    EnteredInError,
    /// The element is absent from the FHIR resource.
    Unspecified,
}

/// FHIR R4 `AllergyIntolerance.type`.
#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum AllergyIntoleranceType {
    Allergy,
    Intolerance,
    /// The element is absent from the FHIR resource.
    Unspecified,
}

/// FHIR R4 `AllergyIntolerance.category`.
#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum AllergyIntoleranceCategory {
    Food,
    Medication,
    Environment,
    Biologic,
}

/// FHIR R4 `AllergyIntolerance.criticality`.
#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum AllergyIntoleranceCriticality {
    Low,
    High,
    UnableToAssess,
    /// The element is absent from the FHIR resource.
    Unspecified,
}

/// FHIR R4 `AllergyIntolerance.reaction.severity`.
#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum AllergyReactionSeverity {
    Mild,
    Moderate,
    Severe,
    /// The element is absent from the FHIR resource.
    Unspecified,
}

/// One `AllergyIntolerance.reaction`, reduced to coded data.
///
/// `manifestation` (1..* in R4) is carried as a single SNOMED CT coding.
/// Free-text `description` and `note` are not stored. `Unspecified`
/// variants stand for an absent optional element.
#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AllergyReaction {
    pub manifestation_system: String, // reaction.manifestation.coding.system
    pub manifestation_code: String,   // reaction.manifestation.coding.code
    pub severity: AllergyReactionSeverity,
}

/// FHIR R4 AllergyIntolerance, coded fields only.
///
/// Stores codes, enums, opaque ids and hashes, never free text that could
/// identify a patient: there is no `code.text`, `note` or reaction
/// `description`. A clinician's note can be anchored with `note_hash`
/// (SHA-256 of the off-chain text).
#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AllergyIntolerance {
    pub id: String,
    pub clinical_status: AllergyClinicalStatus,
    pub verification_status: AllergyVerificationStatus,
    pub allergy_type: AllergyIntoleranceType,
    pub categories: Vec<AllergyIntoleranceCategory>,
    pub criticality: AllergyIntoleranceCriticality,
    pub code_system: String, // code.coding.system (substance)
    pub code_value: String,  // code.coding.code
    pub patient_id: String,  // patient: opaque Patient.id (required)
    pub recorded_date: u64,  // recordedDate (Unix timestamp, 0 = absent)
    pub reactions: Vec<AllergyReaction>,
    pub note_hash: Option<BytesN<32>>,
}

#[soroban_sdk::contracterror]
#[derive(Copy, Clone, Debug, Eq, PartialEq)]
#[repr(u32)]
pub enum FhirError {
    AlreadyInitialized = 1,
    RecordNotFound = 2,
    ExternalCallFailed = 3,
    InvalidRecordData = 4,
    RecordAlreadyExists = 5,
    Unauthorized = 6,
    InvalidPayload = 7,
    MigrationFailed = 8,
}

#[contracttype]
#[derive(Clone, Debug)]
pub struct Resource {
    pub id: String,
    pub payload: Bytes,
    pub version: u32,
    pub last_updated: u64,
}
