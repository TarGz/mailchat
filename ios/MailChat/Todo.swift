import EventKit
import Foundation
import Security

/// "Add to Todo", as on the Mac: a task made from the mail's subject, its sender and date as
/// the note, in iOS Reminders or in OpenTodo (Settings → To-do). OpenTodo's address and token
/// are kept in the Lofimail account, so every device signed in to it uses them.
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

    /// The OpenTodo server this device used before the account kept it (0.36): read once, to move it.
    private static var oldServer: String {
        get { UserDefaults.standard.string(forKey: "opentodoURL") ?? "" }
        set { UserDefaults.standard.set(newValue, forKey: "opentodoURL") }
    }

    /// What happened, for the toast.
    static func add(_ m: Mail, token: String?) async -> String {
        target == .openTodo ? await toOpenTodo(m, token: token) : await toReminders(m)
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

    /// The Lofimail server posts the task with the account's OpenTodo token.
    private static func toOpenTodo(_ m: Mail, token: String?) async -> String {
        guard let token else { return "Sign in to Lofimail first" }
        await moveToAccount(token: token)
        do {
            // The same mail twice gives the same task, not a second one.
            try await API.addTodo(token: token, title: title(m), description: note(m), key: "lofimail-ios-\(m.id)")
            return "Added to OpenTodo"
        } catch let f as API.Failure where f.status == 404 && oldToken() != nil {
            // A server older than 0.37: straight to OpenTodo with this device's token.
            return await direct(m)
        } catch {
            return error.localizedDescription
        }
    }

    /// Before 0.37, as the Mac did: POST /api/v1/tasks with this device's token.
    private static func direct(_ m: Mail) async -> String {
        guard let token = oldToken(), let url = URL(string: oldServer + "/api/v1/tasks") else { return "Set OpenTodo in Settings → To-do" }
        var req = URLRequest(url: url, timeoutInterval: 15)
        req.httpMethod = "POST"
        req.setValue("Bearer \(token)", forHTTPHeaderField: "Authorization")
        req.setValue("application/json", forHTTPHeaderField: "Content-Type")
        req.setValue("lofimail-ios-\(m.id)", forHTTPHeaderField: "Idempotency-Key")
        req.httpBody = try? JSONSerialization.data(withJSONObject: ["title": title(m), "description": note(m)])
        do {
            let (_, resp) = try await URLSession.shared.data(for: req)
            let code = (resp as? HTTPURLResponse)?.statusCode ?? 0
            return (200..<300).contains(code) ? "Added to OpenTodo" : "OpenTodo answered \(code)"
        } catch {
            return "OpenTodo couldn't be reached: \(error.localizedDescription)"
        }
    }

    /// A token this device kept in its keychain before 0.37 goes to the Lofimail account, once;
    /// it leaves the keychain only when the server has it. An account that already has one keeps its own.
    static func moveToAccount(token: String) async {
        guard let old = oldToken() else { return }
        do {
            let now = try await API.openTodo(token: token)
            if !now.has_token { try await API.setOpenTodo(token: token, url: oldServer, todoToken: old) }
            SecItemDelete(query() as CFDictionary)
            oldServer = ""
        } catch {
            // The server can't take it yet (older than 0.37, or offline): kept for next time.
        }
    }

    // MARK: the token this device kept before 0.37, in its keychain, one per server

    private static func query() -> [String: Any] {
        [kSecClass as String: kSecClassGenericPassword, kSecAttrService as String: "mailchat-opentodo", kSecAttrAccount as String: oldServer]
    }

    private static func oldToken() -> String? {
        guard !oldServer.isEmpty else { return nil }
        var q = query()
        q[kSecReturnData as String] = true
        q[kSecMatchLimit as String] = kSecMatchLimitOne
        var out: AnyObject?
        guard SecItemCopyMatching(q as CFDictionary, &out) == errSecSuccess, let d = out as? Data else { return nil }
        return String(data: d, encoding: .utf8)
    }
}
