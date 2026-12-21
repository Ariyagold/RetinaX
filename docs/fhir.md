# HL7 FHIR Support

This module provides HL7 FHIR (Fast Healthcare Interoperability Resources) standard compliance for healthcare interoperability in the RetinaX network.

## Supported Resources

### Patient
Stores basic demographic and administrative patient information.
- `id`: Resource Identifier
- `identifier`: System Identifier (e.g., Medical Record Number)
- `active`: Boolean indicating if the record is active
- `name`: Patient's full name
- `gender`: Patient's gender ('male', 'female', 'other', 'unknown')
- `birth_date`: Patient's date of birth (timestamp)

### Observation
Stores clinical measurements and findings.
- `id`: Resource Identifier
- `status`: Resource Status ('registered', 'preliminary', 'final', 'amended', etc.)
- `code_system`: Coding system (e.g., "LOINC", "SNOMED")
- `code_value`: Concept code
- `subject_id`: Reference to Patient ID
- `value`: The observed value
- `effective_datetime`: When the observation occurred

### AllergyIntolerance
Records drug and other allergies, which matter for eye drops and contrast dyes.
Only coded data is stored: enums, terminology codes, opaque ids and hashes. There
is no `code.text`, `note` or `reaction.description`; a clinician's note can be
anchored with `note_hash` (SHA-256 of the off-chain text). Optional enum
elements use an `Unspecified` variant when absent.

| FHIR R4 element | Field | Rule |
|---|---|---|
| `id` | `id` | Required, 1–64 of `A-Z a-z 0-9 - .` |
| `patient` (1..1) | `patient_id` | Required, opaque Patient id (same rule, so names with spaces are rejected) |
| `clinicalStatus` | `clinical_status` | `active`, `inactive`, `resolved`; required unless entered-in-error (`ait-1`), absent when entered-in-error (`ait-2`) |
| `verificationStatus` | `verification_status` | `unconfirmed`, `confirmed`, `refuted`, `entered-in-error` |
| `type` | `allergy_type` | `allergy`, `intolerance` |
| `category` | `categories` | `food`, `medication`, `environment`, `biologic`; no duplicates |
| `criticality` | `criticality` | `low`, `high`, `unable-to-assess` |
| `code` | `code_system`, `code_value` | Required by RetinaX; SNOMED CT (`http://snomed.info/sct`) or RxNorm (`http://www.nlm.nih.gov/research/umls/rxnorm`); value must be code-shaped |
| `recordedDate` | `recorded_date` | Unix timestamp, `0` when absent |
| `reaction.manifestation` | `reactions[].manifestation_system/_code` | SNOMED CT code; at most 10 reactions |
| `reaction.severity` | `reactions[].severity` | `mild`, `moderate`, `severe` |
| `note` | `note_hash` | SHA-256 only, never text |

`validate_allergy_intolerance` returns `InvalidRecordData` for a missing required
element, a non-opaque id or a broken status invariant, and `InvalidPayload` for
an unsupported coding system, a malformed or free-text code, a duplicate
category, or too many reactions.

## API

The SC offers the following Smart Contract methods:

- `create_patient(env, id, identifier, name, gender, birth_date) -> Patient`
- `create_observation(env, id, status, code_system, code_value, subject_id, value, effective_datetime) -> Observation`
- `validate_patient(env, patient) -> bool`
- `validate_observation(env, observation) -> bool`
- `validate_allergy_intolerance(env, allergy) -> Result<(), FhirError>`

These methods form the foundation for interoperable health records matching standard clinical practice structures.

## CapabilityStatement

FHIR clients discover what a server supports through its CapabilityStatement. The off-chain server serves a static R4 (4.0.1) statement, in JSON, at:

```
GET /metadata
```

The endpoint needs no authentication and responds with `Content-Type: application/fhir+json`. The statement lists only the resources the `fhir` contract actually supports:

| Resource | Support |
|----------|---------|
| Patient | Minimal pseudonymous projection (id and active flag) |
| Observation | Including the eye exam observation profile |
| DiagnosticReport | Status, coding, opaque Patient reference, up to 100 Observation references |
| MedicationRequest | Validation |

The server does not expose FHIR REST interactions for these resources, so no `interaction` is declared. The document is built by `capability_statement()` in `offchain-server/src/lib.rs`; update it together with this table when a resource is added. It has not been run through the official FHIR validator yet; run `java -jar validator_cli.jar <(curl -s localhost:8080/metadata)` against a running server before relying on it.
