import Foundation

/// The Lofimail server: the iPhone app only talks to it, never to the mail servers.
enum API {
    static let server = URL(string: "https://mailchat.terraz.org")!

    struct Failure: LocalizedError {
        let status: Int
        let message: String
        var errorDescription: String? { message }
    }

    struct Mailbox: Decodable, Identifiable, Hashable {
        let id: Int64
        let email: String
        let host: String
        let status: String
        let last_error: String?
        let last_sync: Int64?
    }

    struct Summary: Decodable, Identifiable, Hashable {
        let id: Int64
        let mailbox_id: Int64
        let mailbox: String
        let from_name: String
        let from_addr: String
        let subject: String
        let date: Int64
        let preview: String
        let unread: Bool
        let starred: Bool
        /// inbox, sent, drafts, archive, trash or spam. A snoozed mail keeps its own folder.
        let folder: String
        /// To and Cc, lower case, comma-separated; "" for mail fetched before the server kept it.
        let to: String
        /// Snoozed until this time (still to come), else nil.
        let snoozed_until: Int64?
        /// people, orders or others, as the server sorts it (nil from an older server).
        let category: String?
    }

    /// One folder of one mailbox and how much it holds, for the mailbox menu.
    struct Folder: Decodable {
        let mailbox_id: Int64
        let folder: String
        let total: Int
        let unread: Int
    }

    /// GET /api/people/:addr: how much you and they wrote, and their mail.
    struct Person: Decodable {
        let addr: String
        let name: String
        let from_them: Int
        let from_you: Int
        let since: Int64?
        let messages: [Summary]
    }

    /// What /api/send and /api/drafts take.
    struct Outgoing: Encodable {
        struct File: Encodable { let name: String; let mime: String; let data: String }
        var mailbox: Int64
        var to: [String] = []
        var cc: [String] = []
        var bcc: [String] = []
        var subject = ""
        var text = ""
        var html: String?
        var attachments: [File] = []
        var in_reply_to: Int64?
    }

    /// A calendar invitation in a mail (its text/calendar part, METHOD:REQUEST), as the server
    /// reads it. Missing text comes as "".
    struct Event: Decodable, Hashable {
        let summary: String
        /// Seconds since 1970, UTC. For an all-day event: midnight UTC of its first and last+1 day.
        let start: Int64?
        let end: Int64?
        /// DTSTART;VALUE=DATE: a day, no time.
        let all_day: Bool
        let location: String
        let organizer: String
        let uid: String
    }

    /// A file sent with a mail; `index` asks the server for it.
    struct Attachment: Decodable, Hashable {
        let index: Int
        let name: String
        let mime: String
        let size: Int64
    }

    struct Message: Decodable {
        let id: Int64
        let from_name: String
        let from_addr: String
        let to: [String]
        let cc: [String]
        let subject: String
        let date: Int64?
        let text: String?
        let html: String?
        /// The invitation it carries, if any.
        let event: Event?
        /// Its files (pictures shown in the HTML are not in it).
        let attachments: [Attachment]

        /// The words to read as plain text. Some senders (PayPal…) put HTML in the text part, or
        /// send no text part: then the text comes from the HTML, without its tags.
        var plain: String {
            let t = text ?? ""
            if !t.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty && !t.looksLikeHTML { return t }
            let source = t.looksLikeHTML ? t : (html ?? "")
            return source.htmlStripped
        }
    }

    private struct Token: Decodable { let token: String }
    private struct Mailboxes: Decodable { let mailboxes: [Mailbox] }
    private struct Messages: Decodable { let messages: [Summary] }
    private struct Folders: Decodable { let folders: [Folder] }
    private struct Blocked: Decodable { let blocked: [String] }
    private struct ErrorBody: Decodable { let error: String }

    static func signIn(email: String, password: String) async throws -> String {
        let body = try JSONSerialization.data(withJSONObject: ["email": email, "password": password])
        let t: Token = try await call("POST", "/api/login", token: nil, body: body)
        return t.token
    }

    /// A new Lofimail account; the server asks for its invitation code.
    static func signUp(email: String, password: String, invite: String) async throws -> String {
        let body = try JSONSerialization.data(withJSONObject: ["email": email, "password": password, "invite": invite])
        let t: Token = try await call("POST", "/api/signup", token: nil, body: body)
        return t.token
    }

    /// Add a mailbox to the account. The server tries the password before keeping it,
    /// and guesses the IMAP server from the address when host is empty.
    static func addMailbox(token: String, email: String, password: String, host: String, port: Int, username: String) async throws {
        var b: [String: Any] = ["email": email, "password": password, "port": port]
        if !host.isEmpty { b["host"] = host }
        if !username.isEmpty { b["username"] = username }
        let _: [String: Int64] = try await call("POST", "/api/mailboxes", token: token, body: try JSONSerialization.data(withJSONObject: b))
    }

