import SwiftUI

/// A page under Settings: back button, title, content.
struct Page<C: View>: View {
    @Environment(\.pal) private var pal
    @Environment(\.dismiss) private var dismiss
    let title: String
    var subtitle: String?
    var trailing: (label: String, action: () -> Void)?
    @ViewBuilder let content: C

    var body: some View {
        VStack(spacing: 0) {
            HStack {
                RoundButton(icon: "chevron.left") { dismiss() }
                Spacer()
                VStack(spacing: 1) {
                    Text(title).font(.system(size: 17, weight: .semibold)).foregroundStyle(pal.ink)
                    if let subtitle { Text(subtitle).font(.system(size: 12.5, weight: .medium)).foregroundStyle(pal.muted) }
                }
                Spacer()
                if let trailing {
                    Button(trailing.label, action: trailing.action)
                        .font(.system(size: 15.5, weight: .semibold)).foregroundStyle(pal.ink)
                        .padding(.horizontal, 18).frame(height: 44).background(pal.card, in: Capsule()).cardShadow(pal)
                } else {
                    Color.clear.frame(width: 48, height: 48)
                }
            }
            .padding(.horizontal, 16).padding(.top, 8).padding(.bottom, 4)
            content
        }
        .background(pal.paper.ignoresSafeArea())
        .toolbar(.hidden, for: .navigationBar)
    }
}

/// Settings, as in the mockup: Back and a big title on the left, the account, one card of rows
/// with bare icons, Blocked Senders, then Sign Out.
struct SettingsView: View {
    @Environment(Session.self) private var session
    @Environment(Store.self) private var store
    @Environment(Appearance.self) private var look
    @Environment(\.pal) private var pal
    @Environment(\.dismiss) private var dismiss
    @AppStorage("notify") private var notify = true
    @State private var signingOut = false

    var body: some View {
        VStack(spacing: 0) {
            HStack(spacing: 12) {
                RoundButton(icon: "chevron.left") { dismiss() }
                Text("Settings").font(.system(size: 28, weight: .bold)).foregroundStyle(pal.ink)
                Spacer()
            }
            .frame(height: 44)
            .padding(.horizontal, 16).padding(.top, 8).padding(.bottom, 14)
            ScrollView {
                VStack(spacing: 14) {
                    NavigationLink(value: Route.account) {
                        HStack(spacing: 12) {
                            AvatarView(name: displayName.isEmpty ? (session.email ?? "?") : displayName, size: 44, fill: pal.pill)
                            VStack(alignment: .leading, spacing: 0) {
                                Text(displayName).font(.system(size: 15.5, weight: .semibold)).foregroundStyle(pal.ink)
                                Text("Lofimail account").font(.system(size: 13)).foregroundStyle(pal.muted)
                            }
                            Spacer()
                            Image(systemName: "chevron.right").font(.system(size: 13, weight: .semibold)).foregroundStyle(pal.muted).frame(width: 16)
                        }
                        .padding(.horizontal, 16).frame(height: 72)
                        .background(pal.card, in: RoundedRectangle(cornerRadius: 22)).cardShadow(pal)
                    }
                    .buttonStyle(.plain)

                    Card {
                        NavigationLink(value: Route.mailboxes) { PlainRow(icon: "tray", title: "Mailboxes", value: "\(store.mailboxes.count)") }
                        RowLine()
                        NavigationLink(value: Route.signatures) { PlainRow(icon: "square.and.pencil", title: "Signatures") }
                        RowLine()
                        NavigationLink(value: Route.appearance) { PlainRow(icon: "star", title: "Appearance", value: look.label) }
                        RowLine()
                        NavigationLink(value: Route.sync) { PlainRow(icon: "arrow.triangle.2.circlepath", title: "Sync") }
                        RowLine()
                        NavigationLink(value: Route.todo) { PlainRow(icon: "checkmark.circle", title: "To-do", value: Todo.target == .openTodo ? "OpenTodo" : "Reminders") }
                        RowLine()
                        NavigationLink(value: Route.notifications) { PlainRow(icon: "envelope", title: "Notifications", value: notify && !Push.denied ? "On" : "Off") }
                        RowLine()
                        Button {
                            store.toast = Toast(text: "Reclassified all mail · \(store.reclassify()) changed")
                        } label: { PlainRow(icon: "tag", title: "Reclassify All Mail") }
                    }
                    .buttonStyle(.plain)

                    Card {
                        NavigationLink(value: Route.blocked) { PlainRow(icon: "nosign", title: "Blocked Senders", value: "\(store.blocked.count)") }
                            .buttonStyle(.plain)
                    }

                    Card {
                        Button { signingOut = true } label: {
                            Text("Sign Out").font(.system(size: 16)).foregroundStyle(pal.red)
                                .padding(.horizontal, 16).frame(maxWidth: .infinity, minHeight: 46, alignment: .leading).contentShape(Rectangle())
                        }
                        .buttonStyle(.plain)
                    }

                    Text(appVersion).font(.system(size: 13)).foregroundStyle(pal.muted)
                        .frame(maxWidth: .infinity).padding(.top, 8)
                }
                .padding(.horizontal, 16).padding(.bottom, 40)
            }
        }
        .background(pal.paper.ignoresSafeArea())
        .toolbar(.hidden, for: .navigationBar)
        .confirmationDialog("Sign out of Lofimail? Your mail leaves this iPhone. It stays on the server and your Mac.", isPresented: $signingOut, titleVisibility: .visible) {
            Button("Sign Out", role: .destructive) { Task { await session.signOut() } }
        }
    }

