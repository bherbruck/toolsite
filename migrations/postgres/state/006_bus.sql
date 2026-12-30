-- The short-lived encrypted payload of a notification too large for NOTIFY.
CREATE TABLE state.bus_spill (
    id text PRIMARY KEY,
    payload bytea NOT NULL CHECK (octet_length(payload) <= 1048576),
    expires_at timestamptz NOT NULL DEFAULT now() + interval '60 seconds'
);
CREATE INDEX bus_spill_expiry ON state.bus_spill(expires_at);
