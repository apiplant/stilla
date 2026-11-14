CREATE TABLE stilla_git_pull_request (
    id UUID PRIMARY KEY,
    organization_id UUID NOT NULL REFERENCES apiplant_organization(id) ON DELETE CASCADE,
    repository_path TEXT NOT NULL,
    title TEXT NOT NULL,
    body TEXT NOT NULL DEFAULT '',
    source_branch TEXT NOT NULL,
    target_branch TEXT NOT NULL,
    state TEXT NOT NULL DEFAULT 'open' CHECK (state IN ('open', 'closed', 'merged')),
    created_by UUID NOT NULL,
    author TEXT NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    merged_at TIMESTAMPTZ,
    merge_commit TEXT
);

CREATE INDEX stilla_git_pull_request_repo
    ON stilla_git_pull_request (organization_id, repository_path, created_at DESC);
