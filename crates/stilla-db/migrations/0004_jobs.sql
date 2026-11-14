-- The background job queue (doc 01: long work never in request handlers).
CREATE TABLE IF NOT EXISTS stilla_jobs (
    id              BIGSERIAL PRIMARY KEY,
    organization_id UUID,
    kind            TEXT NOT NULL,
    payload         JSONB NOT NULL DEFAULT '{}',
    -- queued | running | done | failed
    state           TEXT NOT NULL DEFAULT 'queued',
    attempts        INT NOT NULL DEFAULT 0,
    run_after       TIMESTAMPTZ NOT NULL DEFAULT now(),
    -- A queued job with the same key is not queued twice.
    dedupe_key      TEXT,
    error           TEXT,
    created_at      TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at      TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX IF NOT EXISTS stilla_jobs_ready ON stilla_jobs (run_after, id) WHERE state = 'queued';
CREATE UNIQUE INDEX IF NOT EXISTS stilla_jobs_dedupe ON stilla_jobs (dedupe_key)
    WHERE state = 'queued' AND dedupe_key IS NOT NULL;
