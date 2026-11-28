use serde::{Deserialize, Serialize};
use thiserror::Error;
use ts_rs::TS;

#[derive(Clone, Debug, PartialEq, Eq, Error)]
pub enum DomainError {
    #[error("invalid plan: {0}")]
    InvalidPlan(String),
    #[error("unknown job {0}")]
    UnknownJob(String),
    #[error("unknown vehicle {0}")]
    UnknownVehicle(String),
    #[error("invalid freeze: {0}")]
    InvalidFreeze(String),
    #[error("invalid edit: {0}")]
    InvalidEdit(String),
    #[error(transparent)]
    Constraint(#[from] ConstraintError),
}

impl DomainError {
    pub const fn code(&self) -> &'static str {
        match self {
            Self::InvalidPlan(_) => "invalid_plan",
            Self::UnknownJob(_) | Self::UnknownVehicle(_) | Self::InvalidEdit(_) => "invalid_edit",
            Self::InvalidFreeze(_) => "invalid_freeze",
            Self::Constraint(_) => "constraint_violated",
        }
    }
}

/// A mid-shift or pin rule (K1–K5 of §5.3) that a plan breaks.
#[derive(Clone, Debug, PartialEq, Eq, Error, Serialize, Deserialize, TS)]
#[error("constraint {rule} violated (job {job_id:?}, vehicle {vehicle_id:?})")]
#[ts(export)]
pub struct ConstraintError {
    pub rule: String,
    pub job_id: Option<String>,
    pub vehicle_id: Option<String>,
}

impl ConstraintError {
    pub fn new(rule: &str, job_id: Option<&str>, vehicle_id: Option<&str>) -> Self {
        Self {
            rule: rule.to_owned(),
            job_id: job_id.map(str::to_owned),
            vehicle_id: vehicle_id.map(str::to_owned),
        }
    }
}
