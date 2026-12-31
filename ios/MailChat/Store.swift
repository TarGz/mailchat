import SwiftUI

enum Category: String {
    case people, orders, others

    /// The same picture everywhere: tabs, menus, the Mac.
    var icon: String {
        switch self {
        case .people: "person"
        case .orders: "bag"
        case .others: "doc"
        }
    }
}

enum Tab: Hashable { case today, people, orders, others, starred }

/// One mail as the lists show it. A conversation shows as its newest mail with `count`.
struct Mail: Identifiable, Hashable {
    let id: Int64
    let mailboxId: Int64
    let mailbox: String
    let fromName: String
    let fromAddr: String
    let subject: String
    let date: Date
    let preview: String
    var unread: Bool
    var starred: Bool
    var count = 1
    /// The folder it is in: inbox, sent, drafts, archive, trash or spam. A snoozed mail keeps its own.
    var folder = "inbox"
    /// To and Cc, lower case.
    var to: [String] = []
    /// While snoozed (it then shows in Snoozed only): until when.
    var snoozedUntil: Date?
    /// Who the mail is with: its sender, or for your own mail the first person it went to.
    /// Conversations go by it, so your replies join the mail they answer.
    var peer = ""
    /// The category the server sorted it into (its rule and your Move to…), nil from an older server.
    var sorted: Category?

    var who: String { fromName.isEmpty ? fromAddr : fromName }

    /// Your own mail (Sent, Drafts): lists show whom it goes to.
    private var outgoing: Bool { folder == "sent" || folder == "drafts" }
    /// The name a list shows: the sender, or for your own mail whom it goes to.
    var listName: String { outgoing ? (to.first ?? who) : who }
    /// The address of that person, for their picture.
    var listAddr: String { outgoing ? (to.first ?? fromAddr) : fromAddr }

    /// The server's category; the old local rule only for a server that sends none.
    var category: Category {
        if let sorted { return sorted }
        let text = (subject + " " + fromAddr).lowercased()
        let words = ["order", "receipt", "invoice", "shipped", "delivery", "payment", "pickup", "booking", "renewal", "refund",
                     "commande", "facture", "livraison", "colis", "billet", "reçu"]
        if words.contains(where: text.contains) { return .orders }
        let a = fromAddr.lowercased()
        if ["noreply", "no-reply", "news", "newsletter", "notification", "info@", "marketing", "hello@", "contact@"].contains(where: a.hasPrefix) || a.contains("noreply") {
            return .others
        }
        return .people
    }

    /// Mail with the same subject (without Re:, Fwd:) with the same person in the same mailbox is one
    /// conversation. The person counts: two "Your receipt" mails from two shops are not one, and
    /// opening one must not mark the other read on the mail server.
    var threadKey: String {
        var s = subject.lowercased().trimmingCharacters(in: .whitespaces)
        var again = true
        while again {
            again = false
            for p in ["re:", "fwd:", "fw:", "tr:", "réf:"] where s.hasPrefix(p) {
                s = String(s.dropFirst(p.count)).trimmingCharacters(in: .whitespaces)
                again = true
            }
        }
        return "\(mailboxId)|\(peer.lowercased())|\(s)"
    }
}

struct Toast: Identifiable {
    let id = UUID()
    let text: String
    var undo: (() -> Void)?
}