    /// "Lofimail 0.1.0 (15)": the version, then the build number TestFlight shows.
    private var appVersion: String {
        let info = Bundle.main.infoDictionary
        let v = info?["CFBundleShortVersionString"] as? String ?? "?"
        let b = info?["CFBundleVersion"] as? String ?? "?"
        return "Lofimail \(v) (\(b))"
    }

    private var displayName: String {
        let local = (session.email ?? "").split(separator: "@").first.map(String.init) ?? ""
        return local.split(whereSeparator: { $0 == "." || $0 == "_" }).map { $0.prefix(1).uppercased() + $0.dropFirst() }.joined(separator: " ")
    }
}

/// Settings → Notifications: new mail notifications on this iPhone, which kinds, and a test.
struct NotificationsPage: View {
    @Environment(Session.self) private var session
    @Environment(Store.self) private var store
    @Environment(\.pal) private var pal
    @AppStorage("notify") private var notify = true
    @AppStorage("notify.people") private var notifyPeople = true
    @AppStorage("notify.orders") private var notifyOrders = false
    @AppStorage("notify.others") private var notifyOthers = false
    @State private var testing = false

    var body: some View {
        Page(title: "Notifications") {
            ScrollView {
                VStack(spacing: 0) {
                    Group2 {
                        HStack(spacing: 14) {
                            Image(systemName: "bell").font(.system(size: 17, weight: .medium)).foregroundStyle(pal.rust)
                                .frame(width: 38, height: 38).background(pal.rustBg, in: RoundedRectangle(cornerRadius: 12))
                            VStack(alignment: .leading, spacing: 2) {
                                Text("New mail notifications").font(.system(size: 16.5)).foregroundStyle(pal.ink)
                                Text(Push.denied && notify ? "Turned off in iOS Settings → Lofimail" : kindsLabel)
                                    .font(.system(size: 13)).foregroundStyle(Push.denied && notify ? pal.red : pal.muted)
                            }
                            Spacer()
                            Toggle("", isOn: $notify).labelsHidden()
                                .onChange(of: notify) { _, on in
                                    guard let t = session.token else { return }
                                    Task { if on { await Push.enable(session: t) } else { await Push.disable(session: t) } }
                                }
                        }
                        .padding(.horizontal, 18).padding(.vertical, 12)
                        if notify {
                            Hairline()
                            kindToggle("People", $notifyPeople)
                            Hairline()
                            kindToggle("Orders", $notifyOrders)
                            Hairline()
                            kindToggle("Others", $notifyOthers)
                            Hairline()
                            Button {
                                guard let t = session.token, !testing else { return }
                                testing = true
                                Task {
                                    let why = await Push.test(session: t)
                                    store.toast = Toast(text: why ?? "Test sent. It arrives in a few seconds.")
                                    testing = false
                                }
                            } label: {
                                HStack {
                                    Text("Send Test Notification").font(.system(size: 16.5)).foregroundStyle(pal.rust)
                                    Spacer()
                                    if testing { ProgressView() }
                                }
                                .padding(.horizontal, 18).padding(.vertical, 14).contentShape(Rectangle())
                            }
                            .buttonStyle(.plain)
                        }
                    }
                    .padding(.top, 10)
                }
                .padding(.bottom, 40)
            }
        }
    }

