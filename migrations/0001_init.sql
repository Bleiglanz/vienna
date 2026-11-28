CREATE TABLE sessions (
    id            UUID PRIMARY KEY,
    scenario_id   TEXT NOT NULL,
    graph_version TEXT NOT NULL,
    cursor        INTEGER NOT NULL DEFAULT 0,
    created_at    TIMESTAMPTZ NOT NULL DEFAULT now(),
    last_seen_at  TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX sessions_last_seen ON sessions (last_seen_at);

CREATE TABLE session_problems (
    session_id UUID NOT NULL REFERENCES sessions(id) ON DELETE CASCADE,
    rev        INTEGER NOT NULL,
    problem    JSONB NOT NULL,
    PRIMARY KEY (session_id, rev)
);

CREATE TABLE plan_entries (
    session_id  UUID NOT NULL REFERENCES sessions(id) ON DELETE CASCADE,
    seq         INTEGER NOT NULL,
    label       JSONB NOT NULL,
    origin      TEXT NOT NULL CHECK (origin IN ('baseline','manual','solver','reset','freeze','inject')),
    problem_rev INTEGER NOT NULL,
    plan        JSONB NOT NULL,
    shift       JSONB NOT NULL,
    kpis        JSONB NOT NULL,
    created_at  TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (session_id, seq)
);

CREATE TABLE optimization_runs (
    id               UUID PRIMARY KEY,
    session_id       UUID NOT NULL REFERENCES sessions(id) ON DELETE CASCADE,
    solver           TEXT NOT NULL,
    substituted_from TEXT,
    mode             JSONB NOT NULL,
    status           TEXT NOT NULL CHECK (status IN ('queued','running','completed','failed')),
    time_limit_ms    INTEGER NOT NULL,
    generations      INTEGER,
    initial_cost     DOUBLE PRECISION NOT NULL,
    final_cost       DOUBLE PRECISION,
    applied          BOOLEAN,
    result_seq       INTEGER,
    convergence      JSONB,
    started_at       TIMESTAMPTZ NOT NULL DEFAULT now(),
    finished_at      TIMESTAMPTZ
);
