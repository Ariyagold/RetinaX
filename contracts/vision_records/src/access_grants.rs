//! Patient access grants, per-record access, consent, emergency access and guardian access.

use super::*;

/// Guardian relationship for minors and dependents
#[contracttype]
#[derive(Clone, Debug)]
pub struct GuardianRelationship {
    pub dependent: Address,
    pub guardian: Address,
    pub scope: GuardianScope,
    pub granted_at: u64,
    pub expires_at: Option<u64>,
    pub is_active: bool,
}

/// Scope of guardian access
#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum GuardianScope {
    /// Full access to all records
    Full,
    /// Read-only access
    ReadOnly,
    /// Emergency access only
    Emergency,
}

fn guardian_key(dependent: &Address, guardian: &Address) -> (Symbol, Address, Address) {
    (symbol_short!("GUARDIAN"), dependent.clone(), guardian.clone())
}

fn guardian_list_key(dependent: &Address) -> (Symbol, Address) {
    (symbol_short!("GRD_LST"), dependent.clone())
}

fn dependent_list_key(guardian: &Address) -> (Symbol, Address) {
    (symbol_short!("DEP_LST"), guardian.clone())
}

#[contractimpl]
#[allow(clippy::too_many_arguments)]
impl VisionRecordsContract {
    /// Grant access to a user
    #[allow(clippy::arithmetic_side_effects)]
    pub fn grant_access(
        env: Env,
        caller: Address,
        patient: Address,
        grantee: Address,
        level: AccessLevel,
        duration_seconds: u64,
    ) -> Result<(), ContractError> {
        let _guard = retinax_common::ReentrancyGuard::new(&env);
        circuit_breaker::require_not_paused(
            &env,
            &circuit_breaker::PauseScope::Function(symbol_short!("GRT_ACC")),
        )?;
        caller.require_auth();

        Self::enforce_rate_limit(&env, &caller)?;

        validation::validate_duration(duration_seconds)?;

        let has_perm = if caller == patient {
            true // Patient manages own access
        } else {
            // Specific patient→caller delegation for ManageAccess
            Self::has_delegated_permission_unified(&env, &patient, &caller, &Permission::ManageAccess)
                // Or caller has SystemAdmin (unified: direct + any delegation)
                || Self::has_permission_unified(&env, &caller, &Permission::SystemAdmin)
        };

        if !has_perm {
            // Log failed access grant attempt
            let audit_entry = audit::create_audit_entry(
                &env,
                caller.clone(),
                patient.clone(),
                None,
                AccessAction::GrantAccess,
                AccessResult::Denied,
                Some(String::from_str(&env, "Insufficient permissions")),
            );
            audit::add_audit_entry(&env, &audit_entry);
            events::publish_audit_log_entry(&env, &audit_entry);
            return Self::unauthorized(
                &env,
                &caller,
                "grant_access",
                "patient_or_permission:ManageAccess_or_SystemAdmin",
            );
        }

        let expires_at = env.ledger().timestamp() + duration_seconds;
        let grant = AccessGrant {
            patient: patient.clone(),
            grantee: grantee.clone(),
            level: level.clone(),
            granted_at: env.ledger().timestamp(),
            expires_at,
        };

        let key = (symbol_short!("ACCESS"), patient.clone(), grantee.clone());
        env.storage().persistent().set(&key, &grant);
        extend_ttl_access_key(&env, &key);

        // Track the grantee address in the patient's grantee list for purge iteration.
        let list_key = (symbol_short!("ACC_LST"), patient.clone());
        let mut grantees: Vec<Address> = env
            .storage()
            .persistent()
            .get(&list_key)
            .unwrap_or(Vec::new(&env));
        // Avoid duplicates: only append if not already present.
        let mut found = false;
        for i in 0..grantees.len() {
            if grantees.get(i) == Some(grantee.clone()) {
                found = true;
                break;
            }
        }
        if !found {
            grantees.push_back(grantee.clone());
            env.storage().persistent().set(&list_key, &grantees);
        }

        events::publish_access_granted(
            &env,
            patient.clone(),
            grantee.clone(),
            level,
            duration_seconds,
            expires_at,
        );

        let record_ids = Self::get_patient_records(env.clone(), patient.clone());
        for i in 0..record_ids.len() {
            if let Some(record_id) = record_ids.get(i) {
                let _ = lineage::add_edge(
                    &env,
                    record_id,
                    record_id,
                    RelationshipKind::SharedWith,
                    grantee.clone(),
                    None,
                );
            }
        }

        Ok(())
    }

