// New mail, told to the apps as soon as the server fetches it (the Mac listens here; the
// iPhone gets APNs). GET /api/events?after=N waits up to 25 s for mail newer than N, then
// answers with what came, or with nothing: the app asks again at once.
//
// Kept in memory only: a restart loses the last events, and the apps' own sync still brings
// the mail in.
use std::collections::VecDeque;
use std::sync::Mutex;
use std::time::Duration;

use axum::extract::{Query, State};
use axum::http::HeaderMap;
use axum::Json;
use serde::Deserialize;
use serde_json::{json, Value};

use crate::{user_of, App, Res};

/// How long a request waits for mail before answering empty.
const WAIT: Duration = Duration::from_secs(25);
/// Events kept, all users together: enough for an app that missed a minute.
const KEEP: usize = 500;

pub struct Events {
    /// The last number given, and the recent events: (number, user, mail).
    log: Mutex<(u64, VecDeque<(u64, i64, Value)>)>,
    wake: tokio::sync::Notify,
}

impl Events {
    pub fn new() -> Events {
        Events { log: Mutex::new((0, VecDeque::new())), wake: tokio::sync::Notify::new() }
    }

    /// New mail for this user. Called from the fetch threads.
    pub fn publish(&self, user: i64, mails: Vec<Value>) {
        if mails.is_empty() {
            return;
        }
        {
            let mut log = self.log.lock().unwrap();
            for m in mails {
                log.0 += 1;
                let n = log.0;
                log.1.push_back((n, user, m));
            }
            while log.1.len() > KEEP {
                log.1.pop_front();
            }
        }
        self.wake.notify_waiters();
    }

    /// The last number given, and this user's mail after `after`.
    fn since(&self, user: i64, after: u64) -> (u64, Vec<Value>) {
        let log = self.log.lock().unwrap();
        let mails = log.1.iter().filter(|(n, u, _)| *n > after && *u == user).map(|(_, _, m)| m.clone()).collect();
        (log.0, mails)
    }
}

#[derive(Deserialize)]
pub struct After {
    after: Option<u64>,
}

pub async fn wait(State(app): State<App>, h: HeaderMap, Query(q): Query<After>) -> Res {
    let user = user_of(&app, &h)?;
    let deadline = tokio::time::Instant::now() + WAIT;
    loop {
        // Ready to be woken before looking, so mail published in between is not missed.
        let woken = app.events.wake.notified();
        tokio::pin!(woken);
        woken.as_mut().enable();
        let (last, mails) = app.events.since(user, q.after.unwrap_or(u64::MAX));
        // No number yet, or one from before a restart: here is where to start from.
        let start = q.after.map_or(true, |a| a > last);
        if start || !mails.is_empty() {
            return Ok(Json(json!({ "seq": last, "mails": if start { vec![] } else { mails } })));
        }
        if tokio::time::timeout_at(deadline, woken).await.is_err() {
            return Ok(Json(json!({ "seq": last, "mails": [] })));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_user_gets_only_their_mail_after_their_number() {
        let e = Events::new();
        e.publish(1, vec![json!({"who": "a"})]);
        e.publish(2, vec![json!({"who": "b"})]);
        e.publish(1, vec![json!({"who": "c"})]);
        let (last, mails) = e.since(1, 0);
        assert_eq!(last, 3);
        assert_eq!(mails.len(), 2);
        let (_, mails) = e.since(1, 1);
        assert_eq!(mails, vec![json!({"who": "c"})]);
        assert!(e.since(2, 2).1.is_empty());
    }
}