/// The mail of every mailbox, as fetched by the Lofimail server, plus what was done on this
/// iPhone (archived, starred, read, snoozed), kept until the server has it.
@MainActor @Observable
final class Store {
    var mailboxes: [API.Mailbox] = []
    /// The Inbox of every mailbox: the tabs show it.
    private(set) var all: [Mail] = []
    /// Your sent mail, so conversations show your replies too.
    private var sent: [Mail] = []
    /// The folder chosen in the mailbox menu, when it is not the Inbox.
    private(set) var folderMail: [Mail] = []
    /// The newest archived mail of every mailbox, for the Archived fold of the home.
    private var archivedMail: [Mail] = []
    /// Which folder `folderMail` holds ("folder mailbox"), to clear it when another is chosen.
    private var folderKey = ""
    /// Mail seen outside the Inbox (a folder, search, a sender's page), so the reader finds it.
    private var known: [Int64: Mail] = [:]
    var only: Int64?
    /// The folder chosen in the mailbox menu: inbox, sent, drafts, archive, trash, spam or snoozed.
    var folder = "inbox"
    /// Every folder of every mailbox and how much it holds.
    private(set) var folders: [API.Folder] = []
    var loading = false
    var error: String?
    var toast: Toast?
    var signatures: [String: Signature] { didSet { saveSignatures() } }
    /// Senders whose mail leaves the Inbox, kept by the server.
    private(set) var blocked: [String] = []
    /// Blocks made on this device before the server kept them: sent once, then forgotten.
    private var oldBlocks: [String]
    /// Invitations answered from this device, by mail id → Accept, Maybe or Decline.
    private(set) var answered: [Int64: String] = [:]
    /// The whole mails already fetched, so the reader, its menu and its cards ask the server once.
    private var fulls: [Int64: API.Message] = [:]
    private var fetching: [Int64: Task<API.Message, Error>] = [:]

    private var hidden: Set<Int64> { didSet { save(hidden, "hidden") } }
    /// What this device did to a mail and the server has not confirmed yet, by "id kind" (kind:
    /// read, star, move, snooze) → action ("snooze:<until>" for a snooze). It wins over the
    /// server's state only until the server says done; then the server's state, shared with the
    /// Mac and the other devices, is the truth.
    private var pending: [String: String] { didSet { UserDefaults.standard.set(pending, forKey: "pending") } }
    private var flushing = false

    private static let colors: [UInt32] = [0x3455D8, 0xD9822B, 0x2E7D4F, 0x8A4FD8, 0xC83A2E]

    init() {
        let d = UserDefaults.standard
        oldBlocks = d.stringArray(forKey: "blocked") ?? []
        var hide = Set((d.array(forKey: "hidden") as? [Int64]) ?? [])
        var queued = (d.dictionary(forKey: "pending") as? [String: String]) ?? [:]
        // Before the server knew how to mark mail read, this device kept its reads for itself,
        // for ever. Send them once, then forget them: the server's state is the one that counts.
        if let old = d.dictionary(forKey: "reads") as? [String: Bool] {
            for (id, read) in old where read && queued["\(id) read"] == nil { queued["\(id) read"] = "read" }
            d.removeObject(forKey: "reads")
        }
        // Stars too: they lived only on this device. Now they are the mail server's \Flagged.
        if let old = d.dictionary(forKey: "stars") as? [String: Bool] {
            for (id, on) in old where on && queued["\(id) star"] == nil { queued["\(id) star"] = "star" }
            d.removeObject(forKey: "stars")
        }
        // Snoozes too: those still to come go to the server.
        if let old = d.dictionary(forKey: "snoozed") as? [String: Double] {
            let now = Date().timeIntervalSince1970
            for (id, until) in old where until > now {
                queued["\(id) snooze"] = "snooze:\(Int64(until))"
                if let n = Int64(id) { hide.insert(n) }
            }
            d.removeObject(forKey: "snoozed")
        }
        hidden = hide
        pending = queued
        signatures = (d.data(forKey: "signatures").flatMap { try? JSONDecoder().decode([String: Signature].self, from: $0) }) ?? [:]
    }

    private func save(_ set: Set<Int64>, _ key: String) { UserDefaults.standard.set(Array(set), forKey: key) }
    private func saveSignatures() {
        if let d = try? JSONEncoder().encode(signatures) { UserDefaults.standard.set(d, forKey: "signatures") }
    }

    // MARK: loading

