//! `cargo xtask scenario-report`: KPIs of each scenario's baseline and of global solves.

use std::sync::Arc;
use std::time::Duration;

use anyhow::{Result, anyhow};
use vienna_routing::{ChRouter, Districts, HaversineRouter, Router};
use vienna_scenarios::build_all;
use vrp_domain::{
    Kpis, LocalSearchSolver, NullObserver, SolveMode, SolveTask, VrpSolver, evaluate, pipeline,
};

use crate::util::root;

pub fn load_router() -> Result<Box<dyn Router>> {
    if let Ok(b) = std::fs::read(root().join("baked/vienna_routing.bin.zst")) {
        Ok(Box::new(ChRouter::from_bytes(&b).map_err(|e| anyhow!("{e}"))?))
    } else {
        println!("(no baked graph — HaversineRouter, calibration NOT verified)");
        Ok(Box::new(HaversineRouter::new()))
    }
}

pub fn load_districts() -> Districts {
    std::fs::read_to_string(root().join("baked/districts.geojson"))
        .ok()
        .and_then(|t| Districts::from_geojson(&t).ok())
        .unwrap_or_default()
}

fn line(label: &str, k: &Kpis, extra: &str) {
    println!(
        "  {label:<28} cost {:>8.2} € · {:>6.1} km · veh {}/{} · trips {:>2} · wait {:>4} min · breaches {} · unassigned {} · CO₂ {:>6.1} kg{extra}",
        k.total_cost,
        f64::from(k.total_distance_m) / 1000.0,
        k.vehicles_used,
        k.vehicles_available,
        k.trip_count,
        k.total_wait_s / 60,
        k.violation_count,
        k.unassigned_count,
        k.co2_kg
    );
}

pub fn engines() -> Vec<Box<dyn VrpSolver>> {
    let mut v: Vec<Box<dyn VrpSolver>> = vec![Box::new(LocalSearchSolver)];
    v.extend(crate::extra_engines());
    v
}

pub fn run(seconds: u64, runs: usize, only: Option<&str>) -> Result<()> {
    let router = load_router()?;
    let districts = load_districts();
    let scenarios = build_all(router.as_ref(), &districts)?;
    for s in scenarios {
        if only.is_some_and(|o| o != s.info.id) {
            continue;
        }
        println!(
            "== {} ({} jobs, {} vehicles)",
            s.info.id, s.info.job_count, s.info.vehicle_count
        );
        let base = evaluate(&s.problem, &s.baseline, &s.shift);
        let max_drive = base
            .routes
            .iter()
            .map(|r| r.max_drive_since_break_s)
            .max()
            .unwrap_or(0);
        line(
            "baseline",
            &base.kpis,
            &format!(" · max drive {:.1} h", f64::from(max_drive) / 3600.0),
        );
        for engine in engines() {
            for run in 0..runs {
                let task = SolveTask {
                    problem: Arc::new(s.problem.clone()),
                    current: s.baseline.clone(),
                    shift: s.shift.clone(),
                    mode: SolveMode::Global,
                    time_limit: Duration::from_secs(seconds),
                    seed: None,
                    max_iterations: None,
                };
                let label = format!("{} {}s #{}", engine.name(), seconds, run + 1);
                match pipeline::run(engine.as_ref(), &task, &NullObserver) {
                    Ok(out) => {
                        let e = evaluate(&s.problem, &out.plan, &s.shift);
                        let multi = e.routes.iter().filter(|r| r.trips >= 2).count();
                        line(
                            &label,
                            &out.kpis,
                            &format!(
                                " · {:.0} % of baseline · {multi} multi-trip · gen {}",
                                out.kpis.total_cost / base.kpis.total_cost * 100.0,
                                out.generations
                            ),
                        );
                    }
                    Err(e) => println!("  {label}: FAILED {e}"),
                }
            }
        }
    }
    Ok(())
}
