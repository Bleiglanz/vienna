#!/usr/bin/env bash
# S21 exit check: names of types, functions and endpoints used in the documents exist in the sources.
set -euo pipefail
cd "$(dirname "$0")/.."
fail=0
check() { # $1 = name, $2 = path to search
  if ! grep -rqF -- "$1" $2; then echo "MISSING in sources: $1"; fail=1; fi
}
for t in VrpSolver SolverCapabilities SolveTask SolveObserver SolveOutcome SolveMode ProgressTick SolveError \
         ShiftState RouteItem EvaluatedPlan EvaluatedRoute Plan Problem Kpis Violation ConstraintError EntryLabel \
         LocalSearchSolver VrpCoreSolver ChRouter HaversineRouter Districts Router RunManager MemStore PgStore \
         MultiDimLoad Termination Quota; do
  check "$t" "crates"
done
for f in evaluate place_breaks check_constraints freeze apply_edit finish merge_trips check_scope missing_for \
         free_vehicles naive_baseline inject_rush build_all engines_with_threads extra_engines eval_core "pipeline::run"; do
  check "$f" "crates"
done
for p in /api/v1/health /api/v1/scenarios /api/v1/sessions "/edit" "/undo" "/redo" "/reset" "/freeze" "/inject" \
         "/geometries" "/solve" "/events" "/cancel" /api/v1/openapi.json /tiles/vienna.pmtiles /tiles/districts.geojson; do
  check "$p" "crates/vienna-server/src"
done
for e in BIND_ADDR DATABASE_URL MAX_CONCURRENT_SOLVES SOLVER_THREADS MAX_SESSIONS SESSION_TTL_HOURS RATE_SESSIONS_PER_MIN \
         TRUST_PROXY AUTHOR_NAME AUTHOR_URL IMPRINT_URL; do
  check "$e" "crates/vienna-server/src/config.rs"
done
# every backticked CamelCase identifier in the two documents that looks like a Rust type must exist
for doc in docs/ARCHITECTURE.md docs/SOLVER-INTERFACE.md; do
  for id in $(grep -oE '`[A-Z][A-Za-z]+`' "$doc" | tr -d '`' | sort -u); do
    case "$id" in Compartment|CompartmentOverflow|CommodityNotAllowed|MixedProducts|VROOM|K1|K2|K3|K4|K5|PATH) continue ;; esac
    case "$id" in FeatureConstraint|FeatureState|MoveContext) check "$id" "$(ls -d ~/.cargo/registry/src/*/vrp-core-1.25.0/src | head -1)"; continue ;; esac
    check "$id" "crates"
  done
done
[ "$fail" = 0 ] && echo "doc-check OK"
exit $fail
