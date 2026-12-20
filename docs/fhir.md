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

## API

The SC offers the following Smart Contract methods:

- `create_patient(env, id, identifier, name, gender, birth_date) -> Patient`
- `create_observation(env, id, status, code_system, code_value, subject_id, value, effective_datetime) -> Observation`
- `validate_patient(env, patient) -> bool`
- `validate_observation(env, observation) -> bool`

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
