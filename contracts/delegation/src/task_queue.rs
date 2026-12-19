use crate::DelegationError;
use soroban_sdk::{contracttype, symbol_short, Address, BytesN, Env, Symbol};

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum TaskStatus {
    Pending = 0,
    Assigned = 1,
    Completed = 2,
    Failed = 3,
    Slushed = 4,
    Expired = 5,
}

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Task {
    pub id: u64,
    pub creator: Address,
    pub executor: Option<Address>,
    pub input_data: BytesN<32>,     // Hash of input data or small input
    pub result: Option<BytesN<32>>, // Hash of result
    pub proof: Option<BytesN<32>>,  // Hash of execution proof
    pub status: TaskStatus,
    pub priority: u32,
    /// Absolute ledger timestamp (seconds). Work is accepted while
    /// `now <= deadline`; the task is overdue once `now > deadline`.
    pub deadline: u64,
}

const TASK_COUNTER: Symbol = symbol_short!("TASK_CTR");
const TASKS: Symbol = symbol_short!("TASKS");

pub fn next_task_id(env: &Env) -> u64 {
    let mut id: u64 = env.storage().instance().get(&TASK_COUNTER).unwrap_or(0);
    id += 1;
    env.storage().instance().set(&TASK_COUNTER, &id);
    id
}

pub fn create_task(
    env: &Env,
    creator: Address,
    input_data: BytesN<32>,
    priority: u32,
    deadline: u64,
) -> u64 {
    let id = next_task_id(env);
    let task = Task {
        id,
        creator,
        executor: None,
        input_data,
        result: None,
        proof: None,
        status: TaskStatus::Pending,
        priority,
        deadline,
    };
    env.storage().persistent().set(&(TASKS, id), &task);
    id
}

pub fn get_task(env: &Env, id: u64) -> Option<Task> {
    env.storage().persistent().get(&(TASKS, id))
}

pub fn load_task(env: &Env, id: u64) -> Result<Task, DelegationError> {
    get_task(env, id).ok_or(DelegationError::TaskNotFound)
}

fn is_overdue(env: &Env, task: &Task) -> bool {
    env.ledger().timestamp() > task.deadline
}

pub fn require_before_deadline(env: &Env, task: &Task) -> Result<(), DelegationError> {
    if is_overdue(env, task) {
        return Err(DelegationError::DeadlinePassed);
    }
    Ok(())
}

pub fn expire_task(env: &Env, id: u64) -> Result<(), DelegationError> {
    let mut task = load_task(env, id)?;
    if !matches!(task.status, TaskStatus::Pending | TaskStatus::Assigned) {
        return Err(DelegationError::TaskFinalized);
    }
    if !is_overdue(env, &task) {
        return Err(DelegationError::TaskNotOverdue);
    }
    task.status = TaskStatus::Expired;
    update_task(env, task)
}

pub fn update_task(env: &Env, task: Task) -> Result<(), DelegationError> {
    if task.status == TaskStatus::Completed {
        let (Some(result), Some(proof)) = (task.result.as_ref(), task.proof.as_ref()) else {
            return Err(DelegationError::InvalidCompletion);
        };
        if !crate::verification::verify_execution_proof(
            env,
            task.input_data.clone(),
            result.clone(),
            proof.clone(),
        ) {
            return Err(DelegationError::InvalidCompletion);
        }
    }
    env.storage().persistent().set(&(TASKS, task.id), &task);
    Ok(())
}
