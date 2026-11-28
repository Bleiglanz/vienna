#![allow(clippy::unwrap_used, clippy::print_stdout, clippy::many_single_char_names)] // developer tool
use vienna_routing::{ChRouter, Router};
use vrp_domain::{ActivityKind, ShiftState, evaluate};

fn main() {
    let b = std::fs::read(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../baked/vienna_routing.bin.zst"
    ))
    .unwrap();
    let r = ChRouter::from_bytes(&b).unwrap();
    let which = std::env::args().nth(1).unwrap_or_else(|| "1".into());
    let s = if which == "2" {
        vienna_scenarios::innere_stadt(&r as &dyn Router).unwrap()
    } else {
        vienna_scenarios::morning_wave(&r).unwrap()
    };
    let e = evaluate(&s.problem, &s.baseline, &ShiftState::default());
    for (route, er) in s.baseline.routes.iter().zip(&e.routes) {
        println!(
            "{} start {:?} peak {:?} route-viol {:?} drive {:.1}h",
            route.vehicle_id,
            er.start_load,
            er.peak_load,
            er.violations,
            f64::from(er.max_drive_since_break_s) / 3600.0
        );
        for a in &er.activities {
            let id = match &a.kind {
                ActivityKind::Stop { job_id, .. } => job_id.clone(),
                k => format!("{k:?}"),
            };
            println!(
                "   {id:<6} {:02}:{:02} wait {:>3}m load {:?} {:?}",
                a.start / 3600,
                a.start % 3600 / 60,
                a.wait / 60,
                a.load_after,
                a.violations
            );
        }
    }
    println!("{:?}", e.kpis);
}
