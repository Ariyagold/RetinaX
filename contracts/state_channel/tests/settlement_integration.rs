//! Integration test for #604: settling a channel writes its records into a
//! real `vision_records` deployment, checked against the committed root.

#![allow(clippy::unwrap_used)]

use retinax_common::CommonError;
use retinax_state_channel::settlement::{BatchRecordInput, RecordType};
use retinax_state_channel::{StateChannelContract, StateChannelContractClient};
use soroban_sdk::{testutils::Address as _, Address, BytesN, Env, String, Vec};
use vision_records::{Role, VisionRecordsContract, VisionRecordsContractClient};

struct Setup {
    env: Env,
    channels: StateChannelContractClient<'static>,
    records: VisionRecordsContractClient<'static>,
    patient: Address,
    provider: Address,
}

fn setup() -> Setup {
    let env = Env::default();
    env.mock_all_auths();

    let vr_admin = Address::generate(&env);
    let vr_id = env.register(VisionRecordsContract, ());
    let records = VisionRecordsContractClient::new(&env, &vr_id);
    records.initialize(&vr_admin);

    let provider = Address::generate(&env);
    records.register_user(
        &vr_admin,
        &provider,
        &Role::Optometrist,
        &String::from_str(&env, "Dr. Channel"),
    );
    let patient = Address::generate(&env);
    records.register_user(
        &vr_admin,
        &patient,
        &Role::Patient,
        &String::from_str(&env, "Patient"),
    );

    let sc_id = env.register(StateChannelContract, ());
    let channels = StateChannelContractClient::new(&env, &sc_id);
    channels.initialize(&Address::generate(&env), &vr_id);

    Setup {
        env,
        channels,
        records,
        patient,
        provider,
    }
}

fn inputs(env: &Env, patient: &Address) -> Vec<BatchRecordInput> {
    let mut v = Vec::new(env);
    v.push_back(BatchRecordInput {
        patient: patient.clone(),
        record_type: RecordType::Examination,
        data_hash: String::from_str(env, "hash_exam"),
    });
    v.push_back(BatchRecordInput {
        patient: patient.clone(),
        record_type: RecordType::Prescription,
        data_hash: String::from_str(env, "hash_rx"),
    });
    v.push_back(BatchRecordInput {
        patient: patient.clone(),
        record_type: RecordType::LabResult,
        data_hash: String::from_str(env, "hash_lab"),
    });
    v
}

fn open_commit_close(s: &Setup, records: &Vec<BatchRecordInput>) -> u64 {
    let channel_id = s.channels.open_channel(&s.patient, &s.provider, &1_000);
    let root = s.channels.compute_records_root(records).unwrap();
    s.channels
        .commit_records(&channel_id, &root, &records.len());
    let sig = BytesN::from_array(&s.env, &[0u8; 64]);
    s.channels
        .cooperative_close(&channel_id, &400, &1, &sig, &sig);
    channel_id
}

#[test]
fn settle_writes_records_and_they_read_back() {
    let s = setup();
    let batch = inputs(&s.env, &s.patient);
    let channel_id = open_commit_close(&s, &batch);

    let ids = s.channels.settle(&channel_id, &batch);
    assert_eq!(ids.len(), 3);
    assert_eq!(s.channels.get_settled_records(&channel_id), ids);

    let types = [
        vision_records::RecordType::Examination,
        vision_records::RecordType::Prescription,
        vision_records::RecordType::LabResult,
    ];
    for (i, expected) in types.iter().enumerate() {
        let id = ids.get(i as u32).unwrap();
        let record = s.records.get_record(&s.provider, &id);
        assert_eq!(record.patient, s.patient);
        assert_eq!(record.provider, s.provider);
        assert_eq!(&record.record_type, expected);
    }
    assert_eq!(s.records.get_patient_records(&s.patient), ids);
}

#[test]
fn settle_rejects_records_that_do_not_match_the_root() {
    let s = setup();
    let batch = inputs(&s.env, &s.patient);
    let channel_id = open_commit_close(&s, &batch);

    // Same length, one hash swapped.
    let mut tampered = batch.clone();
    tampered.set(
        1,
        BatchRecordInput {
            patient: s.patient.clone(),
            record_type: RecordType::Prescription,
            data_hash: String::from_str(&s.env, "forged"),
        },
    );
    assert_eq!(
        s.channels.try_settle(&channel_id, &tampered),
        Err(Ok(CommonError::InvalidSignature))
    );

    // Reordered records also change the root.
    let mut reordered = Vec::new(&s.env);
    reordered.push_back(batch.get(1).unwrap());
    reordered.push_back(batch.get(0).unwrap());
    reordered.push_back(batch.get(2).unwrap());
    assert_eq!(
        s.channels.try_settle(&channel_id, &reordered),
        Err(Ok(CommonError::InvalidSignature))
    );

    // Missing records.
    assert_eq!(
        s.channels.try_settle(&channel_id, &Vec::new(&s.env)),
        Err(Ok(CommonError::InvalidInput))
    );

    // Nothing was written and the channel can still settle correctly.
    assert_eq!(s.records.get_patient_records(&s.patient).len(), 0);
    assert_eq!(s.channels.settle(&channel_id, &batch).len(), 3);
}

#[test]
fn settle_rejects_records_for_another_patient() {
    let s = setup();
    let stranger = Address::generate(&s.env);
    let batch = inputs(&s.env, &stranger);
    let channel_id = open_commit_close(&s, &batch);
    assert_eq!(
        s.channels.try_settle(&channel_id, &batch),
        Err(Ok(CommonError::InvalidInput))
    );
}

#[test]
fn settle_without_commitment_writes_nothing() {
    let s = setup();
    let channel_id = s.channels.open_channel(&s.patient, &s.provider, &1_000);
    let sig = BytesN::from_array(&s.env, &[0u8; 64]);
    s.channels
        .cooperative_close(&channel_id, &400, &1, &sig, &sig);

    let batch = inputs(&s.env, &s.patient);
    assert_eq!(
        s.channels.try_settle(&channel_id, &batch),
        Err(Ok(CommonError::InvalidInput))
    );
    assert_eq!(s.channels.settle(&channel_id, &Vec::new(&s.env)).len(), 0);
    assert_eq!(s.records.get_patient_records(&s.patient).len(), 0);
}

#[test]
fn add_records_failure_aborts_settlement() {
    let s = setup();
    // Provider is not registered in vision_records, so add_records rejects it.
    let unregistered = Address::generate(&s.env);
    let batch = inputs(&s.env, &s.patient);
    let channel_id = s.channels.open_channel(&s.patient, &unregistered, &1_000);
    let root = s.channels.compute_records_root(&batch).unwrap();
    s.channels.commit_records(&channel_id, &root, &batch.len());
    let sig = BytesN::from_array(&s.env, &[0u8; 64]);
    s.channels
        .cooperative_close(&channel_id, &400, &1, &sig, &sig);

    assert!(s.channels.try_settle(&channel_id, &batch).is_err());
    // The channel was not closed, so settlement can be retried later.
    assert_eq!(s.channels.get_settled_records(&channel_id).len(), 0);
}

#[test]
fn commit_requires_open_channel() {
    let s = setup();
    let batch = inputs(&s.env, &s.patient);
    let channel_id = open_commit_close(&s, &batch);
    let root = s.channels.compute_records_root(&batch).unwrap();
    assert_eq!(
        s.channels.try_commit_records(&channel_id, &root, &3),
        Err(Ok(CommonError::InvalidChannelState))
    );
}