    /// The Inbox, Sent, the folder counts and the blocked senders; then the chosen folder.
    func load(token: String) async throws {
        loading = true
        defer { loading = false }
        mailboxes = try await API.mailboxes(token: token)
        async let inbox = pages(token, "inbox", upTo: 3000)
        async let mine = pages(token, "sent", upTo: 1000)
        async let counts = API.folders(token: token)
        async let archive = API.messages(token: token, folder: "archive", mailbox: nil, before: nil, limit: 50)
        async let blocks = API.blocked(token: token)
        all = try await inbox.map(mail)
        sent = ((try? await mine) ?? []).map(mail)
        if let c = try? await counts { folders = c }
        if let a = try? await archive {
            archivedMail = a.map(mail)
            for m in archivedMail { known[m.id] = m }
        }
        if let b = try? await blocks {
            blocked = b
            await sendOldBlocks(token)
        }
        // Hidden only while its archive, spam, delete or snooze is on its way. Mail hidden before
        // the server had it is still in the Inbox everywhere else: it comes back here too.
        hidden = hidden.filter { pending["\($0) move"] != nil || pending["\($0) snooze"]?.hasPrefix("snooze:") == true }
        error = nil
        flush(token)
        if folder != "inbox" { await loadFolder(token: token) }
    }

    /// A folder of every mailbox, newest first, a page of 200 at a time.
    private func pages(_ token: String, _ folder: String, upTo most: Int) async throws -> [API.Summary] {
        var got: [API.Summary] = []
        var before: Int64?
        repeat {
            let page = try await API.messages(token: token, folder: folder, mailbox: nil, before: before, limit: 200)
            got += page
            before = page.last?.date
            if page.count < 200 { break }
        } while got.count < most
        return got
    }

    /// The chosen folder's mail (not the Inbox: the tabs show it).
    func loadFolder(token: String) async {
        let f = folder, box = only
        let key = "\(f) \(box ?? 0)"
        if key != folderKey { folderMail = []; folderKey = key }
        guard f != "inbox" else { return }
        loading = true
        defer { loading = false }
        do {
            let got = try await API.messages(token: token, folder: f, mailbox: box, before: nil, limit: 200).map(mail)
            guard key == folderKey else { return }
            for m in got { known[m.id] = m }
            folderMail = got
            error = nil
        } catch {
            if key == folderKey { self.error = error.localizedDescription }
        }
    }

    /// The counts of the mailbox menu (Drafts), again.
    func loadCounts(token: String) async {
        if let c = try? await API.folders(token: token) { folders = c }
    }

    /// A summary as the lists show it, with what this device did and the server doesn't know yet.
    private func mail(_ s: API.Summary) -> Mail {
        let mine = s.folder == "sent" || s.folder == "drafts" || isMine(s.from_addr)
        let to = s.to.split(separator: ",").map { $0.trimmingCharacters(in: .whitespaces) }.filter { !$0.isEmpty }
        return Mail(id: s.id, mailboxId: s.mailbox_id, mailbox: s.mailbox, fromName: s.from_name, fromAddr: s.from_addr, subject: s.subject,
                    date: Date(timeIntervalSince1970: TimeInterval(s.date)), preview: s.preview,
                    unread: pending["\(s.id) read"].map { $0 == "unread" } ?? s.unread,
                    starred: pending["\(s.id) star"].map { $0 == "star" } ?? s.starred,
                    folder: s.folder, to: to,
                    snoozedUntil: s.snoozed_until.map { Date(timeIntervalSince1970: TimeInterval($0)) },
                    peer: mine ? (to.first ?? s.from_addr) : s.from_addr,
                    sorted: moved[s.from_addr.lowercased()] ?? s.category.flatMap(Category.init(rawValue:)))
    }

    /// Senders moved on this device (Move to…), kept over what a list still loading says.
    private var moved: [String: Category] = [:]

    /// Move to…: every mail of this sender, here and on the server, past and future.
    func move(_ m: Mail, to c: Category, token: String?) {
        let a = m.fromAddr.lowercased()
        guard let token else { return }
        let before = m.category
        moved[a] = c
        let ids = Set((all + sent + folderMail + Array(known.values)).filter { $0.fromAddr.lowercased() == a }.map(\.id))
        withAnimation { change(ids) { $0.sorted = c } }
        let name = c.rawValue.capitalized
        toast = Toast(text: "\(m.who) now goes to \(name)")
        Task { @MainActor [weak self] in
            do {
                try await API.setCategory(token: token, a, c.rawValue)
            } catch {
                self?.moved[a] = nil
                withAnimation { self?.change(ids) { $0.sorted = before } }
                self?.toast = Toast(text: "Couldn't move \(m.who): \(error.localizedDescription)")
            }
        }
    }

