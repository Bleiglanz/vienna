//! Shared search machinery: scope, per-job placement rules (K3–K5), a trip-structured
//! state, cheapest insertion and a first-improvement local search with perturbation.
//!
//! Everything is evaluated through [`eval_core`], i.e. the same code as `evaluate()`.

use std::ops::ControlFlow;
use std::time::Instant;

use crate::eval::{It, Lookup, RouteCtx, Summary, eval_core, place_breaks_its};
use crate::plan::{normalize_its, trip_count_its};
use crate::rng::SplitMix64;
use crate::shift::ShiftState;
use crate::solver::{ProgressTick, SolveObserver, SolveTask};
use crate::types::{Plan, Problem, RoutePlan};

pub const UNASSIGNED_PENALTY: f64 = 10_000.0;
const EPS: f64 = 1e-6;

/// Static view of a task: who may move where.
#[derive(Debug)]
pub struct Search<'a> {
    pub p: &'a Problem,
    pub lk: Lookup,
    pub shift: &'a ShiftState,
    pub ctx: Vec<RouteCtx>,
    pub prefix: Vec<Vec<It>>,
    /// Prefix non-empty and not ending with a reload: the vehicle is out on a trip.
    pub mid_trip: Vec<bool>,
    pub free: Vec<usize>,
    pub is_free: Vec<bool>,
    pub onboard: Vec<Option<usize>>,
    pub pinned: Vec<Option<usize>>,
    pub fresh: Vec<bool>,
    pub reseq: bool,
}

/// Trip-structured search state. `trips[v]` is meaningful for free vehicles only:
/// `trips[v][0]` continues the prefix (or is the first trip), later trips follow a reload.
#[derive(Clone, Debug)]
pub struct State {
    pub trips: Vec<Vec<Vec<usize>>>,
    pub items: Vec<Vec<It>>,
    pub sums: Vec<Summary>,
    pub unassigned: Vec<usize>,
}

impl State {
    #[allow(clippy::cast_precision_loss)] // a handful of jobs
    pub fn score(&self) -> f64 {
        self.sums.iter().map(Summary::score).sum::<f64>() + UNASSIGNED_PENALTY * self.unassigned.len() as f64
    }

    pub fn total_cost(&self) -> f64 {
        self.sums.iter().map(|s| s.cost).sum()
    }

    pub fn violations(&self) -> u32 {
        self.sums.iter().map(|s| s.violations).sum()
    }

    pub fn vehicles_used(&self) -> u32 {
        u32::try_from(self.sums.iter().filter(|s| s.used).count()).unwrap_or(0)
    }
}

/// Iteration / time budget plus observer plumbing.
pub struct Budget<'o> {
    start: Option<Instant>,
    deadline: Option<Instant>,
    max_iter: Option<u64>,
    pub iters: u64,
    obs: &'o dyn SolveObserver,
    last_progress: Option<Instant>,
    last_incumbent: Option<Instant>,
    pub generation: u32,
    stopped: bool,
}

impl std::fmt::Debug for Budget<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Budget")
            .field("iters", &self.iters)
            .field("generation", &self.generation)
            .finish()
    }
}

impl<'o> Budget<'o> {
    /// Deterministic budgets never read the clock.
    pub fn new(deadline: Option<Instant>, max_iter: Option<u64>, obs: &'o dyn SolveObserver) -> Self {
        let clock = deadline.is_some();
        Self {
            start: clock.then(Instant::now),
            deadline,
            max_iter,
            iters: 0,
            obs,
            last_progress: None,
            last_incumbent: None,
            generation: 0,
            stopped: false,
        }
    }

    pub fn elapsed_ms(&self) -> u32 {
        self.start
            .map_or(0, |s| u32::try_from(s.elapsed().as_millis()).unwrap_or(u32::MAX))
    }

    pub const fn stopped(&self) -> bool {
        self.stopped
    }

    pub fn remaining_ms(&self) -> u64 {
        self.deadline.map_or(u64::MAX, |d| {
            u64::try_from(d.saturating_duration_since(Instant::now()).as_millis()).unwrap_or(u64::MAX)
        })
    }

