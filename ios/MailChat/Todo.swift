import EventKit
import Foundation
import Security

/// "Add to Todo", as on the Mac: a task made from the mail's subject, its sender and date as
/// the note, in iOS Reminders or in OpenTodo (Settings → To-do).
@MainActor
enum Todo {
    private static let events = EKEventStore()

    enum Target: String, CaseIterable {
        case reminders, openTodo
        var label: String { self == .reminders ? "Reminders" : "OpenTodo" }
    }

    /// Where Add to Todo sends the mail, on this device.
    static var target: Target {
        get { Target(rawValue: UserDefaults.standard.string(forKey: "todoTarget") ?? "") ?? .reminders }
        set { UserDefaults.standard.set(newValue.rawValue, forKey: "todoTarget") }
    }

    /// The OpenTodo server, written "https://x.y" with no trailing slash.
    static var server: String {
        get { UserDefaults.standard.string(forKey: "opentodoURL") ?? "" }
        set { UserDefaults.standard.set(newValue, forKey: "opentodoURL") }
    }

    /// What happened, for the toast.
    static func add(_ m: Mail) async -> String {
        target == .openTodo ? await toOpenTodo(m) : await toReminders(m)
    }

    private static func title(_ m: Mail) -> String { m.subject.isEmpty ? "(no subject)" : m.subject }
    private static func note(_ m: Mail) -> String { "From \(m.who) <\(m.fromAddr)> · \(m.date.formatted(date: .abbreviated, time: .shortened))" }

    private static func toReminders(_ m: Mail) async -> String {
        do {
            guard try await events.requestFullAccessToReminders() else {
                return "Lofimail can't add to Reminders: allow it in iOS Settings → Lofimail"
            }
            guard let list = events.defaultCalendarForNewReminders() else { return "There is no Reminders list to add to" }
            let r = EKReminder(eventStore: events)
            r.title = title(m)
            r.notes = note(m)
            r.calendar = list
            try events.save(r, commit: true)
            return "Added to Reminders"
        } catch {
            return "Couldn't add to Reminders: \(error.localizedDescription)"
        }
    }

    /// POST /api/v1/tasks with the token from OpenTodo, as the Mac does.
    private static func toOpenTodo(_ m: Mail) async -> String {
        let base = server
        guard base.hasPrefix("https://") || base.hasPrefix("http://"), let url = URL(string: base + "/api/v1/tasks") else {
            return "Set your OpenTodo server address in Settings → To-do"
        }
        guard let token = loadToken() else { return "Paste your OpenTodo token in Settings → To-do" }
        var req = URLRequest(url: url, timeoutInterval: 15)
        req.httpMethod = "POST"
        req.setValue("Bearer \(token)", forHTTPHeaderField: "Authorization")
        req.setValue("application/json", forHTTPHeaderField: "Content-Type")
        // The same mail twice gives the same task, not a second one.
        req.setValue("lofimail-ios-\(m.id)", forHTTPHeaderField: "Idempotency-Key")
        req.httpBody = try? JSONSerialization.data(withJSONObject: ["title": title(m), "description": note(m)])
        do {
            let (data, resp) = try await URLSession.shared.data(for: req)
            let code = (resp as? HTTPURLResponse)?.statusCode ?? 0
            if (200..<300).contains(code) { return "Added to OpenTodo" }
            let msg = ((try? JSONSerialization.jsonObject(with: data)) as? [String: Any]).flatMap { ($0["error"] as? [String: Any])?["message"] as? String } ?? ""
            switch code {
            case 401: return "OpenTodo refused the token: create a new one and paste it in Settings → To-do"
            case 403: return "OpenTodo doesn't let this token create tasks (\(msg))"
            default: return "OpenTodo answered \(code): \(msg)"
            }
        } catch {
            return "OpenTodo couldn't be reached: \(error.localizedDescription)"
        }
    }

    // MARK: token, in this device's keychain, one per server

    private static func query() -> [String: Any] {
        [kSecClass as String: kSecClassGenericPassword, kSecAttrService as String: "mailchat-opentodo", kSecAttrAccount as String: server]
    }

    static var hasToken: Bool { !server.isEmpty && loadToken() != nil }

    static func saveToken(_ token: String) {
        guard !server.isEmpty, !token.isEmpty else { return }
        SecItemDelete(query() as CFDictionary)
        var q = query()
        q[kSecValueData as String] = Data(token.utf8)
        q[kSecAttrAccessible as String] = kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly
        SecItemAdd(q as CFDictionary, nil)
    }

    private static func loadToken() -> String? {
        var q = query()
        q[kSecReturnData as String] = true
        q[kSecMatchLimit as String] = kSecMatchLimitOne
        var out: AnyObject?
        guard SecItemCopyMatching(q as CFDictionary, &out) == errSecSuccess, let d = out as? Data else { return nil }
        return String(data: d, encoding: .utf8)
    }
}