    // MARK: lists

    private var visible: [Mail] { kept.filter { only == nil || $0.mailboxId == only } }

    /// The Inbox still shown, whatever the mailbox: not moved away, not snoozed, not blocked.
    private var kept: [Mail] {
        let block = Set(blocked.map { $0.lowercased() })
        return all.filter { !hidden.contains($0.id) && !block.contains($0.fromAddr.lowercased()) }
    }

    /// Your sent mail still shown, in the chosen mailbox.
    private var mine: [Mail] { sent.filter { !hidden.contains($0.id) && (only == nil || $0.mailboxId == only) } }

    /// Conversations, newest first: each is its newest mail, unread if any of it is. The count
    /// takes in your replies.
    private func conversations(_ mails: [Mail]) -> [Mail] {
        var seen: [String: Int] = [:]
        var out: [Mail] = []
        for m in mails.sorted(by: { $0.date > $1.date }) {
            if let i = seen[m.threadKey] {
                out[i].count += 1
                if m.unread { out[i].unread = true }
                if m.starred { out[i].starred = true }
            } else {
                seen[m.threadKey] = out.count
                out.append(m)
            }
        }
        var replies: [String: Int] = [:]
        for m in mine { replies[m.threadKey, default: 0] += 1 }
        for i in out.indices { out[i].count += replies[out[i].threadKey] ?? 0 }
        return out
    }

    /// One tab of the Inbox.
    func inbox(_ tab: Tab) -> [Mail] {
        conversations(visible.filter { m in
            switch tab {
            case .today: Calendar.current.isDateInToday(m.date)
            case .people: m.category == .people
            case .orders: m.category == .orders
            case .others: m.category == .others
            case .starred: m.starred
            }
        })
    }

    /// What the home shows: a tab of the Inbox, or the chosen folder's mail, newest first.
    func list(_ tab: Tab) -> [Mail] {
        (folder == "inbox" ? inbox(tab) : folderMail.filter { !hidden.contains($0.id) }).filter { !settling.contains($0.id) }
    }

    /// Mail that just left a list by a swipe: kept out of every list while its row slides out and
    /// the gap closes, then let into Read or Archived. Without it the mail popped up in the fold
    /// below before the next one had moved up (Targz, 2026-12-31).
    private(set) var settling: Set<Int64> = []

    private func settle(_ ids: [Int64]) {
        // Animated, like the rest of the move: changed bare, the List dropped the row at once and
        // the next mail jumped into place behind the sliding row (Targz, 2026-12-31).
        withAnimation(Store.leaving) { settling.formUnion(ids) }
        Task { @MainActor [weak self] in
            try? await Task.sleep(for: .milliseconds(400))
            withAnimation(Store.leaving) { self?.settling.subtract(ids) }
        }
    }

    /// The Archived fold: mail archived here and not yet on the server first, then the server's
    /// archive, newest first, in the chosen mailbox.
    var archived: [Mail] {
        let here = all.filter { pending["\($0.id) move"] == "archive" && !settling.contains($0.id) }
        let ids = Set(here.map(\.id))
        return (here + archivedMail.filter { !ids.contains($0.id) && !hidden.contains($0.id) })
            .filter { only == nil || $0.mailboxId == only }
            .sorted { $0.date > $1.date }
    }

    /// The whole conversation of a mail, oldest first, your replies in it. Mail outside the
    /// Inbox stands alone.
    func thread(_ m: Mail) -> [Mail] {
        guard m.folder == "inbox", m.snoozedUntil == nil else { return [m] }
        return (visible + mine).filter { $0.threadKey == m.threadKey }.sorted { $0.date < $1.date }
    }

