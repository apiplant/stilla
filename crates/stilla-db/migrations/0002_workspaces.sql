-- Which directory under workspaces/ (and versions/) belongs to which
-- organisation. Kept by the organisation hooks, so a slug change can find the
-- old directory to rename (doc 15).
CREATE TABLE IF NOT EXISTS stilla_workspaces (
    organization_id UUID PRIMARY KEY,
    dir             TEXT NOT NULL UNIQUE,
    created_at      TIMESTAMPTZ NOT NULL DEFAULT now()
);