    /// Count one evaluation; `false` once the budget is exhausted or cancelled.
    pub fn tick(&mut self) -> bool {
        if self.stopped {
            return false;
        }
        self.iters += 1;
        if let Some(m) = self.max_iter
            && self.iters >= m
        {
            self.stopped = true;
        }
        if self.iters.is_multiple_of(32)
            && let Some(d) = self.deadline
            && Instant::now() >= d
        {
            self.stopped = true;
        }
        !self.stopped
    }

    fn progress(&mut self, st: &State) {
        let due = match (self.deadline, self.last_progress) {
            (None, _) => self.generation.is_multiple_of(50),
            (Some(_), None) => true,
            (Some(_), Some(l)) => l.elapsed().as_millis() >= 100,
        };
        if !due {
            return;
        }
        if self.deadline.is_some() {
            self.last_progress = Some(Instant::now());
        }
        let tick = ProgressTick {
            generation: self.generation,
            elapsed_ms: self.elapsed_ms(),
            best_cost: st.total_cost(),
            unassigned_count: u32::try_from(st.unassigned.len()).unwrap_or(0),
            vehicles_used: st.vehicles_used(),
        };
        if self.obs.on_progress(tick) == ControlFlow::Break(()) {
            self.stopped = true;
        }
    }

    fn incumbent(&mut self, s: &Search<'_>, st: &State) {
        if self.deadline.is_none() {
            return;
        }
        if self.last_incumbent.is_some_and(|l| l.elapsed().as_millis() < 50) {
            return;
        }
        self.last_incumbent = Some(Instant::now());
        self.obs.on_incumbent(&s.to_plan(st));
    }
}

impl<'a> Search<'a> {
    pub fn new(task: &'a SolveTask) -> Self {
        Self::with(
            &task.problem,
            &task.shift,
            &task.free_vehicles(),
            task.mode.is_resequence(),
        )
    }

    pub fn with(p: &'a Problem, shift: &'a ShiftState, free: &[usize], reseq: bool) -> Self {
        let lk = Lookup::new(p);
        let n = p.vehicles.len();
        let ctx: Vec<RouteCtx> = p.vehicles.iter().map(|v| RouteCtx::of(shift, &v.id)).collect();
        let prefix: Vec<Vec<It>> = p
            .vehicles
            .iter()
            .map(|v| shift.locked.get(&v.id).map_or_else(Vec::new, |x| lk.to_its(x)))
            .collect();
        let mid_trip = prefix
            .iter()
            .map(|x| !x.is_empty() && x.last() != Some(&It::Reload))
            .collect();
        let mut is_free = vec![false; n];
        for &v in free {
            is_free[v] = true;
        }
        let vix = |id: &String| lk.vehicles.get(id).copied();
        let mut onboard = vec![None; p.jobs.len()];
        let mut pinned = vec![None; p.jobs.len()];
        for (j, v) in &shift.onboard {
            if let Some(&ji) = lk.jobs.get(j) {
                onboard[ji] = vix(v);
            }
        }
        for (j, v) in &shift.pinned {
            if let Some(&ji) = lk.jobs.get(j) {
                pinned[ji] = vix(v);
            }
        }
        let fresh = p.jobs.iter().map(|j| !j.delivery.is_zero()).collect();
        Self {
            p,
            lk,
            shift,
            ctx,
            prefix,
            mid_trip,
            free: free.to_vec(),
            is_free,
            onboard,
            pinned,
            fresh,
            reseq,
        }
    }

    /// May job `j` sit in trip `k` of vehicle `v`? (K3, K4, K5 and scope.)
    pub fn allowed(&self, j: usize, v: usize, k: usize) -> bool {
        if !self.is_free[v] {
            return false;
        }
        if let Some(w) = self.pinned[j]
            && w != v
        {
            return false;
        }
        if let Some(w) = self.onboard[j] {
            return w == v && k == 0 && self.mid_trip[v];
        }
        !(self.fresh[j] && self.mid_trip[v] && k == 0)
    }

    /// Must the job stay assigned (pinned or on board)?
    pub fn must_assign(&self, j: usize) -> bool {
        self.pinned[j].is_some() || self.onboard[j].is_some()
    }

