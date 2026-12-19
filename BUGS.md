# Bugs

This file tracks known bugs in the repo. Keep it up to date so any agent working on the code (Claude Code, etc.) knows the current state before making changes.

## How to use this file

- Add a new entry under **Open** when you find a bug.
- Keep descriptions short but precise and short, very close from the USER prompt, One title on short descritpion 100 char MAX
- Remove the entry once implemented — it's recorded in `version.js` and the commit, not here.

---

## Open

### iPhone : Drafts affiche 1 mais la liste est vide
Le menu des boîtes compte 1 brouillon, le dossier Drafts dit « Nothing in Drafts ».

### Quitting too soon loses the action
Quit within 5 s of Send, archive, delete or spam: the mail is not sent, the move is not done.

### A move can fail without a word
If the password can't be read, an archived mail stays hidden here but is still in the server Inbox.

### A stalled connection blocks sync
sync::connect has no time limit: the account stays on "Syncing" until MailChat is relaunched.

### Moving a mail twice is local only
A mail moved this session, or in Trash, says "Archived" but nothing is sent to the server.

### Plain EXPUNGE on servers without MOVE
Moving a mail also erases mail that another app marked as deleted in that folder.

### Undo can unmark a spam sender
Mark X as spam, archive another mail from X, press Undo: X is no longer a spam sender.

### Received attachments are not shown and can't be saved
A mail with a PDF attached shows no attachment in the reader, and there is no way to download it.

### Mail archivé encore visible dans la liste
En mode test, un mail archivé reste dans Primary et n'apparaît pas dans Archive.

## Notes for the agent

- Check this file before starting any task involving the affected areas.
- Do not close/remove an entry without confirming the fix.
- If you find a new bug while working, add it here instead of just fixing it silently.
