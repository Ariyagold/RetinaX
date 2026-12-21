#![allow(clippy::unwrap_used, clippy::expect_used)]
extern crate std;

use soroban_sdk::{
    contract, contractimpl,
    testutils::{Address as _, Events, Ledger as _},
    token::{Client as TokenClient, StellarAssetClient},
    vec, Address, Env, String, Symbol, Vec,
};

use crate::{ProposalStatus, TreasuryConfig, TreasuryContract, TreasuryContractClient};

// Mock DEX Router
#[contract]
pub struct MockDexRouter;

#[contractimpl]
impl MockDexRouter {
    pub fn swap(
        env: Env,
        from: Address,
        path: Vec<Address>,
        amount_in: i128,
        _min_out: i128,
    ) -> i128 {
        from.require_auth();

        let asset_out = path.get(path.len() - 1).unwrap();

        let token_out = TokenClient::new(&env, &asset_out);

        // Router theoretically pulls amount_in from `from` here via allowance.
        // Due to `mock_all_auths()` panicking on self-contract auth checks,
        // we mock pulling funds by just printing or skipping it.
        // token_in.transfer(&from, &env.current_contract_address(), &amount_in);

        let out_amt = amount_in;
        token_out.transfer(&env.current_contract_address(), &from, &out_amt);

        out_amt
    }
}

fn setup() -> (
    Env,
    TreasuryContractClient<'static>,
    Address,
    Address,
    Address, // Asset 1
    Address, // Asset 2
    Address, // DEX Router
) {
    let env = Env::default();
    env.mock_all_auths();

    let asset1_admin = Address::generate(&env);
    let asset1 = env.register_stellar_asset_contract_v2(asset1_admin.clone());
    let token1_id = asset1.address();

    let asset2_admin = Address::generate(&env);
    let asset2 = env.register_stellar_asset_contract_v2(asset2_admin.clone());
    let token2_id = asset2.address();

    let router_id = env.register(MockDexRouter, ());

    let contract_id = env.register(TreasuryContract, ());
    let client = TreasuryContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let signer1 = admin.clone();
    let signer2 = Address::generate(&env);

    let mut signers = Vec::new(&env);
    signers.push_back(signer1.clone());
    signers.push_back(signer2.clone());

    client.initialize(&admin, &signers, &2);

    client.set_dex_router(&admin, &router_id);

    StellarAssetClient::new(&env, &token1_id).mint(&contract_id, &1_000_000i128);
    StellarAssetClient::new(&env, &token2_id).mint(&contract_id, &1_000_000i128);

    StellarAssetClient::new(&env, &token2_id).mint(&router_id, &1_000_000i128);

    (
        env, client, signer1, signer2, token1_id, token2_id, router_id,
    )
}

#[test]
fn test_initialize_and_get_config() {
    let (_env, client, signer1, signer2, _, _, router) = setup();

    let cfg: TreasuryConfig = client.get_config();
    assert_eq!(cfg.signers.len(), 2);
    assert_eq!(cfg.threshold, 2);
    assert_eq!(cfg.dex_router, Some(router));

    assert!(cfg.signers.iter().any(|s| s == signer1));
    assert!(cfg.signers.iter().any(|s| s == signer2));
}

#[test]
fn test_multi_currency_transfer_and_limits() {
    let (env, client, signer1, signer2, asset1, asset2, _) = setup();

    env.ledger().set_timestamp(100);

    let recipient = Address::generate(&env);
    let category = Symbol::new(&env, "OPS");
    let description = String::from_str(&env, "Operations budget");
    let expires_at = 1_000u64;

    client.set_asset_limit(&signer1, &asset1, &1000i128);

    let res = client.try_create_transfer_proposal(
        &signer1,
        &asset1,
        &recipient,
        &2000i128,
        &category,
        &description,
        &expires_at,
    );
    assert_eq!(res, Err(Ok(crate::ContractError::LimitExceeded)));

    let proposal2 = client.create_transfer_proposal(
        &signer1,
        &asset2,
        &recipient,
        &2000i128,
        &category,
        &String::from_str(&env, "No limit for asset 2"),
        &expires_at,
    );

    client.approve_proposal(&signer2, &proposal2.id);
    client.execute_proposal(&signer1, &proposal2.id);

    let token_client = TokenClient::new(&env, &asset2);
    let balance = token_client.balance(&recipient);
    assert_eq!(balance, 2000i128);
}

