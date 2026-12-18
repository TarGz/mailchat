import SwiftUI

/// The reader's clock: "Snooze until" later today, tomorrow morning or evening, next week, or a
/// chosen date. The sheet is as tall as its rows; choosing a date opens it full height.
struct SnoozeSheet: View {
    @Environment(\.pal) private var pal
    @Binding var detent: PresentationDetent
    let pick: (Date) -> Void
    @State private var choosing = false
    @State private var date = Calendar.current.date(byAdding: .day, value: 1, to: .now) ?? .now

    /// The four quick choices, from now. "Later today" only while 18:00 is still an hour away.
    static func choices(_ now: Date = .now) -> [(String, Date)] {
        let cal = Calendar.current
        func at(_ day: Date, _ hour: Int) -> Date? { cal.date(bySettingHour: hour, minute: 0, second: 0, of: day) }
        var out: [(String, Date)] = []
        if let evening = at(now, 18), evening.timeIntervalSince(now) > 3600 { out.append(("Later today", evening)) }
        if let tomorrow = cal.date(byAdding: .day, value: 1, to: now) {
            if let d = at(tomorrow, 8) { out.append(("Tomorrow morning", d)) }
            if let d = at(tomorrow, 18) { out.append(("Tomorrow evening", d)) }
        }
        if let monday = cal.nextDate(after: now, matching: DateComponents(hour: 8, minute: 0, weekday: 2), matchingPolicy: .nextTime) {
            out.append(("Next week", monday))
        }
        return out
    }

    /// 18:00 today, else "Fri 08:00".
    static func label(_ d: Date) -> String {
        let f = DateFormatter()
        f.dateFormat = Calendar.current.isDateInToday(d) ? "HH:mm" : "EEE HH:mm"
        return f.string(from: d)
    }

    var body: some View {
        VStack(spacing: 2) {
            Text("Snooze until").font(.system(size: 17, weight: .semibold)).foregroundStyle(pal.ink)
                .frame(height: 20).padding(.top, 25).padding(.bottom, 8)
            if choosing {
                DatePicker("", selection: $date, in: Date.now..., displayedComponents: [.date, .hourAndMinute])
                    .datePickerStyle(.graphical).labelsHidden().tint(pal.rust)
                    .padding(.horizontal, 16)
                PillButton(title: "Snooze until \(Self.label(date))", height: 52) { pick(date) }
                    .padding(.horizontal, 16).padding(.top, 12)
            } else {
                ForEach(Self.choices(), id: \.0) { title, d in
                    Button { pick(d) } label: { row("clock", title, value: Self.label(d)) }
                        .buttonStyle(.plain)
                }
                Rectangle().fill(pal.faint).frame(height: 1).padding(.leading, 16).padding(.vertical, 4)
                Button {
                    withAnimation(.snappy) { choosing = true; detent = .large }
                } label: { row("calendar", "Choose a date…", chevron: true) }
                    .buttonStyle(.plain)
            }
            Spacer(minLength: 0)
        }
        .padding(.horizontal, 12)
    }

    private func row(_ icon: String, _ title: String, value: String? = nil, chevron: Bool = false) -> some View {
        HStack(spacing: 12) {
            Image(systemName: icon).font(.system(size: 17)).foregroundStyle(pal.ink).frame(width: 20, height: 20)
            Text(title).font(.system(size: 16)).foregroundStyle(pal.ink)
            Spacer(minLength: 8)
            if let value { Text(value).font(.system(size: 15)).foregroundStyle(pal.muted) }
            if chevron { Image(systemName: "chevron.right").font(.system(size: 13, weight: .semibold)).foregroundStyle(pal.muted).frame(width: 16) }
        }
        .padding(.horizontal, 16).frame(height: 46).contentShape(Rectangle())
    }
}
