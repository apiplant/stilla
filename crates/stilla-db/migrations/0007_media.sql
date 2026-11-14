-- Per-person playback state in media directories (doc 19). The library
-- index itself is a cache rebuilt from the files; this is what a rescan
-- must not lose. `item` is the index's stable id for the file.
CREATE TABLE p_media_progress (
    org          uuid             NOT NULL,
    user_id      uuid             NOT NULL,
    library      text             NOT NULL,
    item         text             NOT NULL,
    position     double precision NOT NULL DEFAULT 0,
    duration     double precision,
    watched      boolean          NOT NULL DEFAULT false,
    play_count   integer          NOT NULL DEFAULT 0,
    updated_at   timestamptz      NOT NULL DEFAULT now(),
    PRIMARY KEY (org, user_id, library, item)
);
CREATE INDEX p_media_progress_recent ON p_media_progress (org, user_id, updated_at DESC);
