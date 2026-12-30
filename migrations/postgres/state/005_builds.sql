-- Build logs and status are private to an app's editors. Source stays in the files store.
CREATE TABLE state.builds (
    id text PRIMARY KEY,
    app text NOT NULL,
    submitted bigint NOT NULL,
    record text NOT NULL
);
CREATE INDEX builds_by_app ON state.builds (app, submitted DESC, id DESC);