    /// A mail as the reader shows it: an Inbox mail as its conversation (its newest mail from the
    /// other person), anything else as it is.
    func mail(_ id: Int64) -> Mail? {
        guard !hidden.contains(id) else { return nil }
        if let m = all.first(where: { $0.id == id }) {
            let t = thread(m)
            var head = t.last { !isMine($0.fromAddr) } ?? m
            head.count = max(1, t.count)
            head.unread = t.contains(where: \.unread)
            head.starred = t.contains(where: \.starred)
            return head
        }
        return sent.first { $0.id == id } ?? known[id]
    }

    /// The same mail as it is now (read, starred), or nil once it has gone.
    func current(_ m: Mail) -> Mail? {
        guard !hidden.contains(m.id) else { return nil }
        return all.first { $0.id == m.id } ?? known[m.id] ?? m
    }

    /// Every folder of every mailbox with all the words, newest first, as the server finds them.
    func search(_ q: String, token: String) async throws -> [Mail] {
        let found = try await API.search(token: token, q).map(mail)
        for m in found { known[m.id] = m }
        return found
    }

    /// A sender's page: what the server counts, and their mail.
    func person(_ addr: String, token: String) async throws -> (API.Person, [Mail]) {
        let p = try await API.person(token: token, addr)
        let mails = p.messages.map(mail)
        for m in mails { known[m.id] = m }
        return (p, mails)
    }

    /// Everyone who wrote to you, people and senders alike, most recent first, without you.
    var contacts: [Contact] {
        var seen = Set<String>()
        return all.sorted { $0.date > $1.date }.compactMap { m in
            guard !isMine(m.fromAddr), seen.insert(m.fromAddr.lowercased()).inserted else { return nil }
            return Contact(name: m.who, addr: m.fromAddr)
        }
    }

    /// The conversations of every tab, for "Mark all as read" from search.
    var everything: [Mail] { conversations(visible) }

    /// Drafts in the chosen mailbox, or in all of them.
    var draftCount: Int {
        folders.filter { $0.folder == "drafts" && (only == nil || $0.mailbox_id == only) }.reduce(0) { $0 + $1.total }
    }

    /// The whole mail: once from the server, then from memory.
    func full(_ id: Int64, token: String) async throws -> API.Message {
        if let m = fulls[id] { return m }
        let t = fetching[id] ?? Task { try await API.message(token: token, id: id) }
        fetching[id] = t
        defer { fetching[id] = nil }
        let m = try await t.value
        fulls[id] = m
        return m
    }

    /// A mail of Drafts as a Draft to go on with: who, the subject, the text and the files.
    /// Saving or sending it takes the old one out of Drafts.
    func draft(from m: Mail, token: String) async throws -> Draft {
        let full = try await full(m.id, token: token)
        var files: [Draft.File] = []
        for a in full.attachments {
            files.append(Draft.File(name: a.name, mime: a.mime, data: try await API.attachment(token: token, id: m.id, index: a.index)))
        }
        return Draft(to: full.to.map { Contact(name: $0, addr: $0) }, cc: full.cc.map { Contact(name: $0, addr: $0) },
                     mailbox: m.mailboxId, subject: full.subject, body: full.plain, files: files, replaces: m.id)
    }

    /// The draft a new one replaces, out of Drafts.
    /// Taken out of the list, not hidden by its id: a later mail can't vanish with it.
    func dropDraft(_ id: Int64, token: String) async {
        let gone = folderMail.filter { $0.id == id }
        withAnimation { folderMail.removeAll { $0.id == id } }
        do {
            try await API.deleteDraft(token: token, id: id)
            known[id] = nil
            fulls[id] = nil
        } catch {
            if folderKey.hasPrefix("drafts "), !gone.isEmpty { withAnimation { folderMail = (folderMail + gone).sorted { $0.date > $1.date } } }
            toast = Toast(text: "The old draft is still in Drafts: \(error.localizedDescription)")
        }
    }

    // MARK: mailboxes

