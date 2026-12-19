//! Provider registry endpoints.

use super::*;
use provider::{
    add_provider_id, add_provider_to_specialty_index, get_provider as load_provider,
    get_providers_by_specialty as load_providers_by_specialty,
    get_providers_by_status as load_providers_by_status, increment_provider_counter,
    is_provider_verified as provider_is_verified, remove_provider_from_specialty_index,
    set_provider, Provider, VerificationStatus,
};

#[contractimpl]
#[allow(clippy::too_many_arguments)]
impl VisionRecordsContract {
    /// Registers a provider in the provider registry.
    pub fn register_provider(
        env: Env,
        caller: Address,
        provider: Address,
        name: String,
        licenses: Vec<provider::License>,
        specialties: Vec<String>,
        certifications: Vec<provider::Certification>,
        locations: Vec<provider::Location>,
    ) -> Result<u64, ContractError> {
        caller.require_auth();

        if !Self::has_permission_unified(&env, &caller, &Permission::ManageUsers) {
            return Self::unauthorized(&env, &caller, "register_provider", "permission:ManageUsers");
        }
        if name.is_empty() {
            return Err(ContractError::InvalidInput);
        }
        if load_provider(&env, &provider).is_some() {
            return Err(ContractError::ProviderAlreadyRegistered);
        }

        let provider_id = increment_provider_counter(&env);
        let record = Provider {
            address: provider.clone(),
            name: name.clone(),
            licenses,
            specialties: specialties.clone(),
            certifications,
            locations,
            verification_status: VerificationStatus::Pending,
            registered_at: env.ledger().timestamp(),
            verified_at: None,
            verified_by: None,
            is_active: true,
        };

        set_provider(&env, &record);
        add_provider_id(&env, provider_id, &provider);
        for i in 0..specialties.len() {
            if let Some(s) = specialties.get(i) {
                add_provider_to_specialty_index(&env, &s, &provider);
            }
        }

        events::publish_provider_registered(&env, provider, name, provider_id);
        Ok(provider_id)
    }

    /// Returns a provider record from the registry.
    pub fn get_provider(env: Env, provider: Address) -> Result<Provider, ContractError> {
        load_provider(&env, &provider).ok_or(ContractError::ProviderNotFound)
    }

    /// Updates a provider verification status.
    pub fn verify_provider(
        env: Env,
        caller: Address,
        provider: Address,
        status: VerificationStatus,
    ) -> Result<(), ContractError> {
        caller.require_auth();

        if !Self::has_permission_unified(&env, &caller, &Permission::ManageUsers) {
            return Self::unauthorized(&env, &caller, "verify_provider", "permission:ManageUsers");
        }

        let mut record = load_provider(&env, &provider).ok_or(ContractError::ProviderNotFound)?;
        record.verification_status = status.clone();
        record.verified_at = Some(env.ledger().timestamp());
        record.verified_by = Some(caller.clone());
        record.is_active = status == VerificationStatus::Verified;
        set_provider(&env, &record);

        events::publish_provider_verified(&env, provider, caller, status);
        Ok(())
    }

    /// Updates mutable provider profile fields.
    pub fn update_provider_profile(
        env: Env,
        caller: Address,
        provider: Address,
        name: String,
        licenses: Vec<provider::License>,
        specialties: Vec<String>,
        certifications: Vec<provider::Certification>,
        locations: Vec<provider::Location>,
    ) -> Result<(), ContractError> {
        caller.require_auth();

        let mut record = load_provider(&env, &provider).ok_or(ContractError::ProviderNotFound)?;
        let is_admin = Self::has_permission_unified(&env, &caller, &Permission::ManageUsers);
        if caller != provider && !is_admin {
            return Self::unauthorized(&env, &caller, "update_provider_profile", "provider_or_ManageUsers");
        }
        if name.is_empty() {
            return Err(ContractError::InvalidInput);
        }

        // Update specialty index.
        for i in 0..record.specialties.len() {
            if let Some(old) = record.specialties.get(i) {
                remove_provider_from_specialty_index(&env, &old, &provider);
            }
        }
        for i in 0..specialties.len() {
            if let Some(s) = specialties.get(i) {
                add_provider_to_specialty_index(&env, &s, &provider);
            }
        }

        record.name = name;
        record.licenses = licenses;
        record.specialties = specialties;
        record.certifications = certifications;
        record.locations = locations;
        set_provider(&env, &record);
        Ok(())
    }

    /// Returns provider addresses by specialty.
    pub fn get_providers_by_specialty(env: Env, specialty: String) -> Vec<Address> {
        load_providers_by_specialty(&env, &specialty)
    }

    /// Returns provider addresses by verification status.
    pub fn get_providers_by_status(env: Env, status: VerificationStatus) -> Vec<Address> {
        load_providers_by_status(&env, &status)
    }

    /// Returns whether a provider is active and verified.
    pub fn is_provider_verified(env: Env, provider: Address) -> bool {
        provider_is_verified(&env, &provider)
    }
}