    private var kindsLabel: String {
        let on = [("People", notifyPeople), ("Orders", notifyOrders), ("Others", notifyOthers)].filter(\.1).map(\.0)
        return on.isEmpty ? "No kind of mail chosen" : on.joined(separator: ", ")
    }

    /// One kind of mail that notifies, or not; the server learns it at once.
    private func kindToggle(_ title: String, _ on: Binding<Bool>) -> some View {
        HStack {
            Text(title).font(.system(size: 16)).foregroundStyle(pal.ink)
            Spacer()
            Toggle("", isOn: on).labelsHidden()
                .onChange(of: on.wrappedValue) { _, _ in Task { await Push.upload() } }
        }
        .padding(.leading, 70).padding(.trailing, 18).padding(.vertical, 8)
    }
}

/// Settings → Blocked Senders: the addresses whose mail is hidden, each with Unblock.
/// The server keeps them, for every device.
struct BlockedPage: View {
    @Environment(Session.self) private var session
    @Environment(Store.self) private var store
    @Environment(\.pal) private var pal

    var body: some View {
        Page(title: "Blocked Senders") {
            ScrollView {
                if store.blocked.isEmpty {
                    EmptyState(icon: "nosign", title: "Nobody is blocked", text: "Block Sender, in a mail's “…”, hides everything from them.")
                } else {
                    Card {
                        ForEach(Array(store.blocked.enumerated()), id: \.element) { i, addr in
                            if i > 0 { RowLine() }
                            HStack(spacing: 12) {
                                Image(systemName: "nosign").font(.system(size: 17)).foregroundStyle(pal.ink).frame(width: 20)
                                Text(addr).font(.system(size: 16)).foregroundStyle(pal.ink).lineLimit(1)
                                Spacer(minLength: 8)
                                Button("Unblock") { store.unblock(addr, token: session.token) }
                                    .font(.system(size: 15, weight: .semibold)).foregroundStyle(pal.rust)
                            }
                            .padding(.horizontal, 16).frame(height: 46)
                        }
                    }
                    .padding(.horizontal, 16).padding(.top, 10)
                }
            }
        }
    }
}

/// The Lofimail account: who signs in, where the mailboxes are kept, Sign Out.
struct AccountPage: View {
    @Environment(Session.self) private var session
    @Environment(Store.self) private var store
    @Environment(\.pal) private var pal
    @State private var confirm = false

    var body: some View {
        Page(title: "Lofimail Account") {
            ScrollView {
                VStack(spacing: 0) {
                    VStack(spacing: 10) {
                        AvatarView(name: session.email ?? "?", size: 84)
                        Text(session.email ?? "").font(.system(size: 18, weight: .semibold)).foregroundStyle(pal.ink)
                    }
                    .padding(.top, 18).padding(.bottom, 8)
                    SectionHead(text: "Signed in")
                    Group2 {
                        kv("Server", "mailchat.terraz.org")
                        Hairline(inset: 18)
                        kv("Mailboxes kept", "\(store.mailboxes.count), passwords encrypted")
                        Hairline(inset: 18)
                        kv("This iPhone", "Connected")
                    }
                    Note(text: "This is the account you sign in to Lofimail with. It keeps your mailboxes, so every device you sign in on gets them. Change its password in Lofimail on your Mac.")
                    Group2 {
                        Button { confirm = true } label: {
                            Text("Sign Out").font(.system(size: 16.5, weight: .semibold)).foregroundStyle(pal.red)
                                .frame(maxWidth: .infinity).padding(.vertical, 15)
                        }
                    }
                    .padding(.top, 24)
                }
                .padding(.bottom, 40)
            }
        }
        .confirmationDialog("Sign out of Lofimail? Your mail leaves this iPhone. It stays on the server and your Mac.", isPresented: $confirm, titleVisibility: .visible) {
            Button("Sign Out", role: .destructive) { Task { await session.signOut() } }
        }
    }

