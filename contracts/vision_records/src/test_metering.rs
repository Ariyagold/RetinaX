#![cfg(test)]

extern crate std;

use crate::{ContractError, RecordType, Role, VisionRecordsContract, VisionRecordsContractClient};
use metering::{MeteringContract, MeteringContractClient, TenantLevel};
use soroban_sdk::{testutils::Address as _, Address, Env, String};

struct Ctx {
    env: Env,
    client: VisionRecordsContractClient<'static>,
    metering: MeteringContractClient<'static>,
    admin: Address,
    provider: Address,
    patient: Address,
}

fn setup() -> Ctx {
    let env = Env::default();
    env.mock_all_auths();
    let client = VisionRecordsContractClient::new(&env, &env.register(VisionRecordsContract, ()));
    let metering = MeteringContractClient::new(&env, &env.register(MeteringContract, ()));

    let admin = Address::generate(&env);
    client.initialize(&admin);
    metering.initialize(&admin);

    let provider = Address::generate(&env);
    let patient = Address::generate(&env);
    client.register_user(
        &admin,
        &provider,
        &Role::Optometrist,
        &String::from_str(&env, "DrProvider"),
    );
    client.register_user(
        &admin,
        &patient,
        &Role::Patient,
        &String::from_str(&env, "PatientOne"),
    );

    Ctx {
        env,
        client,
        metering,
        admin,
        provider,
        patient,
    }
}

fn add_record(ctx: &Ctx) -> u64 {
    ctx.client.add_record(
        &ctx.provider,
        &ctx.patient,
        &ctx.provider,
        &RecordType::Examination,
        &String::from_str(&ctx.env, "QmYwAPJzv5CZsnA625s3Xf2nemtYgPpHdWEz79ojWnPbdG"),
    )
}

fn register_provider_tenant(ctx: &Ctx) {
    ctx.metering.register_tenant(
        &ctx.admin,
        &ctx.provider,
        &TenantLevel::Organization,
        &ctx.provider,
    );
}

#[test]
fn usage_grows_with_writes_and_reads() {
    let ctx = setup();
    register_provider_tenant(&ctx);
    ctx.client
        .set_metering_contract(&ctx.admin, &Some(ctx.metering.address.clone()));

    let before = ctx.metering.get_usage(&ctx.provider);
    assert_eq!((before.write_used, before.read_used), (0, 0));

    let id = add_record(&ctx);
    let after_write = ctx.metering.get_usage(&ctx.provider);
    assert!(after_write.write_used > 0, "write must be metered");
    assert_eq!(after_write.read_used, 0);

    ctx.client.get_record(&ctx.provider, &id);
    assert!(
        ctx.metering.get_usage(&ctx.provider).read_used > 0,
        "read must be metered"
    );
}

#[test]
fn behaviour_is_unchanged_without_a_metering_contract() {
    let ctx = setup();
    register_provider_tenant(&ctx);
    assert_eq!(ctx.client.get_metering_contract(), None);

    let id = add_record(&ctx);
    assert_eq!(ctx.client.get_record(&ctx.provider, &id).id, id);
    assert_eq!(ctx.metering.get_usage(&ctx.provider).total(), 0);
}

#[test]
fn clearing_the_metering_contract_stops_recording() {
    let ctx = setup();
    register_provider_tenant(&ctx);
    ctx.client
        .set_metering_contract(&ctx.admin, &Some(ctx.metering.address.clone()));
    add_record(&ctx);
    let used = ctx.metering.get_usage(&ctx.provider).total();
    assert!(used > 0);

    ctx.client.set_metering_contract(&ctx.admin, &None);
    assert_eq!(ctx.client.get_metering_contract(), None);
    add_record(&ctx);
    assert_eq!(ctx.metering.get_usage(&ctx.provider).total(), used);
}

#[test]
fn unregistered_tenant_does_not_block_the_operation() {
    let ctx = setup(); // provider is deliberately not a metering tenant
    ctx.client
        .set_metering_contract(&ctx.admin, &Some(ctx.metering.address.clone()));
    let id = add_record(&ctx);
    assert_eq!(ctx.client.get_record(&ctx.provider, &id).id, id);
}

#[test]
fn only_an_admin_can_configure_metering() {
    let ctx = setup();
    let intruder = Address::generate(&ctx.env);
    let result = ctx
        .client
        .try_set_metering_contract(&intruder, &Some(ctx.metering.address.clone()));
    assert!(matches!(result, Err(Ok(ContractError::Unauthorized))));
    assert_eq!(ctx.client.get_metering_contract(), None);
}

/// Prints the CPU instructions of `add_record` with and without metering.
/// Run with `--nocapture` to see the figures quoted in implementation.md.
#[test]
fn measure_metering_overhead() {
    let ctx = setup();
    register_provider_tenant(&ctx);
    let cost = |ctx: &Ctx| {
        ctx.env.cost_estimate().budget().reset_unlimited();
        add_record(ctx);
        ctx.env.cost_estimate().budget().cpu_instruction_cost()
    };
    let without = cost(&ctx);
    ctx.client
        .set_metering_contract(&ctx.admin, &Some(ctx.metering.address.clone()));
    let with = cost(&ctx);
    std::eprintln!(
        "add_record cpu instructions: without={without} with={with} extra={}",
        with - without
    );
    assert!(with > without);
}
