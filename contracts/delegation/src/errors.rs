use soroban_sdk::contracterror;

/// Typed failures returned by every fallible `DelegationContract` entry point.
#[contracterror]
#[derive(Copy, Clone, Debug, Eq, PartialEq)]
#[repr(u32)]
pub enum DelegationError {
    AlreadyInitialized = 1,
    TaskNotFound = 2,
    ExecutorNotRegistered = 3,
    TaskNotPending = 4,
    TaskNotAssigned = 5,
    NotAssignedExecutor = 6,
    DeadlinePassed = 7,
    TaskNotOverdue = 8,
    TaskFinalized = 9,
    InvalidCompletion = 10,
}