    func color(_ mailbox: Int64) -> Color {
        let i = mailboxes.firstIndex { $0.id == mailbox } ?? 0
        return Color(hex: Self.colors[i % Self.colors.count])
    }

    func letter(_ mailbox: Int64) -> String {
        let e = mailboxes.first { $0.id == mailbox }?.email ?? "?"
        return String(e.split(separator: "@").last?.first ?? "?").uppercased()
    }

    func isMine(_ addr: String) -> Bool { mailboxes.contains { $0.email.caseInsensitiveCompare(addr) == .orderedSame } }

    // MARK: actions (done here at once, then on the server)

    func archive(_ m: Mail, token: String?) { remove(m, "archive", "Archived", token) }

    /// Archive All Read Mail: every mail at once, with one Undo that brings them all back.
    func archiveAll(_ ms: [Mail], token: String?) {
        let ids = Array(Set(ms.filter { $0.folder != "archive" }.flatMap { self.ids($0) }))
        guard !ids.isEmpty else { return }
        withAnimation { hidden.formUnion(ids) }
        toast = Toast(text: "\(ms.count) archived") { [weak self] in
            withAnimation { self?.hidden.subtract(ids) }
            // Undo before they reached the server: none of them goes.
            for id in ids { self?.pending["\(id) move"] = nil }
        }
        send(ids, "archive", token)
    }
    func spam(_ m: Mail, token: String?) { remove(m, "spam", "Moved to Spam", token) }
    func trash(_ m: Mail, token: String?) { remove(m, "trash", "Deleted", token) }
    /// A mail in Spam back to the Inbox; it shows there after the server's next fetch.
    func notSpam(_ m: Mail, token: String?) { remove(m, "notspam", "Moved to Inbox", token) }

    /// Unread Inbox mail still shown, in one mailbox or in all of them.
    func unreadCount(_ mailbox: Int64?) -> Int {
        all.filter { $0.unread && !hidden.contains($0.id) && (mailbox == nil || $0.mailboxId == mailbox) }.count
    }

    /// The mail of a conversation that an action moves: those in the same folder (not your Sent copies).
    private func ids(_ m: Mail) -> [Int64] { thread(m).filter { $0.folder == m.folder }.map(\.id) }

    /// Change a mail wherever the lists keep it.
    private func change(_ ids: Set<Int64>, _ f: (inout Mail) -> Void) {
        for i in all.indices where ids.contains(all[i].id) { f(&all[i]) }
        for i in sent.indices where ids.contains(sent[i].id) { f(&sent[i]) }
        for i in folderMail.indices where ids.contains(folderMail[i].id) { f(&folderMail[i]) }
        for id in ids where known[id] != nil { f(&known[id]!) }
    }

    /// One movement for every mail that leaves a list: short, no bounce, the same everywhere.
    static let leaving: Animation = .snappy(duration: 0.28, extraBounce: 0)

    private func remove(_ m: Mail, _ action: String, _ text: String, _ token: String?) {
        // Already there (Delete in Trash…): the server would do nothing, so nothing moves.
        let target = action == "notspam" ? "inbox" : action
        if m.folder == target {
            toast = Toast(text: "Already in \(target.capitalized)")
            return
        }
        let ids = ids(m)
        settle(ids)
        withAnimation(Store.leaving) { hidden.formUnion(ids) }
        toast = Toast(text: text) { [weak self] in
            withAnimation { self?.hidden.subtract(ids) }
            // Undo before it reached the server: it never goes.
            for id in ids { self?.pending["\(id) move"] = nil }
        }
        send(ids, action, token)
    }

    func setRead(_ m: Mail, _ read: Bool, token: String?) {
        let ids = thread(m).filter { $0.folder == m.folder && $0.unread == read }.map(\.id)
        guard !ids.isEmpty else { return }
        // On the home it leaves its list (new → Read, or back): it waits for the gap to close.
        if m.folder == "inbox" && folder == "inbox" { settle(ids) }
        change(Set(ids)) { $0.unread = !read }
        send(ids, read ? "read" : "unread", token)
    }