    /// Grant access to multiple users in a single transaction.
    /// Patient authorizes once for the entire batch.
    #[allow(clippy::arithmetic_side_effects)]
    pub fn grant_access_batch(
        env: Env,
        patient: Address,
        grants: Vec<BatchGrantInput>,
    ) -> Result<(), ContractError> {
        circuit_breaker::require_not_paused(&env, &circuit_breaker::PauseScope::Global)?;
        patient.require_auth();

        if grants.is_empty() {
            return Err(ContractError::InvalidInput);
        }

        let now = env.ledger().timestamp();
        for grant in grants.iter() {
            let expires_at = now + grant.duration_seconds;
            let access_grant = AccessGrant {
                patient: patient.clone(),
                grantee: grant.grantee.clone(),
                level: grant.level.clone(),
                granted_at: now,
                expires_at,
            };
            let key = (
                symbol_short!("ACCESS"),
                patient.clone(),
                grant.grantee.clone(),
            );
            env.storage().persistent().set(&key, &access_grant);

            events::publish_access_granted(
                &env,
                patient.clone(),
                grant.grantee.clone(),
                grant.level.clone(),
                grant.duration_seconds,
                expires_at,
            );
        }

        events::publish_batch_access_granted(&env, patient, grants.len());

        Ok(())
    }

    /// Check access level with ABAC policy evaluation
    pub fn check_access(env: Env, patient: Address, grantee: Address) -> AccessLevel {
        // First check traditional consent-based access
        if !has_active_consent(&env, &patient, &grantee) {
            return AccessLevel::None;
        }

        let key = (symbol_short!("ACCESS"), patient.clone(), grantee.clone());

        if let Some(grant) = env.storage().persistent().get::<_, AccessGrant>(&key) {
            if grant.expires_at > env.ledger().timestamp() {
                // Check if ABAC policies also allow this access
                let abac_allowed =
                    evaluate_access_policies(&env, &grantee, None, Some(patient.clone()));
                if abac_allowed {
                    return grant.level;
                }
            }
        }
        AccessLevel::None
    }

    /// Grant record-level access to a specific record.
    #[allow(clippy::arithmetic_side_effects)]
    pub fn grant_record_access(
        env: Env,
        patient: Address,
        grantee: Address,
        record_id: u64,
        level: AccessLevel,
        duration_seconds: u64,
    ) -> Result<(), ContractError> {
        circuit_breaker::require_not_paused(&env, &circuit_breaker::PauseScope::Global)?;
        patient.require_auth();
        validation::validate_duration(duration_seconds)?;

        let record_key = (symbol_short!("RECORD"), record_id);
        let record: VisionRecord = env
            .storage()
            .persistent()
            .get(&record_key)
            .ok_or(ContractError::RecordNotFound)?;
        if record.patient != patient {
            return Self::unauthorized(&env, &patient, "grant_record_access", "record_owner");
        }

        let now = env.ledger().timestamp();
        let expires_at = now + duration_seconds;
        let grant = AccessGrant {
            patient: patient.clone(),
            grantee: grantee.clone(),
            level: level.clone(),
            granted_at: now,
            expires_at,
        };

        let key = (symbol_short!("REC_ACC"), record_id, grantee.clone());
        env.storage().persistent().set(&key, &grant);
        extend_ttl_record_access_key(&env, &key);

        events::publish_record_access_granted(
            &env,
            patient,
            grantee,
            record_id,
            level,
            duration_seconds,
            expires_at,
        );
        Ok(())
    }

    /// Check record-level access for a specific grantee.
    pub fn check_record_access(env: Env, record_id: u64, grantee: Address) -> AccessLevel {
        let key = (symbol_short!("REC_ACC"), record_id, grantee);
        if let Some(grant) = env.storage().persistent().get::<_, AccessGrant>(&key) {
            if grant.expires_at > env.ledger().timestamp() {
                return grant.level;
            }
        }
        AccessLevel::None
    }