    private func kv(_ k: String, _ v: String) -> some View {
        HStack {
            Text(k).foregroundStyle(pal.ink)
            Spacer()
            Text(v).foregroundStyle(pal.muted).multilineTextAlignment(.trailing)
        }
        .font(.system(size: 16)).padding(.horizontal, 18).padding(.vertical, 14)
    }
}

/// The addresses read in Lofimail, and how the server fetches them.
struct MailboxesPage: View {
    @Environment(Store.self) private var store
    @Environment(\.pal) private var pal

    var body: some View {
        Page(title: "Mailboxes") {
            ScrollView {
                SectionHead(text: "The addresses you read in Lofimail")
                Group2 {
                    ForEach(Array(store.mailboxes.enumerated()), id: \.element.id) { i, b in
                        if i > 0 { Hairline() }
                        HStack(spacing: 14) {
                            Text(store.letter(b.id)).font(.system(size: 15, weight: .heavy)).foregroundStyle(.white)
                                .frame(width: 38, height: 38).background(store.color(b.id), in: RoundedRectangle(cornerRadius: 12))
                            VStack(alignment: .leading, spacing: 2) {
                                Text(b.email).font(.system(size: 16.5)).foregroundStyle(pal.ink)
                                HStack(spacing: 6) {
                                    Circle().fill(b.status == "ok" ? Color(hex: 0x34A853) : pal.red).frame(width: 7, height: 7)
                                    Text(state(b)).font(.system(size: 13)).foregroundStyle(pal.muted)
                                }
                            }
                            Spacer()
                        }
                        .padding(.horizontal, 18).padding(.vertical, 12)
                    }
                }
                Group2 {
                    NavigationLink(value: Route.addMailbox) {
                        Cell(icon: "plus", tint: pal.ink, bg: pal.soft, title: "Add Mailbox")
                    }
                    .buttonStyle(.plain)
                }
                .padding(.top, 14)
                Note(text: "To change a mailbox's password, use Lofimail on your Mac: Settings → Accounts.")
            }
        }
    }

    private func state(_ b: API.Mailbox) -> String {
        switch b.status {
        case "ok": b.last_sync.map { "Fetched " + Date(timeIntervalSince1970: TimeInterval($0)).formatted(date: .omitted, time: .shortened) + " by the server" } ?? "First fetch on its way"
        case "auth_failed": "Password refused" + (b.last_error.map { ": \($0)" } ?? "")
        default: "Fetching fails" + (b.last_error.map { ": \($0)" } ?? "")
        }
    }
}

/// Automatic (follows the iPhone), Light or Dark, and which light and dark background.
/// The Mac app's Sync settings, for the Lofimail server: same choices, same defaults.
struct SyncPage: View {
    @Environment(Session.self) private var session
    @Environment(\.pal) private var pal
    @State private var s = API.Sync.standard
    @State private var loaded = false
    @State private var error: String?

