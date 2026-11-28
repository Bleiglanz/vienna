//! Manual edit operations (§5.5 `EditOp`). Pure: plan + shift in, plan + shift + label out.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::error::DomainError;
use crate::eval::place_breaks;
use crate::shift::{ShiftState, check_constraints};
use crate::types::{Plan, Problem, RouteItem};

/// `vehicle_id == None` = index into `unassigned`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct ItemRef {
    pub vehicle_id: Option<String>,
    pub index: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "op", rename_all = "snake_case")]
#[ts(export)]
pub enum EditOp {
    MoveItem {
        from: ItemRef,
        to_vehicle_id: Option<String>,
        to_index: u32,
        to_new_trip: bool,
    },
    InsertBreak {
        vehicle_id: String,
        index: u32,
    },
    InsertReload {
        vehicle_id: String,
        index: u32,
    },
    /// Break or Reload only.
    RemoveItem {
        vehicle_id: String,
        index: u32,
    },
    AutoBreaks {
        vehicle_id: String,
    },
    /// To the vehicle it is on; 422 if unassigned.
    Pin {
        job_id: String,
    },
    Unpin {
        job_id: String,
    },
}

/// History entry label, rendered by the client (Appendix F).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct EntryLabel {
    pub key: String,
    pub args: BTreeMap<String, String>,
}

impl EntryLabel {
    pub fn new(key: &str, args: &[(&str, &str)]) -> Self {
        Self {
            key: key.to_owned(),
            args: args
                .iter()
                .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
                .collect(),
        }
    }
}

fn idx(i: u32) -> usize {
    usize::try_from(i).unwrap_or(usize::MAX)
}

fn route_mut<'p>(plan: &'p mut Plan, vid: &str) -> Result<&'p mut Vec<RouteItem>, DomainError> {
    plan.route_mut(vid)
        .map(|r| &mut r.items)
        .ok_or_else(|| DomainError::UnknownVehicle(vid.to_owned()))
}

/// Applies `op`: edit → `normalize` → `validate` → `check_constraints`.
pub fn apply_edit(
    p: &Problem,
    plan: &Plan,
    shift: &ShiftState,
    op: &EditOp,
) -> Result<(Plan, ShiftState, EntryLabel), DomainError> {
    let mut plan = plan.clone();
    let mut shift = shift.clone();
    let label = match op {
        EditOp::MoveItem {
            from,
            to_vehicle_id,
            to_index,
            to_new_trip,
        } => move_item(
            &mut plan,
            &shift,
            from,
            to_vehicle_id.as_deref(),
            idx(*to_index),
            *to_new_trip,
        )?,
        EditOp::InsertBreak { vehicle_id, index } => {
            let items = route_mut(&mut plan, vehicle_id)?;
            let i = idx(*index).min(items.len());
            items.insert(i, RouteItem::Break);
            EntryLabel::new("break_added", &[("vehicle", vehicle_id)])
        }
        EditOp::InsertReload { vehicle_id, index } => {
            let items = route_mut(&mut plan, vehicle_id)?;
            let i = idx(*index).min(items.len());
            items.insert(i, RouteItem::Reload);
            EntryLabel::new("reload_added", &[("vehicle", vehicle_id)])
        }
        EditOp::RemoveItem { vehicle_id, index } => {
            let items = route_mut(&mut plan, vehicle_id)?;
            let i = idx(*index);
            match items.get(i) {
                Some(RouteItem::Break | RouteItem::Reload) => {
                    items.remove(i);
                }
                Some(RouteItem::Stop { .. }) => {
                    return Err(DomainError::InvalidEdit(
                        "only breaks and reloads can be removed".into(),
                    ));
                }
                None => return Err(DomainError::InvalidEdit(format!("no item at index {i}"))),
            }
            EntryLabel::new("item_removed", &[("vehicle", vehicle_id)])
        }
        EditOp::AutoBreaks { vehicle_id } => {
            let current = plan
                .route(vehicle_id)
                .ok_or_else(|| DomainError::UnknownVehicle(vehicle_id.clone()))?;
            let items = place_breaks(p, vehicle_id, &current.items, &shift);
            *route_mut(&mut plan, vehicle_id)? = items;
            EntryLabel::new("break_added", &[("vehicle", vehicle_id)])
        }
        EditOp::Pin { job_id } => {
            let v = plan
                .vehicle_of(job_id)
                .ok_or_else(|| DomainError::InvalidEdit(format!("{job_id} is not on a vehicle")))?
                .to_owned();
            shift.pinned.insert(job_id.clone(), v);
            EntryLabel::new("pin", &[("job", job_id)])
        }
        EditOp::Unpin { job_id } => {
            if shift.pinned.remove(job_id).is_none() {
                return Err(DomainError::InvalidEdit(format!("{job_id} is not pinned")));
            }
            EntryLabel::new("unpin", &[("job", job_id)])
        }
    };
    plan.normalize(&shift);
    plan.validate(p)?;
    check_constraints(p, &plan, &shift)?;
    Ok((plan, shift, label))
}

fn move_item(
    plan: &mut Plan,
    shift: &ShiftState,
    from: &ItemRef,
    to_vehicle: Option<&str>,
    to_index: usize,
    to_new_trip: bool,
) -> Result<EntryLabel, DomainError> {
    // (1) remove
    let item = if let Some(v) = &from.vehicle_id {
        {
            if shift.is_locked(v, idx(from.index)) {
                let items = &plan
                    .route(v)
                    .ok_or_else(|| DomainError::UnknownVehicle(v.clone()))?
                    .items;
                let job = items.get(idx(from.index)).and_then(RouteItem::job_id);
                return Err(crate::error::ConstraintError::new("K1", job, Some(v)).into());
            }
            let items = route_mut(plan, v)?;
            if idx(from.index) >= items.len() {
                return Err(DomainError::InvalidEdit(format!(
                    "no item at index {}",
                    from.index
                )));
            }
            items.remove(idx(from.index))
        }
    } else {
        if idx(from.index) >= plan.unassigned.len() {
            return Err(DomainError::InvalidEdit(format!(
                "no unassigned job at index {}",
                from.index
            )));
        }
        RouteItem::Stop {
            job_id: plan.unassigned.remove(idx(from.index)),
        }
    };
    // (5) breaks and reloads stay in their route
    if !matches!(item, RouteItem::Stop { .. }) && (to_vehicle != from.vehicle_id.as_deref() || to_new_trip) {
        return Err(DomainError::InvalidEdit(
            "breaks and reloads move only within their tour".into(),
        ));
    }
    let job = item.job_id().unwrap_or_default().to_owned();
    let kind = match item {
        RouteItem::Stop { .. } => "stop",
        RouteItem::Break => "break",
        RouteItem::Reload => "reload",
    };
    let Some(target) = to_vehicle else {
        // (2) to the pool
        plan.unassigned.push(job.clone());
        return Ok(EntryLabel::new("unassign", &[("job", &job)]));
    };
    let items = route_mut(plan, target)?;
    if to_new_trip {
        // (3)
        items.push(RouteItem::Reload);
        items.push(item);
        return Ok(EntryLabel::new("new_trip", &[("job", &job), ("vehicle", target)]));
    }
    // (4) index counted after removal, clamped
    let i = to_index.min(items.len());
    items.insert(i, item);
    if kind == "stop" {
        Ok(EntryLabel::new("move", &[("job", &job), ("vehicle", target)]))
    } else {
        Ok(EntryLabel::new(
            "item_moved",
            &[("vehicle", target), ("item", kind)],
        ))
    }
}