    pub fn eval(&self, v: usize, items: &[It]) -> Summary {
        eval_core(self.p, &self.lk, v, items, self.ctx[v], false).0
    }

    /// Items of vehicle `v` from a trip structure; `None` if it exceeds `max_trips`.
    pub fn build(&self, v: usize, trips: &[Vec<usize>]) -> Option<(Vec<It>, Summary)> {
        let mut its = self.prefix[v].clone();
        for (k, t) in trips.iter().enumerate() {
            if k > 0 {
                its.push(It::Reload);
            }
            its.extend(t.iter().map(|&j| It::Stop(j)));
        }
        let plen = self.ctx[v].plen;
        let its = normalize_its(&its, plen);
        let its = place_breaks_its(self.p, &self.lk, v, &its, self.ctx[v]);
        if trip_count_its(&its) > usize::from(self.p.vehicles[v].max_trips) {
            return None;
        }
        let s = self.eval(v, &its);
        Some((its, s))
    }

    fn canon(&self, v: usize, trips: &mut Vec<Vec<usize>>) {
        let mut k = 1;
        while k < trips.len() {
            if trips[k].is_empty() {
                trips.remove(k);
            } else {
                k += 1;
            }
        }
        if !self.mid_trip[v] && trips.len() > 1 && trips[0].is_empty() {
            trips.remove(0);
        }
        if trips.is_empty() {
            trips.push(Vec::new());
        }
    }

    /// State from a plan. Free routes keep their items until touched.
    pub fn state_from(&self, plan: &Plan) -> State {
        let n = self.p.vehicles.len();
        let mut trips = vec![vec![Vec::new()]; n];
        let mut items = vec![Vec::new(); n];
        let mut sums = vec![Summary::default(); n];
        for (v, r) in plan.routes.iter().enumerate().take(n) {
            let its = self.lk.to_its(&r.items);
            let locked_len = self.ctx[v].plen.min(its.len());
            let mut t: Vec<Vec<usize>> = vec![Vec::new()];
            for it in &its[locked_len..] {
                match it {
                    It::Stop(j) => {
                        if let Some(last) = t.last_mut() {
                            last.push(*j);
                        }
                    }
                    It::Reload => t.push(Vec::new()),
                    It::Break => {}
                }
            }
            self.canon(v, &mut t);
            sums[v] = self.eval(v, &its);
            trips[v] = t;
            items[v] = its;
        }
        let unassigned = plan
            .unassigned
            .iter()
            .filter_map(|j| self.lk.jobs.get(j).copied())
            .collect();
        State {
            trips,
            items,
            sums,
            unassigned,
        }
    }

    pub fn to_plan(&self, st: &State) -> Plan {
        Plan {
            routes: self
                .p
                .vehicles
                .iter()
                .enumerate()
                .map(|(v, veh)| RoutePlan {
                    vehicle_id: veh.id.clone(),
                    items: crate::eval::to_route_items(self.p, &st.items[v]),
                })
                .collect(),
            unassigned: st.unassigned.iter().map(|&j| self.p.jobs[j].id.clone()).collect(),
        }
    }

    fn set_route(&self, st: &mut State, v: usize, mut trips: Vec<Vec<usize>>, items: Vec<It>, s: Summary) {
        self.canon(v, &mut trips);
        st.trips[v] = trips;
        st.items[v] = items;
        st.sums[v] = s;
    }

    /// Removes all free (unlocked) jobs from free routes into the pool.
    pub fn clear_free(&self, st: &mut State) {
        for &v in &self.free {
            let jobs: Vec<usize> = st.trips[v].iter().flatten().copied().collect();
            st.unassigned.extend(jobs);
            let trips = vec![Vec::new()];
            if let Some((its, s)) = self.build(v, &trips) {
                self.set_route(st, v, trips, its, s);
            }
        }
    }