    var body: some View {
        Page(title: "Sync") {
            ScrollView {
                VStack(spacing: 0) {
                    SectionHead(text: "Schedule")
                    Group2 {
                        row("clock", "Check for new mail", [1, 5, 15, 30, 0], \.interval_minutes, Self.interval)
                        Hairline()
                        row("tray", "Download mail from", [7, 30, 90, 365], \.days, Self.days)
                        Hairline()
                        row("doc", "Most messages per mailbox", [100, 250, 500, 1000], \.max_messages) { "\($0) messages" }
                    }
                    Note(text: error ?? "The Lofimail server checks your mailboxes and keeps this mail for your iPhone and iPad. Older messages stay on the mail server.")
                }
                .padding(.bottom, 40)
            }
        }
        .task {
            guard let t = session.token, let got = try? await API.sync(token: t) else { return }
            s = got
            loaded = true
        }
    }

    static func interval(_ m: Int) -> String {
        switch m { case 0: "Only when I ask"; case 1: "Every minute"; case 5: "Every 5 minutes"; case 15: "Every 15 minutes"; default: "Every 30 minutes" }
    }

    static func days(_ d: Int) -> String {
        switch d { case 7: "Last 7 days"; case 30: "Last 30 days"; case 90: "Last 90 days"; default: "Last year" }
    }

    private func row(_ icon: String, _ title: String, _ choices: [Int], _ key: WritableKeyPath<API.Sync, Int>, _ label: @escaping (Int) -> String) -> some View {
        HStack(spacing: 14) {
            Image(systemName: icon).font(.system(size: 17, weight: .medium)).foregroundStyle(pal.green)
                .frame(width: 38, height: 38).background(pal.greenBg, in: RoundedRectangle(cornerRadius: 12))
            Text(title).font(.system(size: 16.5)).foregroundStyle(pal.ink)
            Spacer()
            Menu {
                ForEach(choices, id: \.self) { c in
                    Button { save(key, c) } label: {
                        if s[keyPath: key] == c { Label(label(c), systemImage: "checkmark") } else { Text(label(c)) }
                    }
                }
            } label: {
                Text(label(s[keyPath: key])).font(.system(size: 15)).foregroundStyle(pal.muted)
            }
            .disabled(!loaded)
        }
        .padding(.horizontal, 16).padding(.vertical, 12)
    }

    private func save(_ key: WritableKeyPath<API.Sync, Int>, _ v: Int) {
        let before = s
        s[keyPath: key] = v
        guard let t = session.token else { return }
        Task {
            do {
                try await API.setSync(token: t, s)
                error = nil
            } catch {
                s = before
                self.error = "Not saved: \(error.localizedDescription)"
            }
        }
    }
}

/// The Mac app's To-do settings: where Add to Todo sends the mail, Reminders or OpenTodo.
struct TodoPage: View {
    @Environment(Session.self) private var session
    @Environment(\.pal) private var pal
    @State private var target = Todo.target
    @State private var url = ""
    /// The address the Lofimail account has; nil until read.
    @State private var sentURL: String?
    @State private var token = ""
    @State private var saved = false
    @State private var note: String?