    /// Swipe left on the Read fold: every read mail back up as new, with one Undo.
    func markAllUnread(_ list: [Mail], token: String?) {
        let ms = list.filter { !$0.unread }
        guard !ms.isEmpty else { return }
        ms.forEach { setRead($0, false, token: token) }
        toast = Toast(text: "\(ms.count) marked as unread") { [weak self] in ms.forEach { self?.setRead($0, true, token: token) } }
    }

    func markAllRead(_ list: [Mail], token: String?) {
        let ms = list.filter(\.unread)
        ms.forEach { setRead($0, true, token: token) }
        toast = Toast(text: "\(ms.count) marked as read") { [weak self] in ms.forEach { self?.setRead($0, false, token: token) } }
    }

    func toggleStar(_ m: Mail, token: String?) {
        let on = !m.starred
        change([m.id]) { $0.starred = on }
        toast = Toast(text: on ? "Starred" : "Removed from Starred")
        send([m.id], on ? "star" : "unstar", token)
    }

    /// Out of the Inbox until `until`: hidden here at once, snoozed on the server once Undo is gone.
    func snooze(_ m: Mail, until: Date, token: String?) {
        let ids = ids(m)
        let action = "snooze:\(Int64(until.timeIntervalSince1970))"
        withAnimation { hidden.formUnion(ids) }
        toast = Toast(text: "Snoozed until \(SnoozeSheet.label(until))") { [weak self] in
            guard let self else { return }
            withAnimation { self.hidden.subtract(ids) }
            for id in ids {
                // Not sent yet: it never goes. Already on the server: take it back there.
                if pending["\(id) snooze"] == action { pending["\(id) snooze"] = nil } else { send([id], "unsnooze", token) }
            }
        }
        send(ids, action, token)
    }

    /// A mail of Snoozed back in the Inbox now.
    func unsnooze(_ m: Mail, token: String?) {
        withAnimation {
            change([m.id]) { $0.snoozedUntil = nil }
            if folder == "snoozed" { folderMail.removeAll { $0.id == m.id } }
            if m.folder == "inbox", !all.contains(where: { $0.id == m.id }) {
                var back = m
                back.snoozedUntil = nil
                all.append(back)
            }
        }
        toast = Toast(text: "Back in the Inbox")
        send([m.id], "unsnooze", token)
    }

    /// Their mail leaves the Inbox, here and on every device.
    func block(_ addr: String, token: String?) {
        let a = addr.lowercased()
        guard let token, !blocked.contains(a) else { return }
        let n = all.filter { $0.fromAddr.lowercased() == a }.count
        withAnimation { blocked.append(a) }
        let going = Task { @MainActor [weak self] in
            do {
                try await API.block(token: token, a)
            } catch {
                withAnimation { self?.blocked.removeAll { $0 == a } }
                self?.toast = Toast(text: "Couldn't block \(addr): \(error.localizedDescription)")
            }
        }
        toast = Toast(text: "Blocked \(addr) · \(n) hidden") { [weak self] in
            Task { @MainActor in
                await going.value
                self?.unblock(a, token: token)
            }
        }
    }

    /// Their mail back in the Inbox: it comes with the list, fetched again.
    func unblock(_ addr: String, token: String?) {
        let a = addr.lowercased()
        guard let token else { return }
        withAnimation { blocked.removeAll { $0 == a } }
        Task { @MainActor [weak self] in
            do {
                try await API.unblock(token: token, a)
                try? await self?.load(token: token)
            } catch {
                guard let self else { return }
                if !blocked.contains(a) { withAnimation { self.blocked.append(a) } }
                toast = Toast(text: "Couldn't unblock \(addr): \(error.localizedDescription)")
            }
        }
    }

