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
    // Starred (IMAP \Flagged), so the iPhone shows the same stars as the Mac.
    let _ = c.execute("ALTER TABLE messages ADD COLUMN starred INTEGER NOT NULL DEFAULT 0", []);
    // Sync settings of each Lofimail account, as the Mac app has them. Defaults: the Mac's.
    c.execute_batch(
        "CREATE TABLE IF NOT EXISTS sync_settings (
             user_id INTEGER PRIMARY KEY REFERENCES users(id) ON DELETE CASCADE,
             interval_minutes INTEGER NOT NULL DEFAULT 5,
             days INTEGER NOT NULL DEFAULT 30,
             max_messages INTEGER NOT NULL DEFAULT 250
         );",
    )
    .map_err(|e| e.to_string())?;
    add_folders(&c)?;
    // Bulk mail (List-Unsubscribe or Precedence header), for the sorting rule. NULL: not looked
    // at yet; fetch::backfill_bulk reads the mail already here once.
    let _ = c.execute("ALTER TABLE messages ADD COLUMN bulk INTEGER", []);
    // When a search brought this mail from the server (find.rs), outside what the sync keeps.
    // NULL: synced mail. Found mail shows in search, never in a folder list, and goes after a week.
    let _ = c.execute("ALTER TABLE messages ADD COLUMN found INTEGER", []);
    c.execute_batch(
        "CREATE INDEX IF NOT EXISTS messages_by_folder ON messages (mailbox_id, folder, date DESC);
         -- Where each mailbox keeps its Sent, Drafts, Archive, Trash and Spam, as last seen.
         CREATE TABLE IF NOT EXISTS folders (
             mailbox_id INTEGER NOT NULL REFERENCES mailboxes(id) ON DELETE CASCADE,
             folder TEXT NOT NULL,
             name TEXT NOT NULL,
             PRIMARY KEY (mailbox_id, folder)
         );
         -- Snoozed mail: out of the Inbox list until then. Only here, not on the mail server.
         CREATE TABLE IF NOT EXISTS snoozes (
             message_id INTEGER PRIMARY KEY REFERENCES messages(id) ON DELETE CASCADE,
             until INTEGER NOT NULL
         );
         -- Senders whose mail the account does not want in its Inbox nor notified.
         CREATE TABLE IF NOT EXISTS blocked (
             user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
             addr TEXT NOT NULL,
             PRIMARY KEY (user_id, addr)
         );
         -- The highest message id ever given. SQLite alone gives the next mail the id of the
         -- newest one deleted, and the apps still keep that id (pending actions, caches).
         CREATE TABLE IF NOT EXISTS ids (last INTEGER NOT NULL);
         INSERT INTO ids SELECT COALESCE(MAX(id), 0) FROM messages WHERE NOT EXISTS (SELECT 1 FROM ids);
         -- Services the account sends things to (kind 'opentodo': Add to Todo). The token is
         -- sealed with the same key as the mailbox passwords and never leaves the server.
         -- The category the account chose for a sender (Move to…): people, orders or others.
         CREATE TABLE IF NOT EXISTS categories (
             user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
             addr TEXT NOT NULL,
             category TEXT NOT NULL,
             PRIMARY KEY (user_id, addr)
         );
         CREATE TABLE IF NOT EXISTS integrations (
             user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
             kind TEXT NOT NULL,
             url TEXT NOT NULL,
             token_sealed BLOB,
             PRIMARY KEY (user_id, kind)
         );",
    )
    .map_err(|e| e.to_string())?;
    Ok(c)
}

