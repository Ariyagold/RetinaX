//! Shared, admin-gated contract upgrade entry point (see ADR-0004).
//!
//! A contract exposes `upgrade` by calling [`upgrade_contract`]. The caller
//! must be the admin stored under the instance key `ADMIN`, and in production
//! that admin should be the timelock, so every upgrade is queued, delayed and
//! public before it executes. Storage is kept; the new code runs after the
//! invocation completes. An `UPGRADE` event records who upgraded to which hash.

use soroban_sdk::{symbol_short, Address, BytesN, Env, Symbol};

use crate::CommonError;

const ADMIN: Symbol = symbol_short!("ADMIN");

/// Replaces the calling contract's Wasm with an already-uploaded build.
///
/// # Errors
/// * [`CommonError::NotInitialized`] if the contract has no admin.
/// * [`CommonError::AccessDenied`] if `caller` is not the stored admin.
pub fn upgrade_contract(
    env: &Env,
    caller: &Address,
    new_wasm_hash: BytesN<32>,
) -> Result<(), CommonError> {
    caller.require_auth();
    let admin: Address = env
        .storage()
        .instance()
        .get(&ADMIN)
        .ok_or(CommonError::NotInitialized)?;
    if *caller != admin {
        return Err(CommonError::AccessDenied);
    }

    env.events().publish(
        (symbol_short!("UPGRADE"), admin),
        new_wasm_hash.clone(),
    );
    env.deployer().update_current_contract_wasm(new_wasm_hash);
    Ok(())
}