    var body: some View {
        Page(title: "To-do") {
            ScrollView {
                VStack(spacing: 0) {
                    SectionHead(text: "Add to Todo")
                    Group2 {
                        HStack(spacing: 14) {
                            Image(systemName: "checkmark.circle").font(.system(size: 17, weight: .medium)).foregroundStyle(pal.green)
                                .frame(width: 38, height: 38).background(pal.greenBg, in: RoundedRectangle(cornerRadius: 12))
                            Text("Send to").font(.system(size: 16.5)).foregroundStyle(pal.ink)
                            Spacer()
                            Menu {
                                ForEach(Todo.Target.allCases, id: \.self) { t in
                                    Button { target = t; Todo.target = t } label: {
                                        if target == t { Label(t.label, systemImage: "checkmark") } else { Text(t.label) }
                                    }
                                }
                            } label: {
                                Text(target.label).font(.system(size: 15)).foregroundStyle(pal.muted)
                            }
                        }
                        .padding(.horizontal, 16).padding(.vertical, 12)
                    }
                    Note(text: "The mail's subject becomes the task, its sender and date the note.")

                    if target == .openTodo {
                        SectionHead(text: "OpenTodo")
                        Group2 {
                            field("Server address") {
                                TextField("https://todo.example.com", text: $url)
                                    .keyboardType(.URL).textInputAutocapitalization(.never).autocorrectionDisabled()
                                    .onSubmit(saveURL)
                            }
                            Hairline(inset: 18)
                            field("Token") {
                                if saved {
                                    HStack {
                                        Text("Saved in your Lofimail account").foregroundStyle(pal.green)
                                        Spacer()
                                        Button("Replace") { saved = false }.foregroundStyle(pal.blue)
                                    }
                                } else {
                                    HStack {
                                        SecureField("ot_…", text: $token).textInputAutocapitalization(.never).autocorrectionDisabled()
                                        if !token.trimmingCharacters(in: .whitespaces).isEmpty {
                                            Button("Save") { saveToken() }.font(.system(size: 15.5, weight: .semibold)).foregroundStyle(pal.blue)
                                        }
                                    }
                                }
                            }
                        }
                        Note(text: note ?? "Create it in OpenTodo: Settings → Integrations → API tokens → New token. Your Lofimail account keeps it: every iPhone, iPad and Mac signed in uses it.")
                    }
                }
                .padding(.bottom, 40)
            }
        }
        .task(load)
        .onDisappear(perform: saveURL)
    }

    private func load() async {
        guard let t = session.token else { return }
        await Todo.moveToAccount(token: t)
        do {
            let now = try await API.openTodo(token: t)
            url = now.url
            sentURL = now.url
            saved = now.has_token
        } catch {
            note = error.localizedDescription
        }
    }

    private func field<C: View>(_ label: String, @ViewBuilder _ content: () -> C) -> some View {
        VStack(alignment: .leading, spacing: 3) {
            Text(label).font(.system(size: 12.5, weight: .semibold)).foregroundStyle(pal.muted)
            content().font(.system(size: 16.5)).foregroundStyle(pal.ink)
        }
        .padding(.horizontal, 18).padding(.vertical, 11)
    }

    private func saveURL() {
        let u = url.trimmingCharacters(in: .whitespaces).trimmingCharacters(in: CharacterSet(charactersIn: "/"))
        url = u.isEmpty || u.contains("://") ? u : "https://" + u
        // Not before the account's address is read, and only when it changed.
        guard let before = sentURL, url != before, let t = session.token else { return }
        sentURL = url
        let u2 = url
        Task {
            do { saved = try await API.setOpenTodo(token: t, url: u2, todoToken: nil) } catch { note = error.localizedDescription }
        }
    }

    private func saveToken() {
        let u = url.trimmingCharacters(in: .whitespaces).trimmingCharacters(in: CharacterSet(charactersIn: "/"))
        url = u.isEmpty || u.contains("://") ? u : "https://" + u
        let tok = token.trimmingCharacters(in: .whitespacesAndNewlines)
        guard let t = session.token, !tok.isEmpty else { return }
        let u2 = url
        Task {
            do {
                try await API.setOpenTodo(token: t, url: u2, todoToken: tok)
                sentURL = u2
                token = ""
                saved = true
                note = "OpenTodo token saved in your Lofimail account"
            } catch {
                note = "Token not saved: \(error.localizedDescription)"
            }
        }
    }
}

struct AppearancePage: View {
    @Environment(Appearance.self) private var look
    @Environment(\.pal) private var pal
    @Environment(\.colorScheme) private var scheme