    /// Blocks kept on this device by an older version, now on the server.
    private func sendOldBlocks(_ token: String) async {
        guard !oldBlocks.isEmpty else { return }
        var left: [String] = []
        for a in oldBlocks where !blocked.contains(a.lowercased()) {
            do {
                try await API.block(token: token, a.lowercased())
                blocked.append(a.lowercased())
            } catch {
                left.append(a)
            }
        }
        oldBlocks = left
        if left.isEmpty { UserDefaults.standard.removeObject(forKey: "blocked") } else { UserDefaults.standard.set(left, forKey: "blocked") }
    }

    /// Answer an invitation (Accept, Maybe or Decline): the server mails the organizer. Once
    /// answered, the card's pills stay off for that mail.
    func rsvp(_ m: Mail, _ label: String, token: String?) async {
        guard let token else { return }
        let (answer, done) = switch label {
        case "Accept": ("accept", "Accepted")
        case "Maybe": ("tentative", "Maybe sent")
        default: ("decline", "Declined")
        }
        do {
            try await API.rsvp(token: token, id: m.id, answer)
            answered[m.id] = label
            toast = Toast(text: done)
        } catch {
            toast = Toast(text: "Couldn't answer: \(error.localizedDescription)")
        }
    }

    /// Run the category rule again on every mail and say how many changed since the last time.
    /// Categories are worked out live here, so only a changed rule changes them.
    func reclassify() -> Int {
        let d = UserDefaults.standard
        let before = (d.dictionary(forKey: "classified") as? [String: String]) ?? [:]
        var now: [String: String] = [:]
        var changed = 0
        for m in all {
            let c = m.category.rawValue
            if let b = before["\(m.id)"], b != c { changed += 1 }
            now["\(m.id)"] = c
        }
        d.set(now, forKey: "classified")
        return changed
    }

    /// Queue the change, then send it. What fails stays queued and goes again at the next load.
    private func send(_ ids: [Int64], _ action: String, _ token: String?) {
        let kind = switch action {
        case "read", "unread": "read"
        case "star", "unstar": "star"
        case "unsnooze": "snooze"
        default: action.hasPrefix("snooze:") ? "snooze" : "move"
        }
        for id in ids { pending["\(id) \(kind)"] = action }
        guard let token else { return }
        if kind == "move" || action.hasPrefix("snooze:") {
            // A move or a snooze waits until its Undo is gone, so Undo really undoes it.
            Task { @MainActor [weak self] in
                try? await Task.sleep(for: .seconds(6))
                self?.flush(token)
            }
        } else {
            flush(token)
        }
    }

    /// Send every queued change, one at a time. Done: off the queue. A mail the server no longer
    /// has (404) or refuses (400, a snooze time gone by): off the queue too. Anything else (no
    /// network, mail server down): kept.
    func flush(_ token: String) {
        guard !flushing, !pending.isEmpty else { return }
        flushing = true
        Task { @MainActor in
            defer { flushing = false }
            for (key, action) in pending {
                guard let id = key.split(separator: " ").first.flatMap({ Int64($0) }) else { pending[key] = nil; continue }
                do {
                    if action.hasPrefix("snooze:"), let until = Int64(action.dropFirst("snooze:".count)) {
                        try await API.snooze(token: token, id: id, until: until)
                    } else if action == "unsnooze" {
                        try await API.unsnooze(token: token, id: id)
                    } else {
                        try await API.act(token: token, id: id, action)
                    }
                    if pending[key] == action { pending[key] = nil }
                } catch let e as API.Failure where e.status == 404 || e.status == 400 {
                    pending[key] = nil
                } catch {
                    print("[sync] \(action) \(id) failed: \(error.localizedDescription)")
                }
            }
        }
    }
}

extension Date {
    /// 14:05 today, "Yesterday", the weekday this week, else 12/03/26.
    var shortLabel: String {
        let cal = Calendar.current
        if cal.isDateInToday(self) { return formatted(date: .omitted, time: .shortened) }
        if cal.isDateInYesterday(self) { return "Yesterday" }
        if let d = cal.dateComponents([.day], from: self, to: .now).day, d < 7 { return formatted(.dateTime.weekday(.abbreviated)) }
        return formatted(date: .numeric, time: .omitted)
    }
}
