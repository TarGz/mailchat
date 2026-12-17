# Features request

This file tracks feature requests in the repo. Keep it up to date so any agent working on the code (Claude Code, etc.) knows what's planned before making changes.

## How to use this file

- Add a new entry under **Open** when you think of a feature.
- Remove the entry once implemented — it's recorded in `version.js` and the commit, not here.
- Keep descriptions short but precise and short, very close from the USER prompt, One title on short descritpion 100 char MAX

---

## Open

### Version iPad de l'app
Aujourd'hui iPhone seulement. Ajouter l'iPad au projet, puis une mise en page iPad : liste à gauche, mail à droite.

### iPhone : toucher une notification ouvre le mail
Pas seulement l'app. Le serveur envoie déjà l'id du mail dans la notification (`message`).

### iPhone et Mac : login via Bitwarden et Face ID / Touch ID
iPhone : Associated Domain + AASA (Team ID). Mac (egui, pas d'AutoFill) : Touch ID sur le mot de passe MailChat.

### Touch ID au lieu des mots de passe
Ne plus taper le mot de passe du trousseau à chaque mise à jour : Touch ID à la place.

## Notes for the agent

- Check this file before starting any task involving the affected areas.
- Do not remove an entry without confirming the implementation.
- Once implemented, remove the entry here and record it in `version.js` and the commit.
- If you think of a useful feature while working, add it here instead of just building it silently.