    /// Revoke record-level access for a specific record.
    pub fn revoke_record_access(
        env: Env,
        patient: Address,
        grantee: Address,
        record_id: u64,
    ) -> Result<(), ContractError> {
        circuit_breaker::require_not_paused(&env, &circuit_breaker::PauseScope::Global)?;
        patient.require_auth();
        let record_key = (symbol_short!("RECORD"), record_id);
        let record: VisionRecord = env
            .storage()
            .persistent()
            .get(&record_key)
            .ok_or(ContractError::RecordNotFound)?;
        if record.patient != patient {
            return Self::unauthorized(&env, &patient, "revoke_record_access", "record_owner");
        }

        let key = (symbol_short!("REC_ACC"), record_id, grantee);
        env.storage().persistent().remove(&key);
        Ok(())
    }

    /// Grant consent for a grantee.
    pub fn grant_consent(
        env: Env,
        patient: Address,
        grantee: Address,
        consent_type: ConsentType,
        duration_seconds: u64,
    ) -> Result<(), ContractError> {
        circuit_breaker::require_not_paused(&env, &circuit_breaker::PauseScope::Global)?;
        patient.require_auth();
        if duration_seconds == 0 {
            return Err(ContractError::InvalidInput);
        }
        let now = env.ledger().timestamp();
        let expires_at = now.saturating_add(duration_seconds);
        let consent = ConsentGrant {
            patient: patient.clone(),
            grantee: grantee.clone(),
            consent_type: consent_type.clone(),
            granted_at: now,
            expires_at,
            revoked: false,
        };
        let key = consent_key(&patient, &grantee);
        let existing = env.storage().persistent().get::<_, ConsentGrant>(&key);
        let old_expires_at = existing.as_ref().map(|c| c.expires_at);

        env.storage().persistent().set(&key, &consent);
        extend_ttl_access_key(&env, &key);

        if let Some(old_exp) = old_expires_at {
            events::publish_consent_updated(
                &env,
                patient.clone(),
                grantee.clone(),
                consent_type.clone(),
                old_exp,
                expires_at,
            );
        }

        events::publish_consent_granted(
            &env,
            patient,
            grantee,
            consent_type,
            now,
            expires_at,
            duration_seconds,
        );
        Ok(())
    }

    /// Revoke previously granted consent.
    pub fn revoke_consent(
        env: Env,
        patient: Address,
        grantee: Address,
    ) -> Result<(), ContractError> {
        circuit_breaker::require_not_paused(&env, &circuit_breaker::PauseScope::Global)?;
        patient.require_auth();
        let key = consent_key(&patient, &grantee);
        let now = env.ledger().timestamp();
        if let Some(mut consent) = env.storage().persistent().get::<_, ConsentGrant>(&key) {
            consent.revoked = true;
            env.storage().persistent().set(&key, &consent);
        }
        events::publish_consent_revoked(&env, patient, grantee, now);
        Ok(())
    }

    /// Removes an expired consent grant for one patient/grantee pair.
    pub fn purge_expired_consent(env: Env, patient: Address, grantee: Address) -> bool {
        consent_management::purge_expired_consent(&env, &patient, &grantee)
    }

    /// Compatibility name for bulk cleanup calls.
    pub fn purge_expired_consents(env: Env, patient: Address, grantee: Address) -> bool {
        consent_management::purge_expired_consent(&env, &patient, &grantee)
    }

    /// Revoke access
    pub fn revoke_access(
        env: Env,
        patient: Address,
        grantee: Address,
    ) -> Result<(), ContractError> {
        circuit_breaker::require_not_paused(
            &env,
            &circuit_breaker::PauseScope::Function(symbol_short!("RVK_ACC")),
        )?;
        patient.require_auth();

        let key = (symbol_short!("ACCESS"), patient.clone(), grantee.clone());
        env.storage().persistent().remove(&key);

        // Log successful access revoke
        let audit_entry = audit::create_audit_entry(
            &env,
            patient.clone(),
            patient.clone(),
            None,
            AccessAction::RevokeAccess,
            AccessResult::Success,
            None,
        );
        audit::add_audit_entry(&env, &audit_entry);
        events::publish_audit_log_entry(&env, &audit_entry);

        Ok(())
    }

    /// Return an active emergency access grant for a patient and requester.
    pub fn check_emergency_access(
        env: Env,
        patient: Address,
        requester: Address,
    ) -> Option<EmergencyAccess> {
        emergency::has_active_emergency_access(&env, &patient, &requester)
    }

