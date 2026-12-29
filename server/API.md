# Lofimail server API

Base: `https://mailchat.terraz.org`. Every route except health, signup and login needs
`Authorization: Bearer <token>`. Errors: an HTTP status and `{"error": "text to show"}`.
Times are unix seconds. Addresses are compared in lower case.

## Accounts

### GET /api/health
→ `{"ok": true}`

### POST /api/signup
```json
{"email": "julien@example.com", "password": "at least 10 chars", "invite": "code"}
```
→ `{"token": "…"}`

### POST /api/login
```json
{"email": "julien@example.com", "password": "…"}
```
→ `{"token": "…"}`

### POST /api/logout
→ `{"ok": true}` (also removes this session's devices)

## Mailboxes

### GET /api/mailboxes
→
```json
{"mailboxes": [{"id": 1, "email": "julien@example.com", "host": "imap.gmail.com", "status": "ok", "last_error": null, "last_sync": 1797584400}]}
```
`status`: `ok`, `error` or `auth_failed`.

### POST /api/mailboxes
```json
{"email": "julien@example.com", "password": "…", "host": "imap.example.com", "port": 993, "username": "julien"}
```
`host`, `port`, `username` optional. → `{"id": 1}`

### PUT /api/mailboxes/:id/password
```json
{"password": "…"}
```
→ `{"ok": true}`

### GET /api/credentials
For the Mac app. →
```json
{"mailboxes": [{"email": "julien@example.com", "host": "imap.gmail.com", "port": 993, "username": "julien@example.com", "password": "…"}]}
```

## Sync settings

### GET /api/sync
→ `{"interval_minutes": 5, "days": 30, "max_messages": 250}`

### PUT /api/sync
```json
{"interval_minutes": 5, "days": 30, "max_messages": 250}
```
Allowed: interval 0, 1, 5, 15, 30; days 7, 30, 90, 365; max 100, 250, 500, 1000. → `{"ok": true}`
The window (days, max_messages) applies to each folder of each mailbox.

### POST /api/sync/now
Fetches every mailbox (all folders), then answers. → `{"ok": true}`

## Folders

Folder names: `inbox`, `sent`, `drafts`, `archive`, `trash`, `spam`. The server finds each
on the mail server by its special-use flag (`\Sent`, `\Drafts`, `\Archive` or Gmail's `\All`,
`\Trash`, `\Junk`), else by the usual names. A folder the server does not have is not listed.
On Gmail, `archive` is the mail of All Mail that is in neither Inbox, Sent nor Drafts.

### GET /api/folders
→
```json
{"folders": [
  {"mailbox_id": 1, "folder": "inbox", "total": 212, "unread": 4},
  {"mailbox_id": 1, "folder": "sent", "total": 80, "unread": 0},
  {"mailbox_id": 1, "folder": "drafts", "total": 2, "unread": 0}
]}
```
Sorted by mailbox, then in the order inbox, sent, drafts, archive, trash, spam. Inbox counts
leave out snoozed mail and blocked senders.

## Messages

### Summary (the same object in every list)
```json
{
  "id": 4821, "mailbox_id": 1, "mailbox": "julien@example.com",
  "from_name": "Ann Doe", "from_addr": "ann@example.com",
  "to": "julien@example.com,bob@example.com",
  "subject": "Point projet", "preview": "Bonjour, voici…",
  "date": 1797584400, "unread": true, "starred": false,
  "folder": "inbox", "snoozed_until": null
}
```
`to`: recipients (To and Cc), lower case, comma-separated; `""` for mail fetched before this
version. `snoozed_until`: a time to come, or null.

### GET /api/messages?folder=inbox&mailbox=1&before=1797584400&limit=50
All parameters optional. `folder`: one of the six folders or `snoozed` (default `inbox`).
`mailbox`: one mailbox, else all. `before`: page back by date. `limit`: 1–200, default 50.
`inbox` leaves out snoozed mail (until in the future) and mail from blocked senders.
`snoozed` lists snoozed mail of any folder. Newest first. →
```json
{"messages": [ /* summaries */ ]}
```

### GET /api/search?q=ann facture&limit=50
Every word (case-insensitive) must be in the sender name, sender address, subject or
preview. All folders, newest first, limit 1–200, default 50. →
```json
{"messages": [ /* summaries */ ]}
```

### GET /api/messages/:id
→
```json
{
  "id": 4821, "from_name": "Ann Doe", "from_addr": "ann@example.com",
  "to": ["julien@example.com"], "cc": [], "subject": "Point projet", "date": 1797584400,
  "text": "Bonjour…", "html": "<p>Bonjour…</p>",
  "attachments": [{"index": 3, "name": "devis.pdf", "mime": "application/pdf", "size": 48213}],
  "event": {"summary": "Point projet", "start": 1797584400, "end": 1797589800, "all_day": false,
            "location": "Salle 4", "organizer": "ann@example.com", "uid": "abc-123@example.com"}
}
```
`attachments`: parts with a file name, except pictures shown inline in the HTML (those are
already in `html` as data: URLs). `index` is the part's place in the mail, for the download
route. `event`: null, or the invitation of a `text/calendar` part with METHOD:REQUEST.
`end` may be null. `all_day`: `start`/`end` are midnight UTC of the day; show them in UTC.

### GET /api/messages/:id/attachments/:index
→ the file's bytes, with `Content-Type: <mime>` and
`Content-Disposition: attachment; filename="…"; filename*=UTF-8''…`.

### GET /api/messages/:id/raw
→ the RFC 822 source, `Content-Type: text/plain; charset=utf-8`.

### POST /api/messages/:id/:action
`action`: `read`, `unread`, `star`, `unstar`, `archive`, `spam`, `notspam`, `trash`. No body.
Works in any folder: the server acts in the mail's own folder. `archive`, `spam`, `trash`
and `notspam` (to the Inbox) move the mail and remove it from its list at once; it shows in
the folder it went to after the next fetch (`notspam` starts that fetch at once). Moving a
mail to the folder it is already in (trash from Trash) does nothing and still answers
`{"ok": true}`; the mail stays in its list. A moved mail comes back with a **new id** in its
new folder, and any snooze on it is dropped. `raw`, `snooze`, `unsnooze`, `rsvp` and
`attachments` are routes of their own, not actions. → `{"ok": true}`

### POST /api/messages/:id/snooze
```json
{"until": 1797670800}
```
Only on this server, not on the mail server. Must be in the future. Snoozing again replaces
the time. When it passes, the mail is back in the Inbox list at its own date. → `{"ok": true}`

### POST /api/messages/:id/unsnooze
→ `{"ok": true}`

### POST /api/messages/:id/rsvp
```json
{"answer": "accept"}
```
`accept`, `tentative` or `decline`. Sends an iMIP reply (`text/calendar; method=REPLY`,
PARTSTAT ACCEPTED / TENTATIVE / DECLINED, same UID, SEQUENCE, DTSTART) to the organizer, from
the mailbox that got the invitation. No copy in Sent. 400 if the mail has no invitation.
→ `{"ok": true}`

## Sending and drafts

### POST /api/send
```json
{
  "mailbox": 1,
  "to": ["ann@example.com"], "cc": ["bob@example.com"], "bcc": [],
  "subject": "Re: Point projet", "text": "Merci !", "html": "<p>Merci !</p>",
  "attachments": [{"name": "photo.jpg", "mime": "image/jpeg", "data": "<base64>"}],
  "in_reply_to": 4821
}
```
Needed: `mailbox` and at least one of to/cc/bcc. `cc`, `bcc`, `html`, `attachments`,
`in_reply_to` optional. `in_reply_to` is our message id: the server sets In-Reply-To and
References from that mail's Message-ID (if that mail is gone, it sends without them). Text only: text/plain; with html:
multipart/alternative; with files: multipart/mixed. A copy goes in Sent (Gmail keeps one by
itself). Body up to 40 MB. → `{"ok": true}`

### POST /api/drafts
Same body as /api/send; nobody to send to is fine.
```json
{"mailbox": 1, "to": ["ann@example.com"], "cc": [], "bcc": [], "subject": "Idée", "text": "À finir"}
```
Appended to the mailbox's Drafts folder with `\Draft \Seen`, then the mailbox is fetched
(it shows in `GET /api/messages?folder=drafts` once that fetch is done). No id is returned.
Drafts can't be changed in place: to edit one, POST the new one, then DELETE the old id.
→ `{"ok": true}`

### DELETE /api/drafts/:id
`id`: a message of folder `drafts`. Erased on the mail server (`\Deleted` + UID EXPUNGE;
refused on a server without UIDPLUS) and here. → `{"ok": true}`

## Blocked senders

### GET /api/blocked
→ `{"blocked": ["spam@example.com"]}`

### POST /api/blocked
```json
{"addr": "spam@example.com"}
```
Their mail leaves the Inbox list and counts, and no longer notifies. It stays on the mail
server and in search. → `{"ok": true}`

### DELETE /api/blocked/:addr
`addr` URL-encoded (`spam%40example.com`). → `{"ok": true}`

## Categories

Every mail in a list has `"category"`: `people`, `orders` or `others`. One rule, here, for
every app: the category chosen for the sender (below), then order words (order, receipt,
commande, facture, colis…), then bulk mail (an unsubscribe link, a no-reply address), else
`people`.

### GET /api/categories
→ `{"categories": {"shop@example.com": "orders"}}`

### PUT /api/categories
```json
{"addr": "shop@example.com", "category": "orders"}
```
This sender's mail, past and future, is in that category on every device. `"category": null`
forgets the sender. → `{"ok": true}`

## People

### GET /api/people/:addr
`addr` URL-encoded. →
```json
{
  "addr": "ann@example.com", "name": "Ann Doe",
  "from_them": 42, "from_you": 17, "since": 1766000000,
  "messages": [ /* summaries of mail from them, newest first, at most 100 */ ]
}
```
`from_them`: mail from them in every folder but Sent. `from_you`: Sent mail with them in To
or Cc. `since`: the oldest of both, or null. Counts cover only the mail the server keeps
(the sync window).

## New mail, live

`GET /api/events?after=N` waits up to 25 s and answers `{seq, mails: [{id, mailbox, uid, who, subject, kind}]}`:
the account's new Inbox mail fetched after event N, or `mails: []` when none came. Without `after`
(or with a number from before a server restart) it answers at once with the number to start from.
Ask again with `after=seq` straight away. Kept in memory only: a restart forgets the last events.
The Mac listens here while signed in and shows the banners; the iPhone gets APNs.

## To-do (OpenTodo)

The account's OpenTodo server and token, shared by every device signed in to it. The token
is kept sealed and never sent back.

### GET /api/integrations/opentodo
→ `{"url": "https://todo.example.com", "has_token": true}` (`""` and `false` when not set)

### PUT /api/integrations/opentodo
```json
{"url": "https://todo.example.com", "token": "ot_…"}
```
`token` empty or missing: the saved one is kept, unless `url` changed (a token goes only to
the server it was made on). → `{"ok": true, "has_token": true}`

### DELETE /api/integrations/opentodo
→ `{"ok": true}`

### POST /api/todo
```json
{"title": "Subject", "description": "From …", "message_id": "<…@…>", "key": "lofimail-…"}
```
The server posts the task to OpenTodo (`POST /api/v1/tasks`), due today (Paris). `message_id` and `key` are
optional; the same `key` twice gives one task. → `{"ok": true}`. Not set: 400. OpenTodo
refused or unreachable: 502 with its reason (never 401).

## Notifications

### POST /api/devices
```json
{"token": "<apns hex>", "env": "production", "kinds": ["people", "orders"]}
```
→ `{"ok": true}`. Only new Inbox mail notifies, never from a blocked sender.

### POST /api/devices/test
```json
{"token": "<apns hex>"}
```
→ `{"ok": true}`

### DELETE /api/devices/:token
→ `{"ok": true}`
