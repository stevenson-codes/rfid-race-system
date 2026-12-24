CREATE TABLE reads (
    id INTEGER PRIMARY KEY,
    epc TEXT NOT NULL,
    antenna INTEGER NOT NULL,
    first_seen TEXT NOT NULL,
    last_seen TEXT NOT NULL,
    peak_time TEXT NOT NULL,
    peak_rssi_cdbm INTEGER NOT NULL,
    read_count INTEGER NOT NULL,
    UNIQUE (epc, antenna, first_seen)
);

CREATE INDEX reads_peak_time ON reads (peak_time);
