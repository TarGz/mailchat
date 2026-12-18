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
        /// IMAP \Flagged, as the Mac shows it. Missing from an older server.
        let starred: Bool?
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

    /// The newest mail first; `before` (a date) pages back.
    static func messages(token: String, mailbox: Int64?, before: Int64?, limit: Int = 50) async throws -> [Summary] {
        var q = ["limit=\(limit)"]
        if let mailbox { q.append("mailbox=\(mailbox)") }
        if let before { q.append("before=\(before)") }
        let r: Messages = try await call("GET", "/api/messages?" + q.joined(separator: "&"), token: token, body: nil)
        return r.messages
    }

    static func message(token: String, id: Int64) async throws -> Message {
        try await call("GET", "/api/messages/\(id)", token: token, body: nil)
    }

    /// read, unread, star, unstar, archive or spam, done on the mail server by the Lofimail server.
    static func act(token: String, id: Int64, _ action: String) async throws {
        let _: [String: Bool] = try await call("POST", "/api/messages/\(id)/\(action)", token: token, body: nil)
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

    static func send(token: String, mailbox: Int64, to: [String], subject: String, body: String) async throws {
        let b = try JSONSerialization.data(withJSONObject: ["mailbox": mailbox, "to": to, "subject": subject, "text": body] as [String: Any])
        let _: [String: Bool] = try await call("POST", "/api/send", token: token, body: b)
    }

    private static func call<T: Decodable>(_ method: String, _ path: String, token: String?, body: Data?) async throws -> T {
        guard let url = URL(string: path, relativeTo: server) else { throw Failure(status: 0, message: "Bad address") }
        var req = URLRequest(url: url, timeoutInterval: 30)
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
        return try JSONDecoder().decode(T.self, from: data)
    }
}