    pub fn get_emergency_audit_trail(env: Env, access_id: u64) -> Vec<EmergencyAuditEntry> {
        emergency::get_audit_entries(&env, access_id)
    }

    /// List every emergency access to the patient's data. Only the patient can call this, because
    /// the report carries the requesters' free-text attestations.
    pub fn get_emergency_access_report(env: Env, patient: Address) -> Vec<EmergencyAccessReport> {
        patient.require_auth();
        emergency::get_emergency_access_report(&env, &patient)
    }

    pub fn access_record_via_emergency(
        env: Env,
        requester: Address,
        patient: Address,
        record_id: Option<u64>,
    ) -> Result<(), ContractError> {
        circuit_breaker::require_not_paused(&env, &circuit_breaker::PauseScope::Global)?;
        requester.require_auth();

        let access = emergency::has_active_emergency_access(&env, &patient, &requester)
            .ok_or(ContractError::AccessDenied)?;
        let timestamp = env.ledger().timestamp();
        emergency::add_audit_entry(
            &env,
            &EmergencyAuditEntry {
                access_id: access.id,
                actor: requester.clone(),
                action: String::from_str(&env, "ACCESSED"),
                timestamp,
            },
        );
        events::publish_emergency_access_used(&env, access.id, patient, requester, record_id);

        Ok(())
    }

    /// Grant guardian access to a dependent (minor or adult dependent).
    /// The dependent authorizes the guardian relationship.
    /// For minors, this would typically be called by an existing guardian or at account creation.
    #[allow(clippy::arithmetic_side_effects)]
    pub fn grant_guardian_access(
        env: Env,
        dependent: Address,
        guardian: Address,
        scope: GuardianScope,
        expires_at: Option<u64>,
    ) -> Result<(), ContractError> {
        circuit_breaker::require_not_paused(&env, &circuit_breaker::PauseScope::Global)?;
        dependent.require_auth();

        // Validate expiry if provided
        if let Some(expiry) = expires_at {
            let now = env.ledger().timestamp();
            if expiry <= now {
                return Err(ContractError::InvalidInput);
            }
        }

        let now = env.ledger().timestamp();
        let relationship = GuardianRelationship {
            dependent: dependent.clone(),
            guardian: guardian.clone(),
            scope: scope.clone(),
            granted_at: now,
            expires_at,
            is_active: true,
        };

        // Store the guardian relationship
        let key = guardian_key(&dependent, &guardian);
        env.storage().persistent().set(&key, &relationship);
        extend_ttl_access_key(&env, &key);

        // Track guardian in dependent's guardian list
        let list_key = guardian_list_key(&dependent);
        let mut guardians: Vec<Address> = env
            .storage()
            .persistent()
            .get(&list_key)
            .unwrap_or(Vec::new(&env));
        
        let mut found = false;
        for i in 0..guardians.len() {
            if guardians.get(i) == Some(guardian.clone()) {
                found = true;
                break;
            }
        }
        if !found {
            guardians.push_back(guardian.clone());
            env.storage().persistent().set(&list_key, &guardians);
        }

        // Track dependent in guardian's dependent list
        let dep_list_key = dependent_list_key(&guardian);
        let mut dependents: Vec<Address> = env
            .storage()
            .persistent()
            .get(&dep_list_key)
            .unwrap_or(Vec::new(&env));
        
        let mut found_dep = false;
        for i in 0..dependents.len() {
            if dependents.get(i) == Some(dependent.clone()) {
                found_dep = true;
                break;
            }
        }
        if !found_dep {
            dependents.push_back(dependent.clone());
            env.storage().persistent().set(&dep_list_key, &dependents);
        }

        // Log the guardian grant in audit trail - actions under guardian's address
        let audit_entry = audit::create_audit_entry(
            &env,
            guardian.clone(),
            dependent.clone(),
            None,
            AccessAction::GrantAccess,
            AccessResult::Success,
            Some(String::from_str(&env, "Guardian access granted")),
        );
        audit::add_audit_entry(&env, &audit_entry);
        events::publish_audit_log_entry(&env, &audit_entry);

        events::publish_guardian_access_granted(
            &env,
            dependent,
            guardian,
            scope,
            expires_at,
        );

        Ok(())
    }