/// Mail of every folder, not only the Inbox: `messages` gains `folder` (inbox, sent, drafts,
/// archive, trash, spam) and `to_addr`, and a UID is unique per folder, not per mailbox.
/// SQLite can't change a UNIQUE constraint, so the table is rebuilt, in one transaction,
/// keeping every row and its id (all of them Inbox mail). Done once: a table that already
/// has `folder` is left alone.
fn add_folders(c: &Connection) -> Result<(), String> {
    let sql: String = c
        .query_row("SELECT sql FROM sqlite_master WHERE type = 'table' AND name = 'messages'", [], |r| r.get(0))
        .map_err(|e| e.to_string())?;
    if sql.contains("folder") {
        return Ok(());
    }
    // Foreign keys can only be switched off outside a transaction.
    c.execute_batch("PRAGMA foreign_keys = OFF;").map_err(|e| e.to_string())?;
    let r = c.execute_batch(
        "BEGIN IMMEDIATE;
         DROP TABLE IF EXISTS messages_new;
         CREATE TABLE messages_new (
             id INTEGER PRIMARY KEY,
             mailbox_id INTEGER NOT NULL REFERENCES mailboxes(id) ON DELETE CASCADE,
             folder TEXT NOT NULL DEFAULT 'inbox',
             uid INTEGER NOT NULL,
             from_name BLOB NOT NULL,
             from_addr BLOB NOT NULL,
             to_addr BLOB NOT NULL DEFAULT X'',
             subject BLOB NOT NULL,
             date INTEGER NOT NULL,
             preview BLOB NOT NULL,
             unread INTEGER NOT NULL,
             raw_sealed BLOB NOT NULL,
             starred INTEGER NOT NULL DEFAULT 0,
             UNIQUE (mailbox_id, folder, uid)
         );
         INSERT INTO messages_new (id, mailbox_id, folder, uid, from_name, from_addr, subject, date, preview, unread, raw_sealed, starred)
             SELECT id, mailbox_id, 'inbox', uid, from_name, from_addr, subject, date, preview, unread, raw_sealed, starred FROM messages;
         DROP TABLE messages;
         ALTER TABLE messages_new RENAME TO messages;
         CREATE INDEX IF NOT EXISTS messages_by_date ON messages (mailbox_id, date DESC);
         COMMIT;",
    );
    if r.is_err() {
        let _ = c.execute_batch("ROLLBACK;");
    }
    c.execute_batch("PRAGMA foreign_keys = ON;").map_err(|e| e.to_string())?;
    r.map_err(|e| format!("adding folders to messages: {e}"))
}

pub fn now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