    /// Best insertion of `j` over free routes. `strict`: only positions that add no
    /// violation, compared by cost. Returns `(delta, v, trips, items, summary)`.
    #[allow(clippy::type_complexity)] // a local tuple, named once
    fn best_insertion(
        &self,
        st: &State,
        j: usize,
        strict: bool,
        budget: &mut Budget<'_>,
    ) -> Option<(f64, usize, Vec<Vec<usize>>, Vec<It>, Summary)> {
        let mut best: Option<(f64, usize, Vec<Vec<usize>>, Vec<It>, Summary)> = None;
        for &v in &self.free {
            let base = &st.trips[v];
            for k in 0..=base.len() {
                if !self.allowed(j, v, k) {
                    continue;
                }
                let positions = if k == base.len() { 1 } else { base[k].len() + 1 };
                for pos in 0..positions {
                    let mut cand = base.clone();
                    if k == base.len() {
                        cand.push(vec![j]);
                    } else {
                        cand[k].insert(pos, j);
                    }
                    budget.tick();
                    let Some((its, s)) = self.build(v, &cand) else {
                        continue;
                    };
                    let old = st.sums[v];
                    let delta = if strict {
                        if s.violations > old.violations {
                            continue;
                        }
                        s.cost - old.cost
                    } else {
                        s.score() - old.score()
                    };
                    if best.as_ref().is_none_or(|b| delta < b.0 - EPS) {
                        best = Some((delta, v, cand, its, s));
                    }
                }
            }
        }
        best
    }

    /// Inserts pool jobs one by one at their cheapest position.
    /// Non-strict: tight windows first; a job stays in the pool only if that is cheaper
    /// (never for pinned / on-board jobs).
    pub fn insert_pool(&self, st: &mut State, strict: bool, budget: &mut Budget<'_>) {
        let mut pool = std::mem::take(&mut st.unassigned);
        if !strict {
            pool.sort_by_key(|&j| {
                (
                    !self.must_assign(j),
                    self.p.jobs[j].time_window.end,
                    self.p.jobs[j].id.clone(),
                )
            });
        }
        let mut left = Vec::new();
        for j in pool {
            match self.best_insertion(st, j, strict, budget) {
                Some((delta, v, trips, its, s))
                    if strict || self.must_assign(j) || delta < UNASSIGNED_PENALTY =>
                {
                    self.set_route(st, v, trips, its, s);
                }
                _ => left.push(j),
            }
        }
        st.unassigned = left;
    }

    /// Positions of all movable stops: `(vehicle, trip, index)`.
    fn stops(&self, st: &State) -> Vec<(usize, usize, usize)> {
        let mut out = Vec::new();
        for &v in &self.free {
            for (k, t) in st.trips[v].iter().enumerate() {
                for i in 0..t.len() {
                    out.push((v, k, i));
                }
            }
        }
        out
    }

