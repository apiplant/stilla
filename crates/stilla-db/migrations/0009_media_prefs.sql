-- What a person chose in the player (doc 19 "Own player UI"): subtitle and
-- audio language, subtitle size and delay. `scope` is '' for their defaults,
-- or `<library>#<show item>` for one show (or film).
CREATE TABLE p_media_prefs (
    org      uuid  NOT NULL,
    user_id  uuid  NOT NULL,
    scope    text  NOT NULL,
    prefs    text  NOT NULL,
    PRIMARY KEY (org, user_id, scope)
);
