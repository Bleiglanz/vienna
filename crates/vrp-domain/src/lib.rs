//! VIENNA DISPATCH domain: types, evaluator, constraints, freeze, solver interface,
//! finisher and the built-in local search. No I/O.

pub mod edit;
pub mod error;
pub mod eval;
pub mod finisher;
pub mod pipeline;
pub mod plan;
pub mod rng;
pub mod search;
pub mod shift;
pub mod solver;
pub mod testkit;
pub mod types;

pub use edit::{EditOp, EntryLabel, ItemRef, apply_edit};
pub use error::{ConstraintError, DomainError};
pub use eval::{evaluate, evaluate_route, place_breaks};
pub use finisher::{LocalSearchSolver, finish, merge_trips};
pub use shift::{ShiftState, check_constraints, freeze};
pub use solver::{
    NullObserver, ProgressTick, SolveError, SolveMode, SolveObserver, SolveOutcome, SolveTask,
    SolverCapabilities, VrpSolver, check_scope,
};
pub use types::*;