    var body: some View {
        Page(title: "Appearance") {
            ScrollView {
                VStack(spacing: 0) {
                    SectionHead(text: "Mode")
                    HStack(spacing: 0) {
                        seg(.auto, "Automatic", "circle.lefthalf.filled")
                        seg(.light, "Light", "sun.max")
                        seg(.dark, "Dark", "moon")
                    }
                    .padding(4).background(pal.soft, in: RoundedRectangle(cornerRadius: 16)).padding(.horizontal, 12)
                    Note(text: look.mode == .auto ? "Follows your iPhone: light by day, dark at night." : look.mode == .light ? "Always light, whatever your iPhone does." : "Always dark, whatever your iPhone does.")
                    if look.mode != .dark {
                        SectionHead(text: look.mode == .auto ? "When light" : "Light theme")
                        HStack(spacing: 12) {
                            ForEach(Appearance.lights, id: \.0) { n, hex in theme(n, hex, dark: false, on: look.light == n) { look.light = n } }
                        }
                        .padding(.horizontal, 12)
                    }
                    if look.mode != .light {
                        SectionHead(text: look.mode == .auto ? "When dark" : "Dark theme")
                        HStack(spacing: 12) {
                            ForEach(Appearance.darks, id: \.0) { n, hex in theme(n, hex, dark: true, on: look.dark == n) { look.dark = n } }
                            Color.clear.frame(maxWidth: .infinity, maxHeight: 1)
                        }
                        .padding(.horizontal, 12)
                    }
                }
                .padding(.bottom, 40)
            }
        }
    }

    private func seg(_ m: AppearanceMode, _ label: String, _ icon: String) -> some View {
        Button { withAnimation(.snappy) { look.mode = m } } label: {
            HStack(spacing: 6) { Image(systemName: icon).font(.system(size: 14)); Text(label) }
                .font(.system(size: 15, weight: .semibold))
                .foregroundStyle(look.mode == m ? pal.ink : pal.muted)
                .frame(maxWidth: .infinity, minHeight: 40)
                .background(look.mode == m ? pal.card : .clear, in: RoundedRectangle(cornerRadius: 12))
                .shadow(color: .black.opacity(look.mode == m ? 0.12 : 0), radius: 2, y: 1)
        }
        .buttonStyle(.plain)
    }

    private func theme(_ name: String, _ hex: UInt32, dark: Bool, on: Bool, pick: @escaping () -> Void) -> some View {
        let card = dark ? Color(hex: 0x1C1C1F) : .white, line = dark ? Color(hex: 0x3A3A40) : Color(hex: 0xE8E7E3), ink = dark ? Color(hex: 0xF2F2F4) : Color(hex: 0x1D1D1F)
        return Button(action: { withAnimation(.snappy) { pick() } }) {
            VStack(spacing: 8) {
                VStack(alignment: .leading, spacing: 6) {
                    Capsule().fill(ink.opacity(0.85)).frame(width: 34, height: 9)
                    VStack(alignment: .leading, spacing: 6) {
                        Capsule().fill(ink.opacity(0.7)).frame(width: 56, height: 8)
                        Capsule().fill(line).frame(width: 44, height: 8)
                        Capsule().fill(line).frame(width: 50, height: 8)
                    }
                    .padding(8).frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
                    .background(card, in: RoundedRectangle(cornerRadius: 9))
                }
                .padding(.horizontal, 8).padding(.vertical, 10)
                .frame(height: 96)
                .background(Color(hex: hex), in: RoundedRectangle(cornerRadius: 14))
                Text(name).font(.system(size: 13.5, weight: .medium)).foregroundStyle(pal.ink)
            }
            .padding(8)
            .background(pal.card, in: RoundedRectangle(cornerRadius: 20))
            .overlay(RoundedRectangle(cornerRadius: 20).stroke(on ? pal.ink : .clear, lineWidth: 2))
            .cardShadow(pal)
        }
        .buttonStyle(.plain)
        .frame(maxWidth: .infinity)
    }
}

/// Add a mailbox: the address and its password. The server tries them, then fetches the mail.
struct AddMailboxPage: View {
    @Environment(Session.self) private var session
    @Environment(Store.self) private var store
    @Environment(\.pal) private var pal
    @Environment(\.dismiss) private var dismiss
    @State private var email = ""
    @State private var password = ""
    @State private var host = ""
    @State private var port = "993"
    @State private var username = ""
    @State private var server = false
    @State private var busy = false
    @State private var error: String?