    /// This iPhone takes notifications of new mail.
    static func addDevice(token: String, device: String, env: String, kinds: [String]) async throws {
        let b = try JSONSerialization.data(withJSONObject: ["token": device, "env": env, "kinds": kinds] as [String: Any])
        let _: [String: Bool] = try await call("POST", "/api/devices", token: token, body: b)
    }

    static func testPush(token: String, device: String) async throws {
        let b = try JSONSerialization.data(withJSONObject: ["token": device])
        let _: [String: Bool] = try await call("POST", "/api/devices/test", token: token, body: b)
    }

    static func removeDevice(token: String, device: String) async throws {
        let _: [String: Bool] = try await call("DELETE", "/api/devices/\(device)", token: token, body: nil)
    }

    static func signOut(token: String) async {
        let _: [String: Bool]? = try? await call("POST", "/api/logout", token: token, body: nil)
    }

    static func mailboxes(token: String) async throws -> [Mailbox] {
        let r: Mailboxes = try await call("GET", "/api/mailboxes", token: token, body: nil)
        return r.mailboxes
    }

    /// One folder (inbox, sent, drafts, archive, trash, spam or snoozed), newest first; `before`
    /// (a date) pages back.
    static func messages(token: String, folder: String = "inbox", mailbox: Int64?, before: Int64?, limit: Int = 50) async throws -> [Summary] {
        var q = ["folder=\(folder)", "limit=\(limit)"]
        if let mailbox { q.append("mailbox=\(mailbox)") }
        if let before { q.append("before=\(before)") }
        let r: Messages = try await call("GET", "/api/messages?" + q.joined(separator: "&"), token: token, body: nil)
        return r.messages
    }

    /// Every folder of every mailbox with how much it holds.
    static func folders(token: String) async throws -> [Folder] {
        let r: Folders = try await call("GET", "/api/folders", token: token, body: nil)
        return r.folders
    }

    /// Mail of every folder with all the words, newest first.
    static func search(token: String, _ q: String) async throws -> [Summary] {
        let r: Messages = try await call("GET", "/api/search?limit=100&q=" + escape(q), token: token, body: nil)
        return r.messages
    }

    static func message(token: String, id: Int64) async throws -> Message {
        try await call("GET", "/api/messages/\(id)", token: token, body: nil)
    }

    /// read, unread, star, unstar, archive, spam, notspam or trash, done on the mail server by the
    /// Lofimail server.
    static func act(token: String, id: Int64, _ action: String) async throws {
        let _: [String: Bool] = try await call("POST", "/api/messages/\(id)/\(action)", token: token, body: nil)
    }

    /// Hide a mail from the Inbox until `until` (on the Lofimail server only).
    static func snooze(token: String, id: Int64, until: Int64) async throws {
        let b = try JSONSerialization.data(withJSONObject: ["until": until])
        let _: [String: Bool] = try await call("POST", "/api/messages/\(id)/snooze", token: token, body: b)
    }

    static func unsnooze(token: String, id: Int64) async throws {
        let _: [String: Bool] = try await call("POST", "/api/messages/\(id)/unsnooze", token: token, body: nil)
    }

    /// Answer an invitation: accept, tentative or decline. The server mails the organizer.
    static func rsvp(token: String, id: Int64, _ answer: String) async throws {
        let b = try JSONSerialization.data(withJSONObject: ["answer": answer])
        let _: [String: Bool] = try await call("POST", "/api/messages/\(id)/rsvp", token: token, body: b)
    }

    /// The mail's source as received.
    static func raw(token: String, id: Int64) async throws -> String {
        let d = try await bytes("/api/messages/\(id)/raw", token: token)
        return String(decoding: d, as: UTF8.self)
    }

    /// One attached file's bytes.
    static func attachment(token: String, id: Int64, index: Int) async throws -> Data {
        try await bytes("/api/messages/\(id)/attachments/\(index)", token: token)
    }

    static func blocked(token: String) async throws -> [String] {
        let r: Blocked = try await call("GET", "/api/blocked", token: token, body: nil)
        return r.blocked
    }

    static func block(token: String, _ addr: String) async throws {
        let b = try JSONSerialization.data(withJSONObject: ["addr": addr])
        let _: [String: Bool] = try await call("POST", "/api/blocked", token: token, body: b)
    }

    /// Move to…: this sender's mail, past and future, goes to this category on every device.
    static func setCategory(token: String, _ addr: String, _ category: String) async throws {
        let b = try JSONSerialization.data(withJSONObject: ["addr": addr, "category": category])
        let _: [String: Bool] = try await call("PUT", "/api/categories", token: token, body: b)
    }

    static func unblock(token: String, _ addr: String) async throws {
        let _: [String: Bool] = try await call("DELETE", "/api/blocked/" + escape(addr), token: token, body: nil)
    }