    /// Revoke guardian access. Can be called by the dependent to revoke access,
    /// or automatically when expiry is reached.
    pub fn revoke_guardian_access(
        env: Env,
        dependent: Address,
        guardian: Address,
    ) -> Result<(), ContractError> {
        circuit_breaker::require_not_paused(&env, &circuit_breaker::PauseScope::Global)?;
        dependent.require_auth();

        let key = guardian_key(&dependent, &guardian);
        
        if let Some(mut relationship) = env.storage().persistent().get::<_, GuardianRelationship>(&key) {
            relationship.is_active = false;
            env.storage().persistent().set(&key, &relationship);

            // Log the revocation under guardian's address
            let audit_entry = audit::create_audit_entry(
                &env,
                guardian.clone(),
                dependent.clone(),
                None,
                AccessAction::RevokeAccess,
                AccessResult::Success,
                Some(String::from_str(&env, "Guardian access revoked")),
            );
            audit::add_audit_entry(&env, &audit_entry);
            events::publish_audit_log_entry(&env, &audit_entry);

            events::publish_guardian_access_revoked(&env, dependent, guardian);
            Ok(())
        } else {
            Err(ContractError::AccessDenied)
        }
    }

    /// Check if a guardian has active access to a dependent.
    /// Returns the guardian scope if access is active, None otherwise.
    pub fn check_guardian_access(
        env: Env,
        dependent: Address,
        guardian: Address,
    ) -> Option<GuardianScope> {
        let key = guardian_key(&dependent, &guardian);
        
        if let Some(relationship) = env.storage().persistent().get::<_, GuardianRelationship>(&key) {
            if !relationship.is_active {
                return None;
            }

            // Check expiry
            if let Some(expires_at) = relationship.expires_at {
                let now = env.ledger().timestamp();
                if now >= expires_at {
                    return None;
                }
            }

            return Some(relationship.scope);
        }

        None
    }

    /// List all guardians for a dependent
    pub fn get_guardians(env: Env, dependent: Address) -> Vec<Address> {
        let list_key = guardian_list_key(&dependent);
        env.storage()
            .persistent()
            .get(&list_key)
            .unwrap_or(Vec::new(&env))
    }

    /// List all dependents for a guardian
    pub fn get_dependents(env: Env, guardian: Address) -> Vec<Address> {
        let dep_list_key = dependent_list_key(&guardian);
        env.storage()
            .persistent()
            .get(&dep_list_key)
            .unwrap_or(Vec::new(&env))
    }

    /// Get detailed guardian relationship information
    pub fn get_guardian_relationship(
        env: Env,
        dependent: Address,
        guardian: Address,
    ) -> Option<GuardianRelationship> {
        let key = guardian_key(&dependent, &guardian);
        env.storage().persistent().get(&key)
    }

    /// Transfer guardian control - allows dependent to take over control when they reach adulthood.
    /// This revokes all guardian relationships for the dependent.
    pub fn transfer_control_from_guardians(
        env: Env,
        dependent: Address,
    ) -> Result<(), ContractError> {
        circuit_breaker::require_not_paused(&env, &circuit_breaker::PauseScope::Global)?;
        dependent.require_auth();

        let guardians = Self::get_guardians(env.clone(), dependent.clone());
        
        for i in 0..guardians.len() {
            if let Some(guardian) = guardians.get(i) {
                let key = guardian_key(&dependent, &guardian);
                
                if let Some(mut relationship) = env.storage().persistent().get::<_, GuardianRelationship>(&key) {
                    relationship.is_active = false;
                    env.storage().persistent().set(&key, &relationship);

                    // Log each guardian revocation under the guardian's address
                    let audit_entry = audit::create_audit_entry(
                        &env,
                        guardian.clone(),
                        dependent.clone(),
                        None,
                        AccessAction::RevokeAccess,
                        AccessResult::Success,
                        Some(String::from_str(&env, "Control transferred from guardian")),
                    );
                    audit::add_audit_entry(&env, &audit_entry);
                    events::publish_audit_log_entry(&env, &audit_entry);

                    events::publish_guardian_access_revoked(&env, dependent.clone(), guardian);
                }
            }
        }

        events::publish_guardian_control_transferred(&env, dependent);

        Ok(())
    }
}