    /// Relocate move, first improvement.
    #[allow(
        clippy::too_many_lines,
        clippy::many_single_char_names,
        clippy::single_match_else
    )] // the source/target enumeration reads best in one place
    fn try_relocate(&self, st: &mut State, rng: &mut SplitMix64, budget: &mut Budget<'_>) -> bool {
        let mut srcs: Vec<Option<(usize, usize, usize)>> = self.stops(st).into_iter().map(Some).collect();
        if !self.reseq {
            srcs.extend(st.unassigned.iter().map(|_| None));
        }
        rng.shuffle(&mut srcs);
        let mut pool_cursor = 0usize;
        let pool = st.unassigned.clone();
        let mut free = self.free.clone();
        for src in srcs {
            let (j, src_v, src_trips, src_base) = match src {
                Some((v, k, i)) => {
                    let mut t = st.trips[v].clone();
                    let j = t[k].remove(i);
                    (j, Some((v, k, i)), Some(t), st.sums[v].score())
                }
                None => {
                    let Some(&j) = pool.get(pool_cursor) else { continue };
                    pool_cursor += 1;
                    (j, None, None, 0.0)
                }
            };
            // score after removing from source (other-vehicle targets)
            let src_removed = match (src_v, &src_trips) {
                (Some((v, _, _)), Some(t)) => {
                    budget.tick();
                    match self.build(v, t) {
                        Some((its, s)) => Some((its, s)),
                        None => continue,
                    }
                }
                _ => None,
            };
            rng.shuffle(&mut free);
            for &v2 in &free {
                if let Some((sv, _, _)) = src_v
                    && self.reseq
                    && v2 != sv
                {
                    continue;
                }
                let same = src_v.is_some_and(|(sv, _, _)| sv == v2);
                let base = if same {
                    src_trips.clone().unwrap_or_default()
                } else {
                    st.trips[v2].clone()
                };
                let ks = base.len() + usize::from(!self.reseq);
                for k2 in 0..ks {
                    if let Some((_, sk, _)) = src_v
                        && self.reseq
                        && k2 != sk
                    {
                        continue;
                    }
                    if !self.allowed(j, v2, k2) {
                        continue;
                    }
                    let positions = if k2 == base.len() { 1 } else { base[k2].len() + 1 };
                    for pos in 0..positions {
                        if let Some((sv, sk, si)) = src_v
                            && sv == v2
                            && sk == k2
                            && si == pos
                        {
                            continue;
                        }
                        let mut cand = base.clone();
                        if k2 == base.len() {
                            cand.push(vec![j]);
                        } else {
                            cand[k2].insert(pos, j);
                        }
                        if !budget.tick() {
                            return false;
                        }
                        let Some((its, s)) = self.build(v2, &cand) else {
                            continue;
                        };
                        let delta = if same {
                            s.score() - src_base
                        } else {
                            let src_delta = match &src_removed {
                                Some((_, rs)) => rs.score() - src_base,
                                None => -UNASSIGNED_PENALTY,
                            };
                            src_delta + s.score() - st.sums[v2].score()
                        };
                        if delta < -EPS {
                            if !same {
                                if let (Some((sv, _, _)), Some(t), Some((rits, rs))) =
                                    (src_v, src_trips.clone(), src_removed.clone())
                                {
                                    self.set_route(st, sv, t, rits, rs);
                                } else if let Some(p) = st.unassigned.iter().position(|&x| x == j) {
                                    st.unassigned.remove(p);
                                }
                            }
                            self.set_route(st, v2, cand, its, s);
                            return true;
                        }
                    }
                }
            }
        }
        false
    }

    /// Swap two stops, first improvement.
    fn try_swap(&self, st: &mut State, rng: &mut SplitMix64, budget: &mut Budget<'_>) -> bool {
        let stops = self.stops(st);
        let mut pairs: Vec<(usize, usize)> = Vec::new();
        for a in 0..stops.len() {
            for b in a + 1..stops.len() {
                let (va, ka, _) = stops[a];
                let (vb, kb, _) = stops[b];
                if self.reseq && (va != vb || ka != kb) {
                    continue;
                }
                pairs.push((a, b));
            }
        }
        rng.shuffle(&mut pairs);
        for (a, b) in pairs {
            let (va, ka, ia) = stops[a];
            let (vb, kb, ib) = stops[b];
            let ja = st.trips[va][ka][ia];
            let jb = st.trips[vb][kb][ib];
            if !self.allowed(ja, vb, kb) || !self.allowed(jb, va, ka) {
                continue;
            }
            if !budget.tick() {
                return false;
            }
            if va == vb {
                let mut t = st.trips[va].clone();
                t[ka][ia] = jb;
                t[kb][ib] = ja;
                let Some((its, s)) = self.build(va, &t) else {
                    continue;
                };
                if s.score() - st.sums[va].score() < -EPS {
                    self.set_route(st, va, t, its, s);
                    return true;
                }
            } else {
                let mut ta = st.trips[va].clone();
                let mut tb = st.trips[vb].clone();
                ta[ka][ia] = jb;
                tb[kb][ib] = ja;
                let Some((items_a, sa)) = self.build(va, &ta) else {
                    continue;
                };
                let Some((items_b, sb)) = self.build(vb, &tb) else {
                    continue;
                };
                let delta = sa.score() + sb.score() - st.sums[va].score() - st.sums[vb].score();
                if delta < -EPS {
                    self.set_route(st, va, ta, items_a, sa);
                    self.set_route(st, vb, tb, items_b, sb);
                    return true;
                }
            }
        }
        false
    }

    /// Reverse a segment within a trip, first improvement.
    fn try_two_opt(&self, st: &mut State, rng: &mut SplitMix64, budget: &mut Budget<'_>) -> bool {
        let mut cands = Vec::new();
        for &v in &self.free {
            for (k, t) in st.trips[v].iter().enumerate() {
                for a in 0..t.len() {
                    for b in a + 2..=t.len() {
                        cands.push((v, k, a, b));
                    }
                }
            }
        }
        rng.shuffle(&mut cands);
        for (v, k, a, b) in cands {
            if !budget.tick() {
                return false;
            }
            let mut t = st.trips[v].clone();
            t[k][a..b].reverse();
            let Some((its, s)) = self.build(v, &t) else {
                continue;
            };
            if s.score() - st.sums[v].score() < -EPS {
                self.set_route(st, v, t, its, s);
                return true;
            }
        }
        false
    }

    /// Remove a reload (merge trip `k+1` into trip `k`), first improvement.
    fn try_merge_trip(&self, st: &mut State, budget: &mut Budget<'_>) -> bool {
        if self.reseq {
            return false;
        }
        for &v in &self.free {
            for k in 0..st.trips[v].len().saturating_sub(1) {
                if st.trips[v][k + 1].iter().any(|&j| !self.allowed(j, v, k)) {
                    continue;
                }
                if !budget.tick() {
                    return false;
                }
                let mut t = st.trips[v].clone();
                let next = t.remove(k + 1);
                t[k].extend(next);
                let Some((its, s)) = self.build(v, &t) else {
                    continue;
                };
                if s.score() - st.sums[v].score() < -EPS {
                    self.set_route(st, v, t, its, s);
                    return true;
                }
            }
        }
        false
    }

    /// Move a few random stops to random legal positions.
    fn perturb(&self, st: &mut State, rng: &mut SplitMix64, budget: &mut Budget<'_>) {
        for _ in 0..3 {
            let stops = self.stops(st);
            if stops.is_empty() {
                return;
            }
            let (v, k, i) = stops[rng.below(stops.len())];
            let j = st.trips[v][k][i];
            let v2 = if self.reseq {
                v
            } else {
                self.free[rng.below(self.free.len())]
            };
            let mut src = st.trips[v].clone();
            src[k].remove(i);
            let mut dst = if v2 == v {
                src.clone()
            } else {
                st.trips[v2].clone()
            };
            let k2 = if self.reseq { k } else { rng.below(dst.len() + 1) };
            if !self.allowed(j, v2, k2) {
                continue;
            }
            if k2 == dst.len() {
                dst.push(vec![j]);
            } else {
                let pos = rng.below(dst[k2].len() + 1);
                dst[k2].insert(pos, j);
            }
            budget.tick();
            if v2 == v {
                if let Some((its, s)) = self.build(v, &dst) {
                    self.set_route(st, v, dst, its, s);
                }
            } else if let (Some((si, ss)), Some((di, ds))) = (self.build(v, &src), self.build(v2, &dst)) {
                self.set_route(st, v, src, si, ss);
                self.set_route(st, v2, dst, di, ds);
            }
        }
    }

    /// Iterated local search until the budget ends. Returns the best state seen.
    pub fn improve(&self, start: State, rng: &mut SplitMix64, budget: &mut Budget<'_>) -> State {
        let mut cur = start;
        let mut best = cur.clone();
        let mut best_score = best.score();
        budget.progress(&best);
        while !budget.stopped() {
            budget.generation += 1;
            let improved = self.try_relocate(&mut cur, rng, budget)
                || self.try_swap(&mut cur, rng, budget)
                || self.try_two_opt(&mut cur, rng, budget)
                || self.try_merge_trip(&mut cur, budget);
            let s = cur.score();
            if s < best_score - EPS {
                best = cur.clone();
                best_score = s;
                budget.incumbent(self, &best);
            }
            budget.progress(&best);
            if !improved && !budget.stopped() {
                if s > best_score * 1.03 + 1.0 {
                    cur = best.clone();
                }
                self.perturb(&mut cur, rng, budget);
            }
        }
        best
    }

    /// Total score of the free routes (for "do free routes have violations" checks).
    pub fn free_violations(&self, st: &State) -> u32 {
        self.free.iter().map(|&v| st.sums[v].violations).sum()
    }
}