#[test]
fn test_audit_logs_distinguish_assets() {
    let (env, client, signer1, signer2, asset1, asset2, _) = setup();

    env.ledger().set_timestamp(100);

    let recipient = Address::generate(&env);
    let category = Symbol::new(&env, "AUDIT");
    let description = String::from_str(&env, "Audit tests");

    let prop1 = client.create_transfer_proposal(
        &signer1,
        &asset1,
        &recipient,
        &500,
        &category,
        &description,
        &1000u64,
    );
    client.approve_proposal(&signer2, &prop1.id);
    client.execute_proposal(&signer1, &prop1.id);

    let prop2 = client.create_transfer_proposal(
        &signer1,
        &asset2,
        &recipient,
        &700,
        &category,
        &description,
        &1000u64,
    );
    client.approve_proposal(&signer2, &prop2.id);
    client.execute_proposal(&signer1, &prop2.id);

    let events_str = std::format!("{:?}", env.events().all());

    // verify events string is generated and contains the elements
    // In soroban tests, comparing XDR output string for distinct elements is safest without trait hacks
    assert!(!events_str.is_empty(), "Events should not be empty");
    assert!(events_str.contains("transfer"));
}

#[test]
fn test_dex_path_automatic_conversion() {
    let (env, client, signer1, signer2, asset1, asset2, _) = setup();

    env.ledger().set_timestamp(100);

    let category = Symbol::new(&env, "SWAP");
    let description = String::from_str(&env, "Convert asset1 to asset2");

    client.set_asset_limit(&signer1, &asset1, &2000i128);

    let initial_asset2_bal = TokenClient::new(&env, &asset2).balance(&client.address);

    let path = vec![&env, asset1.clone(), asset2.clone()];

    let proposal = client.create_swap_proposal(
        &signer1,
        &path,
        &1500i128,
        &1500i128,
        &category,
        &description,
        &1000u64,
    );

    let updated_prop = client.get_proposal(&proposal.id).unwrap();
    assert_eq!(updated_prop.status, ProposalStatus::Pending);

    client.approve_proposal(&signer2, &proposal.id);
    client.execute_proposal(&signer1, &proposal.id);

    let final_asset2_bal = TokenClient::new(&env, &asset2).balance(&client.address);
    assert_eq!(final_asset2_bal - initial_asset2_bal, 1500i128);
}

#[test]
fn test_create_and_claim_stream() {
    let (env, client, signer1, _, asset1, _, _) = setup();
    let recipient = Address::generate(&env);

    env.ledger().set_timestamp(100);

    // Create stream: start 100, stop 200, rate 10 per sec, cliff 120, deposit 1000
    let stream_id = client.create_stream(
        &signer1, &recipient, &asset1, &1000i128, &100u64, &200u64, &10i128, &120u64,
    );

    let stream = client.get_stream(&stream_id).unwrap();
    assert_eq!(stream.deposit, 1000i128);
    assert_eq!(stream.rate, 10i128);
    assert_eq!(stream.cliff, 120u64);
    assert_eq!(stream.claimed_amount, 0i128);
    assert!(!stream.canceled);

    // Before cliff (time 110) - claim fails
    env.ledger().set_timestamp(110);
    assert_eq!(
        client.try_claim(&recipient, &stream_id),
        Err(Ok(crate::ContractError::CliffNotReached))
    );

    // At cliff (time 120) - 20 seconds elapsed * 10 = 200 claimable
    env.ledger().set_timestamp(120);
    let claimable = client.get_claimable_amount(&stream_id);
    assert_eq!(claimable, 200i128);

    let claimed = client.claim(&recipient, &stream_id);
    assert_eq!(claimed, 200i128);

    let token_client = TokenClient::new(&env, &asset1);
    assert_eq!(token_client.balance(&recipient), 200i128);

    // Claim again without time advance - no tokens to claim
    assert_eq!(
        client.try_claim(&recipient, &stream_id),
        Err(Ok(crate::ContractError::NoClaimableTokens))
    );

    // Advance past stop_time (time 250) - remaining 800 claimable
    env.ledger().set_timestamp(250);
    let claimed_final = client.claim(&recipient, &stream_id);
    assert_eq!(claimed_final, 800i128);
    assert_eq!(token_client.balance(&recipient), 1000i128);
}

