//! Shift state, constraints K1–K5 and `freeze` (§5.3).

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::error::{ConstraintError, DomainError};
use crate::eval::evaluate;
use crate::types::{Plan, Problem, RouteItem, Seconds};

#[derive(Clone, Debug, PartialEq, Eq, Default, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct ShiftState {
    pub frozen_at: Option<Seconds>,
    /// `vehicle_id` → locked prefix of its route.
    pub locked: BTreeMap<String, Vec<RouteItem>>,
    /// `job_id` → `vehicle_id`: the goods are on that truck.
    pub onboard: BTreeMap<String, String>,
    /// `vehicle_id` → breakdown time.
    pub disabled: BTreeMap<String, Seconds>,
    /// `job_id` → `vehicle_id` (user pin).
    pub pinned: BTreeMap<String, String>,
}

impl ShiftState {
    pub fn prefix_len(&self, vehicle_id: &str) -> usize {
        self.locked.get(vehicle_id).map_or(0, Vec::len)
    }

    pub fn is_locked(&self, vehicle_id: &str, index: usize) -> bool {
        index < self.prefix_len(vehicle_id)
    }
}

/// Checks K3/K4/K5 for one route (K1/K2 are checked by [`check_constraints`]).
/// `delivery_nonzero(job)` and the maps come from the problem and shift.
pub fn check_route_rules(
    p: &Problem,
    vehicle_id: &str,
    items: &[RouteItem],
    shift: &ShiftState,
) -> Result<(), ConstraintError> {
    let plen = shift.prefix_len(vehicle_id).min(items.len());
    let prefix_ends_with_reload = plen > 0 && items[plen - 1] == RouteItem::Reload;
    let mut reload_seen = prefix_ends_with_reload;
    for (idx, item) in items.iter().enumerate() {
        let RouteItem::Stop { job_id } = item else {
            if idx >= plen && *item == RouteItem::Reload {
                reload_seen = true;
            }
            continue;
        };
        if let Some(pv) = shift.pinned.get(job_id)
            && pv != vehicle_id
        {
            return Err(ConstraintError::new("K5", Some(job_id), Some(pv)));
        }
        if idx < plen {
            continue;
        }
        if let Some(ov) = shift.onboard.get(job_id) {
            if ov != vehicle_id || reload_seen {
                return Err(ConstraintError::new("K3", Some(job_id), Some(ov)));
            }
            continue;
        }
        let fresh = p
            .jobs
            .iter()
            .find(|j| &j.id == job_id)
            .is_some_and(|j| !j.delivery.is_zero());
        if fresh && plen > 0 && !reload_seen {
            return Err(ConstraintError::new("K4", Some(job_id), Some(vehicle_id)));
        }
    }
    Ok(())
}

pub fn check_constraints(p: &Problem, plan: &Plan, shift: &ShiftState) -> Result<(), ConstraintError> {
    for r in &plan.routes {
        // K1
        if let Some(prefix) = shift.locked.get(&r.vehicle_id)
            && (r.items.len() < prefix.len() || r.items[..prefix.len()] != prefix[..])
        {
            let job = prefix
                .iter()
                .zip(&r.items)
                .find(|(a, b)| a != b)
                .and_then(|(a, _)| a.job_id());
            let job = job.or_else(|| prefix.get(r.items.len()).and_then(RouteItem::job_id));
            return Err(ConstraintError::new("K1", job, Some(&r.vehicle_id)));
        }
        // K2
        if shift.disabled.contains_key(&r.vehicle_id) {
            let prefix_len = shift.prefix_len(&r.vehicle_id);
            if r.items.len() != prefix_len {
                let job = r
                    .items
                    .get(prefix_len..)
                    .and_then(|s| s.iter().find_map(RouteItem::job_id));
                return Err(ConstraintError::new("K2", job, Some(&r.vehicle_id)));
            }
        }
        check_route_rules(p, &r.vehicle_id, &r.items, shift)?;
    }
    // K3 / K5 for jobs that are not on a route at all, or on no route of their vehicle.
    for (job, v) in &shift.onboard {
        if plan.vehicle_of(job) != Some(v.as_str()) {
            return Err(ConstraintError::new("K3", Some(job), Some(v)));
        }
    }
    for (job, v) in &shift.pinned {
        if plan.vehicle_of(job) != Some(v.as_str()) {
            return Err(ConstraintError::new("K5", Some(job), Some(v)));
        }
    }
    Ok(())
}