    /// Some providers want an app password, not the account's own.
    private var hint: String? {
        let d = email.lowercased().split(separator: "@").last.map(String.init) ?? ""
        if ["gmail.com", "googlemail.com"].contains(d) { return "Gmail needs an app password: myaccount.google.com → Security → App passwords." }
        if ["icloud.com", "me.com", "mac.com"].contains(d) { return "iCloud needs an app password: account.apple.com → Sign-In and Security → App-Specific Passwords." }
        if ["yahoo.com", "yahoo.fr"].contains(d) { return "Yahoo needs an app password: Account Security → Generate app password." }
        return nil
    }

    var body: some View {
        Page(title: "Add Mailbox") {
            ScrollView {
                VStack(spacing: 0) {
                    SectionHead(text: "Your mailbox")
                    Group2 {
                        field("Email") {
                            TextField("you@example.com", text: $email)
                                .keyboardType(.emailAddress).textContentType(.emailAddress)
                                .textInputAutocapitalization(.never).autocorrectionDisabled()
                        }
                        Hairline(inset: 18)
                        field("Password") { SecureField("The mailbox's password", text: $password) }
                    }
                    if let hint { Note(text: hint) }

                    Button { withAnimation(.snappy) { server.toggle() } } label: {
                        HStack {
                            Text("Server settings").font(.system(size: 13, weight: .semibold))
                            Image(systemName: "chevron.down").font(.system(size: 11, weight: .bold)).rotationEffect(.degrees(server ? 180 : 0))
                            Spacer()
                        }
                        .foregroundStyle(pal.muted).padding(.horizontal, 26).padding(.top, 22).padding(.bottom, 9)
                    }
                    if server {
                        Group2 {
                            field("IMAP server") {
                                TextField("Found from the address", text: $host)
                                    .keyboardType(.URL).textInputAutocapitalization(.never).autocorrectionDisabled()
                            }
                            Hairline(inset: 18)
                            field("Port") { TextField("993", text: $port).keyboardType(.numberPad) }
                            Hairline(inset: 18)
                            field("Username") {
                                TextField("Same as the email", text: $username)
                                    .textInputAutocapitalization(.never).autocorrectionDisabled()
                            }
                        }
                    }

                    if let error {
                        Label(error, systemImage: "exclamationmark.circle.fill").font(.callout).foregroundStyle(pal.red)
                            .frame(maxWidth: .infinity, alignment: .leading).padding(.horizontal, 26).padding(.top, 14)
                    }

                    PillButton(title: busy ? "Checking…" : "Add Mailbox", height: 52, action: add)
                        .disabled(busy || !email.contains("@") || password.isEmpty)
                        .opacity(email.contains("@") && !password.isEmpty ? 1 : 0.4)
                        .padding(.horizontal, 12).padding(.top, 24)
                    Note(text: "The Lofimail server keeps the password encrypted and fetches this mailbox every few minutes (Settings → Sync). Your other devices get it too.")
                }
                .padding(.bottom, 40)
            }
            .scrollDismissesKeyboard(.interactively)
        }
    }

    private func field<C: View>(_ label: String, @ViewBuilder _ content: () -> C) -> some View {
        VStack(alignment: .leading, spacing: 3) {
            Text(label).font(.system(size: 12.5, weight: .semibold)).foregroundStyle(pal.muted)
            content().font(.system(size: 16.5)).foregroundStyle(pal.ink)
        }
        .padding(.horizontal, 18).padding(.vertical, 11)
    }

    private func add() {
        guard let token = session.token else { return }
        busy = true
        error = nil
        Task {
            do {
                try await API.addMailbox(token: token, email: email.trimmingCharacters(in: .whitespaces), password: password,
                                         host: host.trimmingCharacters(in: .whitespaces), port: Int(port) ?? 993,
                                         username: username.trimmingCharacters(in: .whitespaces))
                try? await store.load(token: token)
                store.toast = Toast(text: "Mailbox added. Your mail arrives in a few minutes.")
                dismiss()
            } catch {
                self.error = error.localizedDescription
                if error.localizedDescription.contains("IMAP server") { withAnimation { server = true } }
            }
            busy = false
        }
    }
}