    static func person(token: String, _ addr: String) async throws -> Person {
        try await call("GET", "/api/people/" + escape(addr), token: token, body: nil)
    }

    /// Settings → Sync: the same three settings as the Mac app, kept by the Lofimail server.
    struct Sync: Codable, Equatable {
        var interval_minutes: Int
        var days: Int
        var max_messages: Int
        /// The Mac app's defaults.
        static let standard = Sync(interval_minutes: 5, days: 30, max_messages: 250)
    }

    static func sync(token: String) async throws -> Sync {
        try await call("GET", "/api/sync", token: token, body: nil)
    }

    static func setSync(token: String, _ s: Sync) async throws {
        let _: [String: Bool] = try await call("PUT", "/api/sync", token: token, body: try JSONEncoder().encode(s))
    }

    /// Refresh Now: the server reads every mailbox now, then answers.
    static func syncNow(token: String) async throws {
        let _: [String: Bool] = try await call("POST", "/api/sync/now", token: token, body: nil)
    }

    static func send(token: String, _ mail: Outgoing) async throws {
        let _: [String: Bool] = try await call("POST", "/api/send", token: token, body: try JSONEncoder().encode(mail), timeout: 300)
    }

    /// Put a draft in the mailbox's Drafts folder. No id comes back: it shows after the next fetch.
    static func saveDraft(token: String, _ mail: Outgoing) async throws {
        let _: [String: Bool] = try await call("POST", "/api/drafts", token: token, body: try JSONEncoder().encode(mail), timeout: 300)
    }

    static func deleteDraft(token: String, id: Int64) async throws {
        let _: [String: Bool] = try await call("DELETE", "/api/drafts/\(id)", token: token, body: nil)
    }

    /// Settings → To-do: the account's OpenTodo server. The token is kept on the server, never sent back.
    struct OpenTodo: Decodable {
        let url: String
        let has_token: Bool
    }

    static func openTodo(token: String) async throws -> OpenTodo {
        try await call("GET", "/api/integrations/opentodo", token: token, body: nil)
    }

    /// `todoToken` nil or empty: the saved one is kept, unless the address changed. Whether a token is saved.
    @discardableResult
    static func setOpenTodo(token: String, url: String, todoToken: String?) async throws -> Bool {
        var b = ["url": url]
        if let t = todoToken, !t.isEmpty { b["token"] = t }
        let r: [String: Bool] = try await call("PUT", "/api/integrations/opentodo", token: token, body: try JSONSerialization.data(withJSONObject: b))
        return r["has_token"] ?? false
    }

    /// The server posts the task to the account's OpenTodo.
    static func addTodo(token: String, title: String, description: String, key: String) async throws {
        let b = ["title": title, "description": description, "key": key]
        let _: [String: Bool] = try await call("POST", "/api/todo", token: token, body: try JSONSerialization.data(withJSONObject: b))
    }

    /// Text for a path or query: only letters, digits and -._~ stay as they are ("+" would read as a space).
    private static func escape(_ s: String) -> String {
        s.addingPercentEncoding(withAllowedCharacters: CharacterSet(charactersIn: "abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789-._~")) ?? s
    }

    /// `timeout`: how long the server may stay silent. Sending files and saving drafts wait on the
    /// mail server: a short one would say "failed" for mail that went, and a second tap sends it twice.
    private static func call<T: Decodable>(_ method: String, _ path: String, token: String?, body: Data?, timeout: TimeInterval = 30) async throws -> T {
        try JSONDecoder().decode(T.self, from: await request(method, path, token: token, body: body, timeout: timeout))
    }

    /// A route that answers with bytes, not JSON.
    private static func bytes(_ path: String, token: String) async throws -> Data {
        try await request("GET", path, token: token, body: nil, timeout: 120)
    }

    private static func request(_ method: String, _ path: String, token: String?, body: Data?, timeout: TimeInterval = 30) async throws -> Data {
        guard let url = URL(string: path, relativeTo: server) else { throw Failure(status: 0, message: "Bad address") }
        var req = URLRequest(url: url, timeoutInterval: timeout)
        req.httpMethod = method
        if let token { req.setValue("Bearer \(token)", forHTTPHeaderField: "Authorization") }
        if let body {
            req.httpBody = body
            req.setValue("application/json", forHTTPHeaderField: "Content-Type")
        }
        let data: Data
        let resp: URLResponse
        do {
            (data, resp) = try await URLSession.shared.data(for: req)
        } catch {
            throw Failure(status: 0, message: "Couldn't reach the Lofimail server")
        }
        let status = (resp as? HTTPURLResponse)?.statusCode ?? 0
        guard (200..<300).contains(status) else {
            let msg = (try? JSONDecoder().decode(ErrorBody.self, from: data))?.error ?? "The server answered \(status)"
            throw Failure(status: status, message: msg)
        }
        return data
    }
}
