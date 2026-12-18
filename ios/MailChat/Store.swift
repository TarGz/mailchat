import SwiftUI

enum Category: String { case people, orders, others }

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

    var who: String { fromName.isEmpty ? fromAddr : fromName }

    /// The Mac's rule: order words, then bulk senders, else a person.
    var category: Category {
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

    /// Mail with the same subject (without Re:, Fwd:) from the same sender in the same mailbox is one
    /// conversation. The sender counts: two "Your receipt" mails from two shops are not one, and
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
        return "\(mailboxId)|\(fromAddr.lowercased())|\(s)"
    }
}

struct Toast: Identifiable {
    let id = UUID()
    let text: String
    var undo: (() -> Void)?
}

/// The mail of every mailbox, as fetched by the Lofimail server, plus what was done on this
/// iPhone (archived, starred, read), kept until the server has it.
@MainActor @Observable
final class Store {
    var mailboxes: [API.Mailbox] = []
    private(set) var all: [Mail] = []
    var only: Int64?
    var loading = false
    var error: String?
    var toast: Toast?
    var recent: [String] { didSet { UserDefaults.standard.set(recent, forKey: "recent") } }
    var signatures: [String: Signature] { didSet { saveSignatures() } }

    private var hidden: Set<Int64> { didSet { save(hidden, "hidden") } }
    /// What this device did to a mail and the server has not confirmed yet, by "id kind" (kind:
    /// read, star, move) → action. It wins over the server's state only until the server says
    /// done; then the server's state, shared with the Mac and the other devices, is the truth.
    private var pending: [String: String] { didSet { UserDefaults.standard.set(pending, forKey: "pending") } }
    private var flushing = false

    private static let colors: [UInt32] = [0x3455D8, 0xD9822B, 0x2E7D4F, 0x8A4FD8, 0xC83A2E]

    init() {
        let d = UserDefaults.standard
        recent = d.stringArray(forKey: "recent") ?? []
        hidden = Set((d.array(forKey: "hidden") as? [Int64]) ?? [])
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
        pending = queued
        signatures = (d.data(forKey: "signatures").flatMap { try? JSONDecoder().decode([String: Signature].self, from: $0) }) ?? [:]
    }

    private func save(_ set: Set<Int64>, _ key: String) { UserDefaults.standard.set(Array(set), forKey: key) }
    private func saveSignatures() {
        if let d = try? JSONEncoder().encode(signatures) { UserDefaults.standard.set(d, forKey: "signatures") }
    }

    // MARK: loading

    func load(token: String) async throws {
        loading = true
        defer { loading = false }
        async let boxes = API.mailboxes(token: token)
        var got: [API.Summary] = []
        var before: Int64?
        repeat {
            let page = try await API.messages(token: token, mailbox: nil, before: before, limit: 200)
            got += page
            before = page.last?.date
            if page.count < 200 { break }
        } while got.count < 3000
        mailboxes = try await boxes
        all = got.map { s in
            Mail(id: s.id, mailboxId: s.mailbox_id, mailbox: s.mailbox, fromName: s.from_name, fromAddr: s.from_addr, subject: s.subject,
                 date: Date(timeIntervalSince1970: TimeInterval(s.date)), preview: s.preview,
                 unread: pending["\(s.id) read"].map { $0 == "unread" } ?? s.unread,
                 starred: pending["\(s.id) star"].map { $0 == "star" } ?? s.starred ?? false)
        }
        // Hidden only while its archive, spam or delete is on its way. Mail hidden before the
        // server could move it is still in the Inbox everywhere else: it comes back here too.
        hidden = hidden.filter { pending["\($0) move"] != nil }
        error = nil
        flush(token)
    }

    // MARK: lists

    private var visible: [Mail] { all.filter { !hidden.contains($0.id) && (only == nil || $0.mailboxId == only) } }

