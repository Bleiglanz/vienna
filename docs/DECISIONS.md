# Decisions

`stage | decision | reason`

- S0 | Milestone stops of R1 are skipped; all milestones run back-to-back | The human instructed: "continue without asking questions, implement all milestones to the end". Milestone reports are still written.
- S0 | Stages run sequentially by one agent (no parallel lanes) | §6.0 allows numeric order without parallel agents.
- S0 | Added `vitest` (dev) for pure frontend unit tests (`positionAt`, index computation) | S11.6 and S16 ask for unit tests of pure TS functions; Playwright is not a unit runner.
- S0 | Removed `oxlint` from the Vite template | Not part of §3.2; the string lint of S19.4 is a small script.
- S0 | Docker not installed; Postgres via a user-level cluster (`initdb` from `/usr/lib/postgresql/*/bin`) under `.cache/pg` instead of compose | No sudo needed; compose file is still written.
