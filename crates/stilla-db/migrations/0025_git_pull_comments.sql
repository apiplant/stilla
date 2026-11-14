CREATE TABLE stilla_git_pull_comment (
    id UUID PRIMARY KEY,
    pull_request_id UUID NOT NULL REFERENCES stilla_git_pull_request(id) ON DELETE CASCADE,
    author TEXT NOT NULL,
    body TEXT NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE INDEX stilla_git_pull_comment_thread
    ON stilla_git_pull_comment (pull_request_id, created_at, id);
