import SwiftUI

enum Route: Hashable {
    case reader(ids: [Int64], id: Int64)
    case search
    case settings
    case account, mailboxes, addMailbox, signatures, signature(String), appearance, sync, todo, notifications, blocked
    /// The sender page, by address.
    case person(String)
}

struct Contact: Hashable { var name: String; var addr: String }

struct Draft: Identifiable {
    let id = UUID()
    var to: [Contact] = []
    var cc: [Contact] = []
    var bcc: [Contact] = []
    var mailbox: Int64?
    var subject = ""
    var body = ""
    var isReply = false
    /// Files picked with Attach.
    var files: [File] = []
    /// The mail answered (our id): the server threads the reply under it.
    var inReplyTo: Int64?
    /// The mail of Drafts this one was opened from: saving or sending it takes that one out.
    var replaces: Int64?

    struct File: Identifiable {
        let id = UUID()
        let name: String
        let mime: String
        let data: Data
    }
}

/// Where the app is: the pushed screens and the message being written.
@MainActor @Observable
final class Router {
    var path = NavigationPath()
    var draft: Draft?
    /// The mail last opened in the reader: "Archive current message" in search acts on it.
    var current: Int64?

    /// Open a mail; "next" is the mail after it in the list it was opened from. A mail of Drafts
    /// opens in Compose instead, with what it had.
    func open(_ m: Mail, in list: [Mail], store: Store, token: String?) {
        guard m.folder == "drafts" else {
            path.append(Route.reader(ids: list.map(\.id), id: m.id))
            return
        }
        guard let token else { return }
        Task {
            do { draft = try await store.draft(from: m, token: token) } catch { store.toast = Toast(text: "Couldn't open the draft: \(error.localizedDescription)") }
        }
    }

    /// Reply to the sender and everyone else the mail went to, except your own addresses.
    func replyAll(to m: Mail, full: API.Message, mine: (String) -> Bool) {
        var people = mine(m.fromAddr) ? [] : [Contact(name: m.who, addr: m.fromAddr)]
        for a in full.to + full.cc where !mine(a) && !people.contains(where: { $0.addr.caseInsensitiveCompare(a) == .orderedSame }) {
            people.append(Contact(name: a, addr: a))
        }
        let s = m.subject.lowercased().hasPrefix("re:") ? m.subject : "Re: " + m.subject
        draft = Draft(to: people, mailbox: m.mailboxId, subject: s, isReply: true, inReplyTo: m.id)
    }

    /// Forward the text of a mail (its attachments stay behind).
    func forward(_ m: Mail, text: String) {
        let s = m.subject.lowercased().hasPrefix("fwd:") ? m.subject : "Fwd: " + m.subject
        draft = Draft(mailbox: m.mailboxId, subject: s,
                      body: "\n\n---------- Forwarded message ----------\nFrom: \(m.who) <\(m.fromAddr)>\nSubject: \(m.subject)\n\n" + text)
    }

    /// Reply to the sender; to your own sent mail, to the people it went to.
    func reply(to m: Mail) {
        let s = m.subject.lowercased().hasPrefix("re:") ? m.subject : "Re: " + m.subject
        let to = m.folder == "sent" ? m.to.map { Contact(name: $0, addr: $0) } : [Contact(name: m.who, addr: m.fromAddr)]
        draft = Draft(to: to, mailbox: m.mailboxId, subject: s, isReply: true, inReplyTo: m.id)
    }
}