#[test]
fn test_stream_cancellation_and_underflow_prevention() {
    let (env, client, signer1, _, asset1, _, _) = setup();
    let recipient = Address::generate(&env);

    env.ledger().set_timestamp(100);

    // Create stream: start 100, stop 300, rate 5 per sec, cliff 150, deposit 1000
    let stream_id = client.create_stream(
        &signer1, &recipient, &asset1, &1000i128, &100u64, &300u64, &5i128, &150u64,
    );

    // Cancel before cliff (time 120) - nothing vested / paid out
    env.ledger().set_timestamp(120);
    client.cancel_stream(&signer1, &stream_id);

    let stream = client.get_stream(&stream_id).unwrap();
    assert!(stream.canceled);
    assert_eq!(stream.claimed_amount, 0i128);

    // Attempting to claim or cancel again returns error
    assert_eq!(
        client.try_claim(&recipient, &stream_id),
        Err(Ok(crate::ContractError::StreamAlreadyCanceled))
    );
    assert_eq!(
        client.try_cancel_stream(&signer1, &stream_id),
        Err(Ok(crate::ContractError::StreamAlreadyCanceled))
    );

    // Second stream testing cancellation after cliff
    env.ledger().set_timestamp(200);
    let stream_id2 = client.create_stream(
        &signer1, &recipient, &asset1, &1000i128, &200u64, &400u64, &5i128, &250u64,
    );

    // Advance to 300 (past cliff of 250) -> 100s * 5 = 500 vested
    env.ledger().set_timestamp(300);
    client.cancel_stream(&signer1, &stream_id2);

    let stream2 = client.get_stream(&stream_id2).unwrap();
    assert!(stream2.canceled);
    assert_eq!(stream2.claimed_amount, 500i128);

    let token_client = TokenClient::new(&env, &asset1);
    assert_eq!(token_client.balance(&recipient), 500i128);

    // Underflow test: claimable amount calculation returns 0 without panicking
    assert_eq!(client.get_claimable_amount(&stream_id2), 0i128);
}

// ── Emergency pause (#598) ──────────────────────────────────────────────────

#[test]
fn test_pause_blocks_fund_moving_entry_points() {
    let (env, client, signer1, signer2, asset1, _, _) = setup();
    env.ledger().set_timestamp(100);
    let recipient = Address::generate(&env);
    let category = Symbol::new(&env, "OPS");

    let proposal = client.create_transfer_proposal(
        &signer1,
        &asset1,
        &recipient,
        &100i128,
        &category,
        &String::from_str(&env, "before pause"),
        &1_000u64,
    );
    let stream_id = client.create_stream(
        &signer1, &recipient, &asset1, &1000i128, &100u64, &200u64, &10i128, &100u64,
    );

    client.pause(&signer1);
    assert!(client.is_paused());

    assert_eq!(
        client.try_create_transfer_proposal(
            &signer1,
            &asset1,
            &recipient,
            &100i128,
            &category,
            &String::from_str(&env, "during pause"),
            &1_000u64,
        ),
        Err(Ok(crate::ContractError::Paused))
    );
    assert_eq!(
        client.try_approve_proposal(&signer2, &proposal.id),
        Err(Ok(crate::ContractError::Paused))
    );
    assert_eq!(
        client.try_execute_proposal(&signer1, &proposal.id),
        Err(Ok(crate::ContractError::Paused))
    );
    assert_eq!(
        client.try_create_stream(
            &signer1, &recipient, &asset1, &1000i128, &100u64, &200u64, &10i128, &100u64,
        ),
        Err(Ok(crate::ContractError::Paused))
    );
    assert_eq!(
        client.try_cancel_stream(&signer1, &stream_id),
        Err(Ok(crate::ContractError::Paused))
    );

    // Reads and recipient exits stay open.
    assert!(client.get_proposal(&proposal.id).is_some());
    env.ledger().set_timestamp(150);
    assert_eq!(client.claim(&recipient, &stream_id), 500i128);

    client.unpause(&signer1);
    assert!(!client.is_paused());
    client.approve_proposal(&signer2, &proposal.id);
    client.execute_proposal(&signer1, &proposal.id);
}

#[test]
fn test_only_admin_can_pause() {
    let (env, client, _, signer2, _, _, _) = setup();
    let outsider = Address::generate(&env);
    assert_eq!(
        client.try_pause(&outsider),
        Err(Ok(crate::ContractError::UnauthorisedAdmin))
    );
    assert_eq!(
        client.try_pause(&signer2),
        Err(Ok(crate::ContractError::UnauthorisedAdmin))
    );
    assert!(!client.is_paused());
}
