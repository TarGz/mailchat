import SwiftUI

enum Route: Hashable {
    case reader(ids: [Int64], id: Int64)
    case search
    case settings
    case account, mailboxes, addMailbox, signatures, signature(String), appearance, sync
}

struct Contact: Hashable { var name: String; var addr: String }

struct Draft: Identifiable {
    let id = UUID()
    var to: [Contact] = []
    var mailbox: Int64?
    var subject = ""
    var body = ""
    var isReply = false
}

/// Where the app is: the pushed screens and the message being written.
@MainActor @Observable
final class Router {
    var path = NavigationPath()
    var draft: Draft?

    /// Open a mail; "next" is the mail after it in the list it was opened from.
    func open(_ m: Mail, in list: [Mail]) {
        path.append(Route.reader(ids: list.map(\.id), id: m.id))
    }

    /// Reply to the sender and everyone else the mail went to, except your own addresses.
    func replyAll(to m: Mail, full: API.Message, mine: (String) -> Bool) {
        var people = [Contact(name: m.who, addr: m.fromAddr)]
        for a in full.to + full.cc where !mine(a) && !people.contains(where: { $0.addr.caseInsensitiveCompare(a) == .orderedSame }) {
            people.append(Contact(name: a, addr: a))
        }
        let s = m.subject.lowercased().hasPrefix("re:") ? m.subject : "Re: " + m.subject
        draft = Draft(to: people, mailbox: m.mailboxId, subject: s, isReply: true)
    }

    /// Forward the text of a mail (its attachments stay behind).
    func forward(_ m: Mail, text: String) {
        let s = m.subject.lowercased().hasPrefix("fwd:") ? m.subject : "Fwd: " + m.subject
        draft = Draft(mailbox: m.mailboxId, subject: s,
                      body: "\n\n---------- Forwarded message ----------\nFrom: \(m.who) <\(m.fromAddr)>\nSubject: \(m.subject)\n\n" + text)
    }

    func reply(to m: Mail) {
        let s = m.subject.lowercased().hasPrefix("re:") ? m.subject : "Re: " + m.subject
        draft = Draft(to: [Contact(name: m.who, addr: m.fromAddr)], mailbox: m.mailboxId, subject: s, isReply: true)
    }
}