    /// Conversations, newest first: each is its newest mail, unread if any of it is.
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
        return out
    }

    func list(_ tab: Tab) -> [Mail] {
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

    func hasUnread(_ tab: Tab) -> Bool { list(tab).contains { $0.unread } }

    /// The whole conversation of a mail, oldest first.
    func thread(_ m: Mail) -> [Mail] {
        visible.filter { $0.threadKey == m.threadKey }.sorted { $0.date < $1.date }
    }

    func mail(_ id: Int64) -> Mail? {
        guard let m = all.first(where: { $0.id == id }), !hidden.contains(id) else { return nil }
        return conversations(thread(m)).first ?? m
    }

    func search(_ q: String, _ filter: SearchFilter) -> [Mail] {
        let words = q.lowercased().split(separator: " ").map(String.init)
        return conversations(visible.filter { m in
            let pass: Bool = switch filter {
            case .all: true
            case .unread: m.unread
            case .people: m.category == .people
            case .orders: m.category == .orders
            case .others: m.category == .others
            case .starred: m.starred
            }
            let hay = (m.who + " " + m.fromAddr + " " + m.subject + " " + m.preview).lowercased()
            return pass && words.allSatisfy(hay.contains)
        })
    }

    /// People who wrote to you, most recent first.
    var contacts: [(name: String, addr: String)] {
        var seen = Set<String>()
        return all.sorted { $0.date > $1.date }.filter { $0.category == .people }.compactMap { m in
            seen.insert(m.fromAddr.lowercased()).inserted ? (m.who, m.fromAddr) : nil
        }
    }

    func remember(_ q: String) {
        let q = q.trimmingCharacters(in: .whitespaces)
        guard !q.isEmpty else { return }
        recent = [q] + recent.filter { $0 != q }.prefix(5)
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
    func spam(_ m: Mail, token: String?) { remove(m, "spam", "Moved to Spam", token) }
    func trash(_ m: Mail, token: String?) { remove(m, "trash", "Deleted", token) }

    /// Unread mail still shown, in one mailbox or in all of them.
    func unreadCount(_ mailbox: Int64?) -> Int {
        all.filter { $0.unread && !hidden.contains($0.id) && (mailbox == nil || $0.mailboxId == mailbox) }.count
    }

    private func remove(_ m: Mail, _ action: String, _ text: String, _ token: String?) {
        let ids = thread(m).map(\.id)
        withAnimation { hidden.formUnion(ids) }
        toast = Toast(text: text) { [weak self] in
            withAnimation { self?.hidden.subtract(ids) }
            // Undo before it reached the server: it never goes.
            for id in ids { self?.pending["\(id) move"] = nil }
        }
        send(ids, action, token)
    }

    func setRead(_ m: Mail, _ read: Bool, token: String?) {
        let ids = thread(m).filter { $0.unread == read }.map(\.id)
        guard !ids.isEmpty else { return }
        for i in all.indices where ids.contains(all[i].id) {
            all[i].unread = !read
        }
        send(ids, read ? "read" : "unread", token)
    }

    func markAllRead(_ tab: Tab, token: String?) {
        let ms = list(tab).filter(\.unread)
        ms.forEach { setRead($0, true, token: token) }
        toast = Toast(text: "\(ms.count) marked as read") { [weak self] in ms.forEach { self?.setRead($0, false, token: token) } }
    }

    func toggleStar(_ m: Mail, token: String?) {
        let on = !m.starred
        for i in all.indices where all[i].id == m.id {
            all[i].starred = on
        }
        toast = Toast(text: on ? "Starred" : "Removed from Starred")
        send([m.id], on ? "star" : "unstar", token)
    }

    /// Queue the change, then send it. What fails stays queued and goes again at the next load.
    private func send(_ ids: [Int64], _ action: String, _ token: String?) {
        let kind = switch action { case "read", "unread": "read"; case "star", "unstar": "star"; default: "move" }
        for id in ids { pending["\(id) \(kind)"] = action }
        guard let token else { return }
        if kind == "move" {
            // A move waits until its Undo is gone, so Undo really undoes it.
            Task { @MainActor [weak self] in
                try? await Task.sleep(for: .seconds(6))
                self?.flush(token)
            }
        } else {
            flush(token)
        }
    }

    /// Send every queued change, one at a time. Done: off the queue. A mail the server no longer
    /// has (404): off the queue too. Anything else (no network, mail server down): kept.
    func flush(_ token: String) {
        guard !flushing, !pending.isEmpty else { return }
        flushing = true
        Task { @MainActor in
            defer { flushing = false }
            for (key, action) in pending {
                guard let id = key.split(separator: " ").first.flatMap({ Int64($0) }) else { pending[key] = nil; continue }
                do {
                    try await API.act(token: token, id: id, action)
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

enum SearchFilter: String, CaseIterable {
    case all = "All", unread = "Unread", people = "People", orders = "Orders", others = "Others", starred = "Starred"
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
