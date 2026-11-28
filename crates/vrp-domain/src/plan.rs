//! `Plan::validate` and `Plan::normalize` (§5.1).

use std::collections::HashSet;

use crate::error::DomainError;
use crate::eval::It;
use crate::shift::ShiftState;
use crate::types::{Plan, Problem, RouteItem, RoutePlan};

impl Plan {
    /// A plan with one empty route per vehicle and every job unassigned.
    pub fn empty(p: &Problem) -> Self {
        Self {
            routes: p
                .vehicles
                .iter()
                .map(|v| RoutePlan {
                    vehicle_id: v.id.clone(),
                    items: Vec::new(),
                })
                .collect(),
            unassigned: p.jobs.iter().map(|j| j.id.clone()).collect(),
        }
    }

    pub fn route(&self, vehicle_id: &str) -> Option<&RoutePlan> {
        self.routes.iter().find(|r| r.vehicle_id == vehicle_id)
    }

    pub fn route_mut(&mut self, vehicle_id: &str) -> Option<&mut RoutePlan> {
        self.routes.iter_mut().find(|r| r.vehicle_id == vehicle_id)
    }

    /// Vehicle the job is on, or `None` when unassigned / unknown.
    pub fn vehicle_of(&self, job_id: &str) -> Option<&str> {
        self.routes
            .iter()
            .find(|r| r.items.iter().any(|i| i.job_id() == Some(job_id)))
            .map(|r| r.vehicle_id.as_str())
    }

    pub fn validate(&self, p: &Problem) -> Result<(), DomainError> {
        // 1. one route per vehicle, in order
        if self.routes.len() != p.vehicles.len() {
            return Err(DomainError::InvalidPlan(format!(
                "expected {} routes, got {}",
                p.vehicles.len(),
                self.routes.len()
            )));
        }
        for (r, v) in self.routes.iter().zip(&p.vehicles) {
            if r.vehicle_id != v.id {
                return Err(DomainError::InvalidPlan(format!(
                    "route for {} where {} was expected",
                    r.vehicle_id, v.id
                )));
            }
        }
        // 2. every job exactly once
        let known: HashSet<&str> = p.jobs.iter().map(|j| j.id.as_str()).collect();
        let mut seen: HashSet<&str> = HashSet::new();
        let all = self
            .routes
            .iter()
            .flat_map(|r| r.items.iter().filter_map(RouteItem::job_id));
        for id in all.chain(self.unassigned.iter().map(String::as_str)) {
            if !known.contains(id) {
                return Err(DomainError::UnknownJob(id.to_owned()));
            }
            if !seen.insert(id) {
                return Err(DomainError::InvalidPlan(format!("job {id} appears twice")));
            }
        }
        if seen.len() != known.len() {
            let missing = p
                .jobs
                .iter()
                .find(|j| !seen.contains(j.id.as_str()))
                .map_or("?", |j| &j.id);
            return Err(DomainError::InvalidPlan(format!("job {missing} is missing")));
        }
        for (r, v) in self.routes.iter().zip(&p.vehicles) {
            // 3. reload placement
            if r.items.first() == Some(&RouteItem::Reload) {
                return Err(DomainError::InvalidPlan(format!(
                    "{}: route starts with a reload",
                    r.vehicle_id
                )));
            }
            if r.items
                .windows(2)
                .any(|w| w[0] == RouteItem::Reload && w[1] == RouteItem::Reload)
            {
                return Err(DomainError::InvalidPlan(format!(
                    "{}: two adjacent reloads",
                    r.vehicle_id
                )));
            }
            // 4. trips
            let trips = trip_count(&r.items);
            if trips > usize::from(v.max_trips) {
                return Err(DomainError::InvalidPlan(format!(
                    "{}: {trips} trips exceed the maximum of {}",
                    r.vehicle_id, v.max_trips
                )));
            }
            // 5. breaks
            if r.items.iter().filter(|i| **i == RouteItem::Break).count() > 2 {
                return Err(DomainError::InvalidPlan(format!(
                    "{}: more than two breaks",
                    r.vehicle_id
                )));
            }
        }
        Ok(())
    }

    /// Removes reloads that close a trip without stops, and trailing reloads,
    /// unless they are part of a locked prefix.
    pub fn normalize(&mut self, shift: &ShiftState) {
        for r in &mut self.routes {
            let plen = shift.locked.get(&r.vehicle_id).map_or(0, Vec::len);
            r.items = normalize_items(
                &r.items,
                plen,
                |i| matches!(i, RouteItem::Reload),
                |i| matches!(i, RouteItem::Stop { .. }),
            );
        }
    }
}

/// Trips = reloads + 1, a trailing reload not counted; 0 for an empty route.
pub fn trip_count(items: &[RouteItem]) -> usize {
    if items.is_empty() {
        return 0;
    }
    let reloads = items.iter().filter(|i| **i == RouteItem::Reload).count();
    reloads + 1 - usize::from(items.last() == Some(&RouteItem::Reload))
}

pub fn trip_count_its(items: &[It]) -> usize {
    if items.is_empty() {
        return 0;
    }
    let reloads = items.iter().filter(|i| **i == It::Reload).count();
    reloads + 1 - usize::from(items.last() == Some(&It::Reload))
}

/// Shared normalisation over any item type.
pub fn normalize_items<T: Clone>(
    items: &[T],
    plen: usize,
    is_reload: impl Fn(&T) -> bool,
    is_stop: impl Fn(&T) -> bool,
) -> Vec<T> {
    let plen = plen.min(items.len());
    let mut out: Vec<T> = Vec::with_capacity(items.len());
    let mut stops_in_trip = 0usize;
    for (i, it) in items.iter().enumerate() {
        if i < plen {
            if is_reload(it) {
                stops_in_trip = 0;
            } else if is_stop(it) {
                stops_in_trip += 1;
            }
            out.push(it.clone());
            continue;
        }
        if is_reload(it) {
            // A reload that closes a trip without stops is useless.
            if stops_in_trip == 0 {
                continue;
            }
            stops_in_trip = 0;
            out.push(it.clone());
        } else {
            if is_stop(it) {
                stops_in_trip += 1;
            }
            out.push(it.clone());
        }
    }
    // Trailing reloads (no stop after them) are removed unless locked.
    while out.len() > plen {
        let last_reload_idx = out.iter().rposition(&is_reload);
        match last_reload_idx {
            Some(ri) if ri >= plen && !out[ri + 1..].iter().any(&is_stop) => {
                out.remove(ri);
            }
            _ => break,
        }
    }
    out
}

pub fn normalize_its(items: &[It], plen: usize) -> Vec<It> {
    normalize_items(items, plen, |i| *i == It::Reload, |i| matches!(i, It::Stop(_)))
}
