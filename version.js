// Lofimail version. Must match `version` in app/Cargo.toml, which the binary reads.
// Every commit bumps both together and adds an entry at the top of CHANGELOG.
const VERSION = "0.42.3";

const CHANGELOG = [
  {
    version: "0.42.3",
    date: "2026-12-31",
    changes: [
      "iPhone/iPad: after a swipe, the next mail slides up into place instead of appearing at once behind the sliding row",
      "iPhone/iPad: search shows \"Searching all mailboxes…\" while it runs, and no longer the last search's mail under new words",
    ],
  },
  {
    version: "0.42.2",
    date: "2026-12-31",
    changes: [
      "iPhone/iPad: a swiped mail waits for its row to slide out and the gap to close (0.4 s) before it shows in Read or Archived",
    ],
  },
  {
    version: "0.42.1",
    date: "2026-12-31",
    changes: [
      "iPhone/iPad: a mail row opens with a button instead of a tap gesture, which fought the swipe and slowed the drag",
      "iPhone/iPad: Text mode shows a newsletter's Markdown links ([^**Read Online**^](url)) as their words, linked",
    ],
  },
  {
    version: "0.42.0",
    date: "2026-12-31",
    changes: [
      "iPhone/iPad: a conversation has the HTML / Text switch too; HTML shows each mail as designed, full width",
      "iPhone/iPad: a swiped mail slides out of the list in one movement, instead of the swipe closing then the row jumping away",
    ],
  },
  {
    version: "0.41.2",
    date: "2026-12-29",
    changes: [
      "Add to todo: the same mail added again another day stays one task, without an error (server)",
    ],
  },
  {
    version: "0.41.1",
    date: "2026-12-29",
    changes: [
      "Add to todo: the task is due today in OpenTodo, so TADAH shows it at once (server)",
    ],
  },
  {
    version: "0.41.0",
    date: "2026-12-25",
    changes: [
      "iPhone/iPad: search also asks the mail servers, however old the mail, as the Mac does (server/src/find.rs)",
      "A mail found that way opens like any other, never shows in a folder list, and is dropped by the sync after a week",
    ],
  },
  {
    version: "0.40.1",
    date: "2026-12-23",
    changes: [
      "Mac: a click on a new mail notification opens that mail, even when Lofimail was closed",
    ],
  },
  {
    version: "0.40.0",
    date: "2026-12-20",
    changes: [
      "Home: Read and Archived folded at the bottom of the screen, pushed down when new mail fills it",
      "iPhone/iPad: swipe a mail right for Archive or Spam, left for Read (Unread on a read mail)",
      "iPhone/iPad: swipe the Read row right to archive all of it, left to mark it all unread",
      "Everything read: Read stays folded at the bottom instead of opening big",
      "In a mail (iPhone, iPad, Mac): swipe right archives, swipe left keeps it in Read; both open the next mail",
      "Mac: mouse over a mail shows Read first; mouse over Read shows Archive all and All unread",
      "Mac: ⌘R checks for new mail everywhere (Reply has no shortcut)",
      "Design: FigCraft mockup of the Read and Archived home (iPhone, iPad, Mac)",
    ],
  },
  {
    version: "0.39.0",
    date: "2026-12-20",
    changes: [
      "Server: one sorting rule for every app (your Move to…, then order words in French and English, then bulk mail, else People)",
      "Server: keeps the senders you moved (GET/PUT /api/categories) and sends each mail's category",
      "iPhone/iPad: … → Move to People / Orders / Others, for this sender's past and future mail",
      "Mac: Move to… and Revoke memory are kept on the server; the Mac reads them at each sync",
      "Mac and iPad: category icons as on iPhone (person, bag, document)",
    ],
  },
  {
    version: "0.38.2",
    date: "2026-12-20",
    changes: [
      "Mac: opening a mail marks only that mail read, not every mail of its sender that day",
      "Mac: the mail that opens by itself after a swipe to Archive or Spam stays unread",
      "Mac: \"N other messages from …\" marks those mails read when it shows them",
      "iPhone/iPad: the HTML/Text switch in a conversation's Original sheet sits under the subject",
    ],
  },
  {
    version: "0.38.1",
    date: "2026-12-20",
    changes: [
      "iPhone/iPad: the HTML/Text switch shows for every mail with HTML, and in a conversation's Original sheet",
    ],
  },
  {
    version: "0.38.0",
    date: "2026-12-20",
    changes: [
      "Server: new GET /api/events tells signed-in apps about new mail as soon as the server fetches it",
      "Mac: listens to the server and shows the new-mail banner without waiting for its own sync",
      "Mac: one banner per mail, even when the server and the Mac's own sync both see it",
    ],
  },
  {
    version: "0.37.2",
    date: "2026-12-20",
    changes: [
      "Mac: new-mail banners show even when Lofimail is the front app (macOS dropped them before)",
      "Mac: Settings → Notifications → Send Test Banner shows a banner at once",
    ],
  },
  {
    version: "0.37.1",
    date: "2026-12-19",
    changes: [
      "Design: FigCraft file of the iPhone screens added to the repo",
    ],
  },
  {
    version: "0.37.0",
    date: "2026-12-19",
    changes: [
      "Server: the account keeps its OpenTodo address and token (sealed, never sent back) and posts Add to Todo tasks itself",
      "iPhone/iPad/Mac: Settings → To-do reads and writes the account; a token kept on the device moves to the account once",
      "A new OpenTodo address drops the saved token: a token only goes to the server it was made on",
    ],
  },
  {
    version: "0.36.1",
    date: "2026-12-19",
    changes: [
      "Server: a mail id is never given twice (a deleted mail's id went to the next mail)",
      "iPhone/iPad: a replaced draft leaves the Drafts list instead of hiding its id, so the new draft shows",
    ],
  },
  {
    version: "0.36.0",
    date: "2026-12-19",
    changes: [
      "iPhone/iPad: Settings → To-do, as on the Mac: Add to Todo sends to Reminders or OpenTodo (server address and token, kept in the keychain)",
    ],
  },
  {
    version: "0.35.2",
    date: "2026-12-18",
    changes: [
      "iPhone/iPad: Archive All Read Mail has one Undo that brings every mail back (Undo used to bring back only the last one)",
    ],
  },
  {
    version: "0.35.1",
    date: "2026-12-18",
    changes: [
      "iPhone: last mockup details: folder icons in ink, file icons in rust, To chip spacing, invitation without category nor Next hint, snooze sheet as tall as its choices",
    ],
  },
  {
    version: "0.35.0",
    date: "2026-12-18",
    changes: [
      "iPhone: every screen redrawn to the FigCraft mockup: home, mailbox menu, home and reader \"…\" menus, reader, conversation, compose, search, settings",
      "iPhone: round sender avatars with two initials, no mailbox badge; blue unread dot; white tab bar opening on Today",
      "iPhone: folders Sent, Drafts, Archive, Trash, Spam and Snoozed in the mailbox menu",
      "iPhone: Snooze, Not Spam, Block Sender and Blocked Senders, Show Original, Open in Browser, Add to Todo (Reminders)",
      "iPhone: invitations with Accept / Maybe / Decline, attachments to open, sender page, search across every folder with commands first",
      "iPhone: compose with Cc / Bcc, attachments, bold and links; Cancel saves a draft; a draft reopens in compose",
      "Server: fetches Sent, Drafts, Archive, Trash and Junk besides the Inbox; search, folders, snooze, blocked senders, people, attachments, raw source, RSVP, drafts, send with cc/bcc/html/attachments",
      "Server: messages table rebuilt with a folder column, every mail and id kept",
      "Mac: lines of dashes, Teams help lines and legal disclaimers are dropped from the bottom of mails",
    ],
  },
  {
    version: "0.34.0",
    date: "2026-12-18",
    changes: [
      "iPhone/iPad: Settings → Sync opens, with the Mac's settings and defaults (check every 5 minutes, last 30 days, 250 messages), kept by the server",
      "iPhone/iPad: Refresh Now makes the server read the mailboxes right away",
      "iPhone/iPad: a conversation is the same subject from the same sender, so opening one receipt no longer marks other senders' receipts read",
      "iPhone/iPad: stars come from the mail server (\\Flagged), as on the Mac",
      "iPhone/iPad: mail hidden by an archive the server never got comes back; archive, spam and delete wait for Undo to expire",
      "iPhone/iPad: the version shown is the project's (0.34.0), not 0.1.0",
      "Server: keeps the mail of the account's Sync window (default 30 days, 250 messages), like the Mac, and stores the star",
      "Mac: read state and archive are refreshed for every mail shown, even older than the window",
      "Mac: `--check-sync` compares the mail server's unread mail with the Mac, read-only",
      "Builds: TestFlight build number taken from App Store Connect; GitHub no longer builds the iPhone app on each push",
    ],
  },
  {
    version: "0.33.3",
    date: "2026-12-18",
    changes: [
      "Builds: the Mac Studio builds everything, driven from the MacBook Pro over SSH",
      "scripts/ios-testflight.sh: builds the iPhone/iPad app on the Mac Studio and uploads it to TestFlight, with one signing certificate kept in the Mac Studio's build keychain",
      "scripts/release-mac.sh: builds the Mac app on the Mac Studio, with the light/dark icon, and publishes the GitHub Release",
    ],
  },
  {
    version: "0.33.2",
    date: "2026-12-18",
    changes: [
      "iPhone and iPad: the list reloads from the server each time the app comes back, so mail read on the Mac or another device shows as read",
      "iPhone and iPad: read, unread, star, archive, spam and delete wait in a queue until the server confirms them, and go again if they failed",
      "iPhone and iPad: mail read before the server could mark it read is sent once to the server",
      "iPad: opening the mailbox menu no longer crashes the app",
    ],
  },
  {
    version: "0.33.1",
    date: "2026-12-18",
    changes: [
      "Mac: HTML / Text switch at the top right of an open mail, when it has an HTML version",
      "Mac: the … of an open mail has Reply All, Forward and Add to todo (T); the todo button left the bottom bar",
      "Mac: releases are built on this Mac with scripts/release-mac.sh; the GitHub workflow only runs by hand",
    ],
  },
  {
    version: "0.33.0",
    date: "2026-12-18",
    changes: [
      "iPad: the mailbox title opens a menu as on the Mac: All Inboxes, Starred, each mailbox with a dot when it has unread mail, Add Account and the gear for Settings",
      "iPad: one … next to the sync time holds the list tools: Unread Only, Mark All as Read, Archive All Read Mail, Refresh Now",
      "iPad: an open mail has a bottom bar with Archive, Star, Spam, … and Reply; … holds Reply All, Forward, Mark as Unread and Delete",
      "iPad: New Message opens in a centred sheet over the list",
      "Server: delete moves the mail to the mail server's Trash",
    ],
  },
  {
    version: "0.32.2",
    date: "2026-12-18",
    changes: [
      "iPhone: tapping a new-mail notification fetches the mail if needed, then opens it",
    ],
  },
  {
    version: "0.32.1",
    date: "2026-12-18",
    changes: [
      "Server: read, unread, star, unstar, archive and spam from the iPhone are now done on the mail server, so they show on the Mac and survive a reinstall",
    ],
  },
  {
    version: "0.32.0",
    date: "2026-12-18",
    changes: [
      "The app is renamed Lofimail: Mac window, menu, About and settings, iPhone and iPad name and screens, release zip, notification title",
      "Bundle IDs, keychain entries, data folders and the server address stay the same, so nothing is lost",
      "iPhone: reading from an unread mail goes through unread mails only, then back to the list after the last one",
      "iPad: the list looks like the Mac: one white card, no colour bars, Already read as its own card",
      "Design: redesign of iPhone, iPad and Mac in design/mailchat-redesign.figcraft (FigCraft) and design/redesign-iphone.html",
    ],
  },
  {
    version: "0.31.0",
    date: "2026-12-17",
    changes: [
      "iPad: the app installs on iPad, landscape and portrait",
      "iPad: home laid out as on the Mac (wide search, tabs with counts, list tools, one line per mail)",
      "iPad: an open mail shows in a centred column with up/down to the previous or next mail",
    ],
  },
  {
    version: "0.30.0",
    date: "2026-12-17",
    changes: [
      "iPhone: each chat bubble has an Original link that opens the whole mail",
      "iPhone: a bubble with only a signature shows the mail's subject",
      "iPhone: Text mode of an HTML mail puts each block and table cell on its own paragraph, with numeric entities decoded",
      "Design: iPad prototype close to the Mac app, landscape and portrait",
    ],
  },
  {
    version: "0.29.5",
    date: "2026-12-17",
    changes: ["iPhone: a mail whose text part is HTML (PayPal…) or missing shows readable text in Text mode and in conversations, not the HTML source"],
  },
  {
    version: "0.29.4",
    date: "2026-12-17",
    changes: ["iPhone: in Text mode \"( https://… )\" shows as the short site link, without the brackets"],
  },
  {
    version: "0.29.3",
    date: "2026-12-17",
    changes: ["iPhone: Text mode and conversation bubbles drop empty space: blank lines (even made of invisible characters) become one, runs of spaces become one"],
  },
  {
    version: "0.29.2",
    date: "2026-12-17",
    changes: ["iPhone: in Text mode a long web address shows as its site (\"bnpparibas.com ↗\"), still a link"],
  },
  {
    version: "0.29.1",
    date: "2026-12-17",
    changes: ["iPhone: links and mail addresses can be touched in Text mode and in conversation bubbles; \"label<https://…>\" shows as the label, linked"],
  },
  {
    version: "0.29.0",
    date: "2026-12-17",
    changes: ["iPhone: sender pictures, as on the Mac: the person's Gravatar photo, else their website's logo (never for gmail.com and other shared providers); kept two weeks on the iPhone"],
  },
  {
    version: "0.28.3",
    date: "2026-12-17",
    changes: ["iPhone: conversation bubbles show only the new words, like a chat: no signature, no quoted mail (Gmail, Outlook, French and English), no \"Sent from my iPhone\""],
  },
  {
    version: "0.28.2",
    date: "2026-12-17",
    changes: ["Server: images pasted in a mail (cid:) show on the iPhone; they go in the mail's HTML as data: addresses"],
  },
  {
    version: "0.28.1",
    date: "2026-12-17",
    changes: ["iPhone: the app's version and build number at the bottom of Settings"],
  },
  {
    version: "0.28.0",
    date: "2026-12-17",
    changes: [
      "iPhone: Settings → This iPhone → New mail notifications now has People, Orders and Others switches (People on by default) and a Send Test Notification button that says what is wrong when nothing arrives",
      "iPhone: registers for notifications again each time the app comes back, so a server that missed it gets it",
      "Server: each iPhone keeps its kinds of mail to notify; POST /api/devices/test sends a test notification to this iPhone",
    ],
  },
  {
    version: "0.27.1",
    date: "2026-12-17",
    changes: ["Server: sending reaches the outgoing server over IPv4 first (IPv6 to Infomaniak hangs from the server), the certificate still checked against its name"],
  },
  {
    version: "0.27.0",
    date: "2026-12-17",
    changes: ["Server: sends mail from the iPhone (POST /api/send) through the mailbox's own outgoing server, with the same password, and keeps a copy in Sent (Gmail keeps its own)"],
  },
  {
    version: "0.26.1",
    date: "2026-12-17",
    changes: ["iPhone build: runs on macOS 15 with Xcode 26, because macOS 26 machines on GitHub were never free"],
  },
  {
    version: "0.26.0",
    date: "2026-12-17",
    changes: [
      "iPhone: notifications of new mail from people; iOS asks once after sign-in; Settings → This iPhone → New mail notifications turns them off",
      "Server: keeps each iPhone's notification token (POST /api/devices, forgotten on sign-out) and sends new mail from people through Apple (APNS_KEY_PATH, APNS_KEY_ID, APNS_TEAM_ID); more than three at once make one notification",
    ],
  },
  {
    version: "0.25.0",
    date: "2026-12-17",
    changes: ["iPhone: HTML / Text switch on a mail, next to its category; the choice is kept for the next mails"],
  },
  {
    version: "0.24.5",
    date: "2026-12-17",
    changes: ["iPhone: built on macOS 26 with Xcode 26, which App Store Connect now requires"],
  },
  {
    version: "0.24.4",
    date: "2026-12-17",
    changes: ["iPhone: TestFlight build uses an Admin API key, which may create the distribution certificate"],
  },
  {
    version: "0.24.3",
    date: "2026-12-17",
    changes: ["iPhone: one GitHub job builds and sends to TestFlight on the same Mac, so it waits for one Mac only"],
  },
  {
    version: "0.24.2",
    date: "2026-12-17",
    changes: ["iPhone: TestFlight build back to automatic signing, now that an iPhone is registered"],
  },
  {
    version: "0.24.1",
    date: "2026-12-17",
    changes: ["iPhone: the TestFlight build signs for distribution, so it needs no registered iPhone"],
  },
  {
    version: "0.24.0",
    date: "2026-12-17",
    changes: ["iPhone: each GitHub build signs the app and sends it to TestFlight (App Store Connect API key)"],
  },
  {
    version: "0.23.0",
    date: "2026-12-17",
    changes: [
      "iPhone: add a mailbox (Settings → Mailboxes → Add Mailbox, or Add a Mailbox on an empty inbox); the server tries the password, finds the IMAP server, and fetches the mail",
      "iPhone: Server settings (IMAP server, port, username) for addresses the server can't guess; app password hint for Gmail, iCloud and Yahoo",
    ],
  },
  {
    version: "0.22.0",
    date: "2026-12-17",
    changes: ["iPhone: create a MailChat account from the sign-in screen (No account yet? Create One), with the invitation code"],
  },
  {
    version: "0.21.2",
    date: "2026-12-17",
    changes: ["iPhone: the GitHub build keeps the app as MailChat-simulator.zip, to try it on Appetize"],
  },
  {
    version: "0.21.1",
    date: "2026-12-17",
    changes: ["iPhone: fix the build (links in a mail open in Safari)"],
  },
  {
    version: "0.21.0",
    date: "2026-12-17",
    changes: [
      "New: ios/, the MailChat iPhone app (SwiftUI, iOS 18), signed in with the MailChat account",
      "iPhone: Today / People / Orders / Others tabs and Starred; swipe left archives, swipe right moves to Spam, with Undo",
      "iPhone: search, reader with swipe to archive or spam and pull past the end for the next mail, conversations as chat, compose with signature",
      "iPhone: Settings with MailChat Account, Mailboxes, Signatures (Simple, Business, Creator, Custom) and Appearance (Automatic, Light, Dark and their themes)",
      "GitHub Actions builds the iPhone app on macOS with XcodeGen (.github/workflows/ios.yml)",
      "design/ios-prototype.html: the clickable iPhone prototype",
    ],
  },
  {
    version: "0.20.0",
    date: "2026-12-17",
    changes: [
      "New: server/, the MailChat server (mailchat.terraz.org): accounts with an invitation code, mailboxes kept with their password encrypted, Inbox fetched every 3 minutes, IMAP connections with time limits and IPv4 first",
      "Settings → Accounts → MailChat account: create an account or sign in; this Mac's mailboxes are sent to the server",
      "Signed in, the MailChat password is the only one: mailbox passwords come from the account and stay in memory, and a new Mac gets its mailboxes on sign-in",
      "Each mail account card shows how it stands on the MailChat server; Send My Mailboxes to the Server sends them again",
    ],
  },
  {
    version: "0.19.0",
    date: "2026-12-17",
    changes: [
      "Drafts: menu → Drafts (⌥⌘4) shows each account's Drafts folder; click a draft to carry on writing it",
      "Save draft (⌘S) in the editor saves to the server's Drafts folder, even with no recipient yet; sending or discarding a draft removes it",
      "The window buttons sit in a rounded tab that slides out of the top-left corner when the pointer comes near",
      "Editor top bar: buttons on one line, lower, further from the window buttons",
      "Settings redrawn: wider sidebar, large page titles, rounder cards with hairlines between rows, new bell, hand and signature icons",
      "Settings → Signatures: its own page; Edit opens an editor with four styles (Simple, Business, Creator, Custom), fields and the mail as sent",
      "A social profile link from any platform shows only @name in the signature",
    ],
  },
  {
    version: "0.18.0",
    date: "2026-12-16",
    changes: [
      "Categories renamed People, Orders and Others, all the same length",
      "Each category chip has its own colour: People rust, Orders green, Others blue",
      "The account colour wash and outline on mail rows are gone, with their four sliders",
      "Notification setting renamed People only",
    ],
  },
  {
    version: "0.17.0",
    date: "2026-12-16",
    changes: [
      "Settings → Appearance → Mail rows: wash strength and length, outline strength and length, corners at the list ends and between rows. One set for light mode, one for dark mode",
      "Every sender picture is round: photos, initials and logos",
      "Rows between the ends of a list get a small rounding instead of sharp corners",
      "The row outline is one smooth line: the darker dots along the edge are gone",
      "Light Gray is the default light background; the old default is now named Paper",
    ],
  },
  {
    version: "0.16.0",
    date: "2026-12-16",
    changes: [
      "A signature per account (Settings → Accounts), edited visually: bold (⌘B) and links (⌘K). Sent as an HTML part with a plain-text twin",
      "Add to to-do: the ✓ button in the reader, or T, sends the mail to Reminders or to OpenTodo (Settings → To-do), with sender, date, links and an excerpt",
      "The reader's ··· menu redrawn as a macOS menu, with shortcuts",
      "Main page redesign: big search field, gear for Settings, icon tabs with unread counts, a tools bar (unread only, mark all read, sync state, refresh, compact)",
      "Each mail shows its account by a soft wash of the account's colour and a fading outline; the colour is set per account in Settings → Accounts",
      "Sender pictures: the person's Gravatar photo, or else the logo of the sender's website, kept on the Mac for two weeks. Shared mail providers never give their logo",
      "Mail lists rounded like the tab bar: the first row rounded on top, the last on the bottom, straight rows between",
    ],
  },
  {
    version: "0.15.0",
    date: "2026-12-15",
    changes: [
      "Archive is the server's archive folder: the tab shows what that IMAP folder holds, archived from MailChat, the webmail or the phone. On Gmail, it is All Mail without the Inbox, Sent and drafts",
      "A mail that leaves the Inbox on another device leaves the list. It used to be shown as archived, whatever had happened to it",
      "Archived mail stays after a relaunch",
      "⌘ + scroll opens the next or previous mail, from anywhere in the mail. Plain scrolling only reads: reaching the end no longer changes mail",
      "Each mail opens at its top, and the reader has no scroll bar",
    ],
  },
  {
    version: "0.14.0",
    date: "2026-12-15",
    changes: [
      "Reader gestures: swipe left archives, swipe right marks as spam. The action happens when the fingers lift past the line; lifted before it, the mail comes back",
      "Scrolling on past the end of a mail opens the next one, past the top the previous one. With a mouse, Shift + wheel swipes",
      "Opened among the unread, the last unread is the end: scrolling past it goes back to the list instead of into the read mail",
      "Test mode: launched with --test-mail, the app shows made-up mail named after its tab (Today unread mail #1…) and never touches the real settings, cache or accounts",
    ],
  },
  {
    version: "0.13.1",
    date: "2026-12-15",
    changes: [
      "The source files of the chat-bubble icon are kept in the repository: the light and dark iconsets, their settings and the 1024 px renders",
    ],
  },
  {
    version: "0.13.0",
    date: "2026-12-15",
    changes: [
      "Primary, Orders and Other are laid out like Today: unread mail on top, read mail folded into Already read below",
    ],
  },
  {
    version: "0.12.0",
    date: "2026-12-15",
    changes: [
      "The app icon follows light and dark mode: the chat bubbles, black and glitched in dark, orange gradient and flat in light. app/assets/AppIcon.icon is compiled into Assets.car by the release workflow and macOS 26 switches it with the system appearance",
      "Inside the app, MailChat no longer sets its own Dock icon, so the Dock shows the icon that follows the mode. MailChat.icns is the new icon in dark, for older macOS",
    ],
  },
  {
    version: "0.11.1",
    date: "2026-12-15",
    changes: [
      "Updates use the certificates trusted by macOS. On a network that inspects traffic, the download used to fail with \"invalid peer certificate: UnknownIssuer\"",
    ],
  },
  {
    version: "0.11.0",
    date: "2026-12-14",
    changes: [
      "The search field stays where it is, at the top left: you type in it and the results drop down right below. The window in the middle of the screen is gone",
      "Enter opens a results page that searches all your mail on the server, however old, in every account at once. Mail on this Mac shows straight away and the rest joins it as each account answers",
      "An old message opens from the results with the full reader: both views, reply, star, delete. Before a change is sent, the server is asked again that it is the same message",
      "Gmail is searched in one go through All Mail. Other servers are searched folder by folder, except Trash, Junk and Drafts",
      "Better text view: it is now built from the designed version of a mail, so titles, bold, lists, quotes and links are kept. Text-only mail no longer breaks in the middle of a sentence",
      "Every mail opens on the text view",
      "On an opened mail, A archives and S marks as spam. Snooze has no shortcut any more: it stays on its button and in the menu",
      "Settings → Appearance: Light, Dark or Follow system, with one color for each. The choice is saved and shared between your Macs; it used to be forgotten at every launch",
      "Pressing ⌥ twice while writing no longer replaces the draft with an empty reply",
      "Star, read and move changes are tracked per folder, so two messages with the same number in two folders can't be mixed up",
    ],
  },
  {
    version: "0.10.0",
    date: "2026-12-12",
    changes: [
      "The original view shows the designed (HTML) version of a message inside the window, pictures included. It used to show raw text and a button to the browser",
      "Links are clickable in both views. The reader view used to strip them: the label now carries the link, and hovering shows the address",
      "Mail that only has an HTML version keeps its links in the reader view",
      "A message read from the local cache downloads its original again when opened, so the HTML view also works after a relaunch",
      "Scripts, frames and forms in a mail are blocked, and only web and mail addresses can be opened from one. Remote pictures do load",
      "Open original in browser, Show source and Copy source sit under the page; the full headers are in Show source",
    ],
  },
  {
    version: "0.9.0",
    date: "2026-12-06",
    changes: [
      "Sender page: every address has one, with the name, the address, how many messages you have exchanged and the whole history with that person",
      "Clicking a message opens that message. It used to drop you on the sender view, because a thread here groups by sender and day",
      "Address completion in the To field, built from the mail you already have — senders and recipients both, ranked by how often they appear. There is no access to the macOS address book, and the mail turns out to be the better source anyway",
      "Completion survives an @ being typed: it matches the start of the address, the local part on its own, and each word of the name, ignoring dots and dashes",
      "Your own addresses are offered too. Writing to yourself is a normal thing to do",
      "Recipients are chips with a cross to remove one, and a field to add the next. The comma-separated string was fine to send and miserable to edit",
      "A recipient becomes a chip on Enter, a comma or a click in the list — never because the text happens to contain an @, which used to swallow the field mid-address",
      "Clicking a suggestion works. The list stayed open only while the field had focus, so pressing a row closed it before the click landed",
      "Typing an address and hitting Send without pressing Enter no longer sends to nobody",
      "URLs are stripped from message previews. A newsletter was unreadable under its own links",
      "The invitation card is drawn on the message that carries the invitation, not on the thread",
    ],
  },
  {
    version: "0.8.0",
    date: "2026-12-06",
    changes: [
      "Calendar invitations: a card above the message with the title, the time, the place, the organiser and who else is invited, and three answers — Accept, Maybe, Decline",
      "Answering sends a proper iMIP reply to the organiser by SMTP. It is plain mail, so it works the same on Infomaniak and on Google, with no account to connect and no permission to grant",
      "The reply copies the invitation's UID and SEQUENCE and stamps itself with a fresh DTSTAMP — get those wrong and the organiser's server records a second event instead of your answer",
      "Nothing is written to a calendar. Both providers file invitations themselves once the account is set up in Calendar.app, so MailChat writing them too would only produce duplicates. The EventKit code and its per-account setting were built, then removed for that reason",
      "A cancellation shows as cancelled; the calendar drops the event on its own",
      "The invitation is read when the mail arrives and kept in the local cache: the card is still there after a relaunch, when the raw message is gone",
      "MailChat takes ownership of its keychain entries once per Mac. They were created under an ad-hoc signature that no longer exists, which is why macOS asked for the login password at every launch",
    ],
  },
  {
    version: "0.7.0",
    date: "2026-12-06",
    changes: [
      "Hover a message in the list and five buttons appear on its right: archive, spam, reply, star, delete. No need to open a message to deal with it",
      "Clicking one of them does not open the message",
      "The buttons light up on hover: a pale disc under the icon, which goes from grey to ink",
      "The hover is tested on the row geometry, not on egui hover: the buttons sit inside the row and stole it, which made the panel flicker in and out",
      "New Starred tab after Other, shortcut 5",
    ],
  },
  {
    version: "0.6.1",
    date: "2026-12-06",
    changes: [
      "Turning notifications on now asks macOS straight away. The request only ran at launch, so switching them on left the toggle green with nothing registered until the next start",
    ],
  },
  {
    version: "0.6.0",
    date: "2026-12-06",
    changes: [
      "Update and restart: the About page now installs the update instead of only pointing at the release page. It downloads the zip, puts the new app in place of the running one and relaunches",
      "The swap happens in the folder next to the app, never through /tmp: a rename across volumes fails, and the system temp folder is a different volume from your home",
      "If the new app cannot be put in place, the old one is moved back: the Mac is never left without MailChat",
      "The button only appears when the release has a build and MailChat is running from its .app; from a bare binary there is nothing to replace",
    ],
  },
  {
    version: "0.5.2",
    date: "2026-12-06",
    changes: [
      "The release build never started: it asked for macos-14, a runner label GitHub no longer serves, so every job was cancelled in two seconds without a word. Now macos-latest",
      "The icon was never copied into the released bundle: every published MailChat.app had a blank icon",
      "One bundle identifier everywhere (org.terraz.mailchat): the released app was a different app to macOS, so it asked for notification permission again and appeared twice in System Settings",
    ],
  },
  {
    version: "0.5.1",
    date: "2026-12-06",
    changes: [
      "Mark all as read can be undone, Targz, 2026-12-06. It had no Undo, and since changes now reach the server one click marked a whole mailbox read everywhere, with no way back",
      "The Undo puts the flag back only on the messages the click actually changed, never on the ones that were already read",
      "The toast says how many were marked instead of Everything is read, and says nothing to undo when there was nothing unread",
    ],
  },
  {
    version: "0.5.0",
    date: "2026-12-06",
    changes: [
      "The mail is kept on this Mac between launches: the app opens on the messages it already has instead of an empty list",
      "A sync now downloads only what is new. Before, the already-known UID check read the in-memory list, which was empty at launch, so every launch pulled the whole window again",
      "The cache lives in the system cache folder, never in iCloud Drive: settings follow you between Macs, mail should not cross the network",
      "Written through a temporary file and a rename, so an interrupted write leaves the previous cache rather than an unreadable one",
      "The raw source of a message is not cached; it is fetched again when that message is opened",
      "Sidebar: Memory & Preferences is now just Memory, which is what fits",
    ],
  },
  {
    version: "0.4.1",
    date: "2026-12-06",
    changes: [
      "Settings were cut off on the right: the sidebar, gutters and page asked for 1148px in a window that opens at 940",
      "Sidebar 240 → 196, page gutters 44 → 26, and the page now follows the window width instead of demanding 820",
      "Page titles 27 → 21, their icons 30 → 24, less air under the header",
      "Notification permission is asked on the first frame, not during startup, and the completion blocks are kept alive — before this the request never reached macOS and the app never appeared in System Settings",
    ],
  },
  {
    version: "0.4.0",
    date: "2026-12-06",
    changes: [
      "macOS notifications for new mail: one banner for one message, a counted banner when several land together",
      "Notifications go through UserNotifications.framework, not the old NSUserNotification path: the app registers itself, so it appears in System Settings → Notifications and can be allowed or refused there",
      "Settings → Notifications shows what macOS actually decided, with Ask macOS and Open System Settings",
      "Settings → Notifications: Notify about new mail, Primary only, Play a sound",
      "The first sync of an account never notifies, and spam never does",
      "Banners need MailChat to run from a signed .app bundle; outside one every notification call is a no-op instead of a crash, so cargo run still works",
    ],
  },
  {
    version: "0.3.0",
    date: "2026-12-06",
    changes: [
      "Mail is sent for real: SMTP over TLS through lettre, server preset derived from the IMAP host, Undo until the message is handed over",
      "Archive, delete, read and star go back to the server instead of staying on this Mac, with the move held until the Undo window has passed",
      "Sent mail is read back from the Sent folder on each sync",
      "Sending server shown per account in Settings → Accounts, with Change to override host and port",
    ],
  },
  {
    version: "0.2.1",
    date: "2026-12-06",
    changes: [
      "App icon: the chat glyph from the TARGZ charte, black plate, white bubbles, channel split (app/assets/icon.png, and MailChat.icns for the bundle)",
      "The window and Dock icon are set from it at launch",
    ],
  },
  {
    version: "0.2.0",
    date: "2026-12-05",
    changes: [
      "App renamed MailChat (menu bar, About, window title, settings folder, keychain service)",
      "Version shown in Settings → About, read from the build",
      "Settings shared between Macs through iCloud Drive (MailChat/settings.json), reloaded when the window comes back to the front; local folder when iCloud Drive is off",
      "Accounts whose password is missing on this Mac ask for it again in Settings → Accounts",
      "Update check against GitHub Releases on launch and from Settings → About, with a button to open the release page",
      "GitHub Actions workflow: universal MailChat.app zip attached to a release for each v* tag",
      "Infomaniak server preset (mail.infomaniak.com, port 993) for ik.me, etik.com, ikmail.com and targz.fr, with a hint in the add-account form",
    ],
  },
  {
    version: "0.1.0",
    date: "2026-12-04",
    changes: [
      "First build: native mail client with IMAP accounts, Today / Primary / Orders / Other, snooze, spam, original view, reply screen with Before sending panel, mailbox menu, Mac menu bar",
    ],
  },
];

if (typeof module !== "undefined") {
  module.exports = { VERSION, CHANGELOG };
}
