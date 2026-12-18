// The database: Lofimail accounts, their sign-in tokens, their mailboxes and the mail fetched.
use rusqlite::Connection;
use std::path::Path;

pub fn open(dir: &Path) -> Result<Connection, String> {
    let c = Connection::open(dir.join("mailchat.db")).map_err(|e| e.to_string())?;
    c.execute_batch(
        "PRAGMA journal_mode = WAL;
         PRAGMA foreign_keys = ON;
         CREATE TABLE IF NOT EXISTS users (
             id INTEGER PRIMARY KEY,
             email TEXT NOT NULL UNIQUE,
             pw_hash TEXT NOT NULL,
             created INTEGER NOT NULL
         );
         CREATE TABLE IF NOT EXISTS tokens (
             hash TEXT PRIMARY KEY,
             user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
             created INTEGER NOT NULL
         );
         CREATE TABLE IF NOT EXISTS mailboxes (
             id INTEGER PRIMARY KEY,
             user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
             email TEXT NOT NULL,
             host TEXT NOT NULL,
             port INTEGER NOT NULL,
             username TEXT NOT NULL,
             pw_sealed BLOB NOT NULL,
             status TEXT NOT NULL DEFAULT 'ok',
             last_error TEXT,
             last_sync INTEGER,
             UNIQUE (user_id, email)
         );
         CREATE TABLE IF NOT EXISTS messages (
             id INTEGER PRIMARY KEY,
             mailbox_id INTEGER NOT NULL REFERENCES mailboxes(id) ON DELETE CASCADE,
             uid INTEGER NOT NULL,
             from_name BLOB NOT NULL,
             from_addr BLOB NOT NULL,
             subject BLOB NOT NULL,
             date INTEGER NOT NULL,
             preview BLOB NOT NULL,
             unread INTEGER NOT NULL,
             raw_sealed BLOB NOT NULL,
             UNIQUE (mailbox_id, uid)
         );
         CREATE INDEX IF NOT EXISTS messages_by_date ON messages (mailbox_id, date DESC);
         CREATE TABLE IF NOT EXISTS devices (
             token TEXT PRIMARY KEY,
             user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
             session TEXT NOT NULL,
             env TEXT NOT NULL,
             created INTEGER NOT NULL
         );",
    )
    .map_err(|e| e.to_string())?;
    // Which kinds of mail notify this iPhone: people, orders, others (comma-separated).
    let _ = c.execute("ALTER TABLE devices ADD COLUMN kinds TEXT NOT NULL DEFAULT 'people'", []);
    Ok(c)
}

pub fn now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}