/// `freeze(problem, plan, shift, at, breakdown)` (§5.3).
#[allow(clippy::too_many_lines)] // the six numbered cases of §5.3 read best in sequence
pub fn freeze(
    p: &Problem,
    plan: &Plan,
    shift: &ShiftState,
    at: Seconds,
    breakdown: Option<&str>,
) -> Result<(Plan, ShiftState), DomainError> {
    if let Some(f) = shift.frozen_at
        && at < f
    {
        return Err(DomainError::InvalidFreeze(format!(
            "{at} is before the current freeze time {f}"
        )));
    }
    let span_start = p.vehicles.iter().map(|v| v.shift.start).min().unwrap_or(0);
    let span_end = p.vehicles.iter().map(|v| v.shift.end).max().unwrap_or(0);
    if at < span_start || at > span_end {
        return Err(DomainError::InvalidFreeze(format!(
            "{at} is outside the shift span"
        )));
    }
    if let Some(b) = breakdown {
        if !p.vehicles.iter().any(|v| v.id == b) {
            return Err(DomainError::UnknownVehicle(b.to_owned()));
        }
        if shift.disabled.contains_key(b) {
            return Err(DomainError::InvalidFreeze(format!(
                "{b} is already out of service"
            )));
        }
    }
    let e = evaluate(p, plan, shift);
    let mut plan = plan.clone();
    let mut next = shift.clone();

    for (ri, er) in e.routes.iter().enumerate() {
        let vid = er.vehicle_id.clone();
        if shift.disabled.contains_key(&vid) {
            continue;
        }
        let n0 = shift.prefix_len(&vid);
        let route = &mut plan.routes[ri];
        let len = route.items.len();
        let is_breakdown = breakdown == Some(vid.as_str());

        if is_breakdown {
            // 4. Breakdown vehicle.
            let n = er.activities.iter().take_while(|a| a.start <= at).count();
            let keep = n.max(n0).min(len);
            let rest: Vec<RouteItem> = route.items.split_off(keep);
            for it in rest {
                if let RouteItem::Stop { job_id } = it {
                    plan.unassigned.push(job_id);
                }
            }
            set_prefix(&mut next, &vid, &route.items);
            next.disabled.insert(vid.clone(), at);
            next.onboard.retain(|_, v| *v != vid);
            next.pinned.retain(|_, v| *v != vid);
            continue;
        }
        if !er.used {
            continue;
        }
        if er.back <= at {
            // 1. Finished.
            if route.items.last() != Some(&RouteItem::Reload) {
                route.items.push(RouteItem::Reload);
            }
            set_prefix(&mut next, &vid, &route.items);
        } else if er.depart > at {
            // 2. Not departed: prefix unchanged.
        } else {
            // 3. On the road.
            let mut n = er.activities.iter().take_while(|a| a.arrival <= at).count();
            if n < len && (n == 0 || er.activities[n - 1].end <= at) {
                n += 1;
            }
            let keep = n.max(n0).min(len);
            set_prefix(&mut next, &vid, &route.items[..keep]);
        }
    }

    // 5. Onboard.
    for r in &plan.routes {
        if next.disabled.contains_key(&r.vehicle_id) {
            continue;
        }
        let locked_len = next.prefix_len(&r.vehicle_id);
        // drop entries of now-locked stops
        for it in &r.items[..locked_len] {
            if let Some(j) = it.job_id() {
                next.onboard.remove(j);
            }
        }
        if locked_len == 0 || r.items[locked_len - 1] == RouteItem::Reload {
            continue;
        }
        for it in &r.items[locked_len..] {
            match it {
                RouteItem::Reload => break,
                RouteItem::Stop { job_id } => {
                    let fresh = p
                        .jobs
                        .iter()
                        .find(|j| &j.id == job_id)
                        .is_some_and(|j| !j.delivery.is_zero());
                    if fresh {
                        next.onboard.insert(job_id.clone(), r.vehicle_id.clone());
                    }
                }
                RouteItem::Break => {}
            }
        }
    }
    // 6.
    next.frozen_at = Some(at);
    Ok((plan, next))
}

fn set_prefix(shift: &mut ShiftState, vid: &str, items: &[RouteItem]) {
    if items.is_empty() {
        shift.locked.remove(vid);
    } else {
        shift.locked.insert(vid.to_owned(), items.to_vec());
    }
}
