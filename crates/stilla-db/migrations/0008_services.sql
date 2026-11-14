-- Media services per workspace (doc 19): metadata providers and
-- downloaders, on or off, in an order, with an API key where one is needed.
-- The key is never sent back to browsers.
CREATE TABLE p_service_settings (
    org       uuid    NOT NULL,
    service   text    NOT NULL,
    enabled   boolean,
    position  integer,
    api_key   text,
    PRIMARY KEY (org, service)
);