#[cfg(test)]
mod tests {
    /// A database as the server made it before folders, with mail in it, comes through the
    /// rebuild with every row and id, all in the Inbox; doing it twice changes nothing.
    #[test]
    fn folders_migration_keeps_mail() {
        let dir = std::env::temp_dir().join(format!("mailchat-db-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        {
            let c = rusqlite::Connection::open(dir.join("mailchat.db")).unwrap();
            c.execute_batch(
                "CREATE TABLE users (id INTEGER PRIMARY KEY, email TEXT NOT NULL UNIQUE, pw_hash TEXT NOT NULL, created INTEGER NOT NULL);
                 CREATE TABLE mailboxes (id INTEGER PRIMARY KEY, user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
                     email TEXT NOT NULL, host TEXT NOT NULL, port INTEGER NOT NULL, username TEXT NOT NULL, pw_sealed BLOB NOT NULL,
                     status TEXT NOT NULL DEFAULT 'ok', last_error TEXT, last_sync INTEGER, UNIQUE (user_id, email));
                 CREATE TABLE messages (id INTEGER PRIMARY KEY, mailbox_id INTEGER NOT NULL REFERENCES mailboxes(id) ON DELETE CASCADE,
                     uid INTEGER NOT NULL, from_name BLOB NOT NULL, from_addr BLOB NOT NULL, subject BLOB NOT NULL, date INTEGER NOT NULL,
                     preview BLOB NOT NULL, unread INTEGER NOT NULL, raw_sealed BLOB NOT NULL, UNIQUE (mailbox_id, uid));
                 ALTER TABLE messages ADD COLUMN starred INTEGER NOT NULL DEFAULT 0;
                 INSERT INTO users VALUES (1, 'a@b.c', 'h', 0);
                 INSERT INTO mailboxes (id, user_id, email, host, port, username, pw_sealed) VALUES (1, 1, 'a@b.c', 'h', 993, 'a', X'00');
                 INSERT INTO messages VALUES (7, 1, 100, X'01', X'02', X'03', 1000, X'04', 1, X'05', 1);
                 INSERT INTO messages VALUES (9, 1, 101, X'01', X'02', X'03', 2000, X'04', 0, X'05', 0);",
            )
            .unwrap();
        }
        for _ in 0..2 {
            let c = super::open(&dir).unwrap();
            let rows: Vec<(i64, i64, String, bool, Vec<u8>)> = c
                .prepare("SELECT id, uid, folder, starred, to_addr FROM messages ORDER BY id")
                .unwrap()
                .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)))
                .unwrap()
                .map(Result::unwrap)
                .collect();
            assert_eq!(rows, vec![(7, 100, "inbox".into(), true, vec![]), (9, 101, "inbox".into(), false, vec![])]);
        }
        let c = super::open(&dir).unwrap();
        // The same UID in another folder is another message.
        c.execute(
            "INSERT INTO messages (mailbox_id, folder, uid, from_name, from_addr, subject, date, preview, unread, raw_sealed) VALUES (1, 'sent', 100, X'', X'', X'', 0, X'', 0, X'')",
            [],
        )
        .unwrap();
        assert!(c
            .execute(
                "INSERT INTO messages (mailbox_id, folder, uid, from_name, from_addr, subject, date, preview, unread, raw_sealed) VALUES (1, 'inbox', 100, X'', X'', X'', 0, X'', 0, X'')",
                [],
            )
            .is_err());
        // Deleting a message takes its snooze with it.
        c.execute("INSERT INTO snoozes VALUES (7, 99)", []).unwrap();
        c.execute("DELETE FROM messages WHERE id = 7", []).unwrap();
        assert_eq!(c.query_row("SELECT COUNT(*) FROM snoozes", [], |r| r.get::<_, i64>(0)).unwrap(), 0);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Deleting the newest mail doesn't free its id: the next mail gets a new one.
    #[test]
    fn ids_are_never_reused() {
        let dir = std::env::temp_dir().join(format!("mailchat-ids-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let c = super::open(&dir).unwrap();
        c.execute_batch("INSERT INTO users VALUES (1, 'a@b.c', 'h', 0);
            INSERT INTO mailboxes (id, user_id, email, host, port, username, pw_sealed) VALUES (1, 1, 'a@b.c', 'h', 993, 'a', X'00');").unwrap();
        let add = |uid: i64| -> i64 {
            c.execute(
                "INSERT OR IGNORE INTO messages (id, mailbox_id, folder, uid, from_name, from_addr, to_addr, subject, date, preview, unread, raw_sealed, starred)
                 VALUES ((SELECT MAX(i.last, IFNULL((SELECT MAX(id) FROM messages), 0)) + 1 FROM ids i), 1, 'drafts', ?1, X'', X'', X'', X'', 0, X'', 0, X'', 0)",
                [uid],
            ).unwrap();
            let id = c.last_insert_rowid();
            c.execute("UPDATE ids SET last = ?1", [id]).unwrap();
            id
        };
        let a = add(1);
        c.execute("DELETE FROM messages WHERE id = ?1", [a]).unwrap();
        let b = add(2);
        assert!(b > a);
        drop(c);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// An account's OpenTodo settings go with the account.
    #[test]
    fn integrations_go_with_their_user() {
        let dir = std::env::temp_dir().join(format!("mailchat-integrations-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let c = super::open(&dir).unwrap();
        c.execute_batch("INSERT INTO users VALUES (1, 'a@b.c', 'h', 0);
            INSERT INTO integrations (user_id, kind, url, token_sealed) VALUES (1, 'opentodo', 'https://t.example', X'01');").unwrap();
        c.execute("DELETE FROM users WHERE id = 1", []).unwrap();
        let n: i64 = c.query_row("SELECT COUNT(*) FROM integrations", [], |r| r.get(0)).unwrap();
        assert_eq!(n, 0);
        drop(c);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
