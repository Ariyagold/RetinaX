#![no_std]

pub mod errors;
pub mod events;
pub mod executor;
pub mod task_queue;
pub mod verification;

pub use crate::errors::DelegationError;
use crate::task_queue::TaskStatus;
use soroban_sdk::{contract, contractimpl, symbol_short, Address, BytesN, Env, Symbol};

#[contract]
pub struct DelegationContract;

const ADMIN: Symbol = symbol_short!("ADMIN");

#[contractimpl]
impl DelegationContract {
    pub fn initialize(env: Env, admin: Address) -> Result<(), DelegationError> {
        if env.storage().instance().has(&ADMIN) {
            return Err(DelegationError::AlreadyInitialized);
        }
        env.storage().instance().set(&ADMIN, &admin);
        events::publish_initialized(&env, admin);
        Ok(())
    }

    pub fn submit_task(
        env: Env,
        creator: Address,
        input_data: BytesN<32>,
        priority: u32,
        deadline: u64,
    ) -> u64 {
        creator.require_auth();
        let task_id =
            task_queue::create_task(&env, creator.clone(), input_data, priority, deadline);
        events::publish_task_submitted(&env, task_id, creator);
        task_id
    }

    pub fn register_executor(env: Env, executor: Address) {
        executor.require_auth();
        executor::register_executor(&env, executor.clone());
        events::publish_executor_registered(&env, executor);
    }

    pub fn assign_task(env: Env, executor: Address, task_id: u64) -> Result<(), DelegationError> {
        executor.require_auth();

        if executor::get_executor(&env, executor.clone()).is_none() {
            return Err(DelegationError::ExecutorNotRegistered);
        }

        let mut task = task_queue::load_task(&env, task_id)?;
        if task.status != TaskStatus::Pending {
            return Err(DelegationError::TaskNotPending);
        }
        task_queue::require_before_deadline(&env, &task)?;
        task.executor = Some(executor.clone());
        task.status = TaskStatus::Assigned;
        task_queue::update_task(&env, task)?;

        events::publish_task_assigned(&env, task_id, executor);
        Ok(())
    }

    /// Permissionless: marks a `Pending` or `Assigned` task `Expired` once the
    /// ledger timestamp is past its deadline.
    pub fn expire_task(env: Env, task_id: u64) -> Result<(), DelegationError> {
        task_queue::expire_task(&env, task_id)?;
        events::publish_task_expired(&env, task_id);
        Ok(())
    }

    pub fn submit_result(
        env: Env,
        executor: Address,
        task_id: u64,
        result: BytesN<32>,
        proof: BytesN<32>,
    ) -> Result<(), DelegationError> {
        executor.require_auth();
        let mut task = task_queue::load_task(&env, task_id)?;
        if task.executor != Some(executor.clone()) {
            return Err(DelegationError::NotAssignedExecutor);
        }
        if task.status != TaskStatus::Assigned {
            return Err(DelegationError::TaskNotAssigned);
        }
        task_queue::require_before_deadline(&env, &task)?;

        let is_valid = verification::verify_execution_proof(
            &env,
            task.input_data.clone(),
            result.clone(),
            proof.clone(),
        );
        if is_valid {
            task.result = Some(result);
            task.proof = Some(proof);
            task.status = TaskStatus::Completed;

            if let Some(mut info) = executor::get_executor(&env, executor.clone()) {
                info.tasks_completed += 1;
                info.reputation += 1;
                executor::update_executor(&env, info);
            }
        } else {
            task.status = TaskStatus::Failed;
            executor::slash_executor(&env, executor.clone(), 10);
            events::publish_task_result_rejected(&env, task_id, executor.clone());
        }
        task_queue::update_task(&env, task)?;

        events::publish_task_result_submitted(&env, task_id, executor, is_valid);
        Ok(())
    }

    pub fn get_task(env: Env, task_id: u64) -> Option<task_queue::Task> {
        task_queue::get_task(&env, task_id)
    }

    pub fn get_executor_info(env: Env, executor: Address) -> Option<executor::ExecutorInfo> {
        executor::get_executor(&env, executor)
    }

    pub fn get_admin(env: Env) -> Option<Address> {
        env.storage().instance().get(&ADMIN)
    }
}

#[cfg(test)]
mod test;
