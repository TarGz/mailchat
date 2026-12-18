import EventKit
import Foundation

/// "Add to Todo", as on the Mac: a reminder in iOS Reminders with the mail's subject, and who sent it.
@MainActor
enum Todo {
    private static let events = EKEventStore()

    /// What happened, for the toast.
    static func add(_ m: Mail) async -> String {
        do {
            guard try await events.requestFullAccessToReminders() else {
                return "Lofimail can't add to Reminders: allow it in iOS Settings → Lofimail"
            }
            guard let list = events.defaultCalendarForNewReminders() else { return "There is no Reminders list to add to" }
            let r = EKReminder(eventStore: events)
            r.title = m.subject.isEmpty ? "(no subject)" : m.subject
            r.notes = "From \(m.who) <\(m.fromAddr)> · \(m.date.formatted(date: .abbreviated, time: .shortened))"
            r.calendar = list
            try events.save(r, commit: true)
            return "Added to Reminders"
        } catch {
            return "Couldn't add to Reminders: \(error.localizedDescription)"
        }
    }
}
