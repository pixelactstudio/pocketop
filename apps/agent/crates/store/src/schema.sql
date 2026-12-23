-- Rows are numbered in the order in which they were recorded. The clock can jump, the numbers cannot.
-- An averaged row has the number of its last raw row, so the details of a quarter hour are the rows
-- after the quarter hour before it, up to its own number.
CREATE TABLE metrics_raw (id INTEGER PRIMARY KEY, start INTEGER NOT NULL, stop INTEGER NOT NULL, data BLOB NOT NULL);
CREATE TABLE metrics_minute (id INTEGER PRIMARY KEY, start INTEGER NOT NULL, stop INTEGER NOT NULL, data BLOB NOT NULL);
CREATE TABLE metrics_quarter (id INTEGER PRIMARY KEY, start INTEGER NOT NULL, stop INTEGER NOT NULL, data BLOB NOT NULL);
CREATE INDEX metrics_quarter_time ON metrics_quarter (start, stop);
CREATE TABLE scan_raw (id INTEGER PRIMARY KEY, start INTEGER NOT NULL, stop INTEGER NOT NULL, data BLOB NOT NULL);
CREATE TABLE scan_minute (id INTEGER PRIMARY KEY, start INTEGER NOT NULL, stop INTEGER NOT NULL, data BLOB NOT NULL);
CREATE TABLE scan_quarter (id INTEGER PRIMARY KEY, start INTEGER NOT NULL, stop INTEGER NOT NULL, data BLOB NOT NULL);
CREATE INDEX scan_quarter_time ON scan_quarter (start, stop);

-- Texts that repeat. `seen` is at most a week older than the last use.
-- Key: metric and label, separated by a line break.
CREATE TABLE series (key TEXT PRIMARY KEY, id INTEGER NOT NULL, seen INTEGER NOT NULL) WITHOUT ROWID;
-- Key: name, user, service and container. Only the name for programs with network traffic.
CREATE TABLE app (key TEXT PRIMARY KEY, id INTEGER NOT NULL, seen INTEGER NOT NULL) WITHOUT ROWID;

-- One process from start to end. `ended` is the last scan that saw it, or the largest number while
-- it runs. No command means that it equals the name.
CREATE TABLE session (
    id INTEGER PRIMARY KEY,
    pid INTEGER NOT NULL,
    started INTEGER NOT NULL,
    parent INTEGER,
    app INTEGER NOT NULL,
    command TEXT,
    appeared INTEGER NOT NULL,
    ended INTEGER NOT NULL
);
CREATE INDEX session_time ON session (ended, appeared);

CREATE TABLE event (
    id INTEGER PRIMARY KEY,
    time INTEGER NOT NULL,
    kind INTEGER NOT NULL,
    severity INTEGER NOT NULL,
    subject TEXT NOT NULL,
    message TEXT NOT NULL
);
CREATE INDEX event_time ON event (time);
