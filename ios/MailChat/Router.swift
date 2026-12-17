import SwiftUI

enum Route: Hashable {
    case reader(ids: [Int64], id: Int64)
    case search
    case settings
    case account, mailboxes, addMailbox, signatures, signature(String), appearance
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

    func reply(to m: Mail) {
        let s = m.subject.lowercased().hasPrefix("re:") ? m.subject : "Re: " + m.subject
        draft = Draft(to: [Contact(name: m.who, addr: m.fromAddr)], mailbox: m.mailboxId, subject: s, isReply: true)
    }
}
