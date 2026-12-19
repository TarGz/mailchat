import SwiftUI

/// Home: the four tabs of the Mac (Today, People, Orders, Others) and Starred.
struct InboxView: View {
    @Environment(Session.self) private var session
    @Environment(Store.self) private var store
    @Environment(Router.self) private var router
    @Environment(\.pal) private var pal
    /// Regular width (an iPad): the Mac's layout instead of the iPhone's.
    @Environment(\.horizontalSizeClass) private var size
    @State private var tab: Tab = .today
    @State private var fold = false
    @State private var picking = false
    @State private var unreadOnly = false
    @State private var toolsOpen = false

    private static let tabs: [(Tab, String, String)] = [(.today, "Today", "clock"), (.people, "People", "person"), (.orders, "Orders", "bag"), (.others, "Others", "doc"), (.starred, "Starred", "star")]

    var body: some View {
        @Bindable var router = router
        NavigationStack(path: $router.path) {
            ZStack(alignment: .bottom) {
                pal.paper.ignoresSafeArea()
                if size == .regular {
                    WideHome(tab: $tab, fold: $fold, picking: $picking, reload: reload)
                } else {
                    VStack(spacing: 14) {
                        header
                        card
                    }
                    tabBar.padding(.horizontal, 16)
                    if toolsOpen { toolsMenu }
                }
            }
            .toolbar(.hidden, for: .navigationBar)
            .navigationDestination(for: Route.self) { r in destination(r) }
        }
        .task { await reload() }
        // A folder chosen in the mailbox menu: its mail.
        .task(id: "\(store.folder) \(store.only ?? 0)") {
            if let t = session.token { await store.loadFolder(token: t) }
        }
        .sheet(isPresented: $picking) {
            WideMailboxMenu(tab: $tab, sheet: true, close: { picking = false })
                .presentationDetents([.height(CGFloat(380 + 54 * store.mailboxes.count))])
                .presentationDragIndicator(.visible)
                .presentationCornerRadius(28)
                .presentationBackground(pal.card)
        }
    }

    @ViewBuilder private func destination(_ r: Route) -> some View {
        switch r {
        case let .reader(ids, id): ReaderView(ids: ids, start: id)
        case .search: SearchView()
        case .settings: SettingsView()
        case .account: AccountPage()
        case .mailboxes: MailboxesPage()
        case .addMailbox: AddMailboxPage()
        case .signatures: SignaturesPage()
        case let .signature(email): SignatureEditor(email: email)
        case .appearance: AppearancePage()
        case .sync: SyncPage()
        case .todo: TodoPage()
        case .notifications: NotificationsPage()
        case .blocked: BlockedPage()
        case let .person(addr): PersonPage(addr: addr)
        }
    }

    /// What the title says: a folder, Starred, one mailbox, or All Inboxes.
    private var title: String {
        if store.folder != "inbox" { return store.folder.capitalized }
        if tab == .starred { return "Starred" }
        return store.only.flatMap { id in store.mailboxes.first { $0.id == id }?.email.split(separator: "@").first.map(String.init) } ?? "All Inboxes"
    }

    /// The title opens the mailbox menu; below it, how much is unread and when the server last
    /// fetched. Search, the list tools ("…") and Compose on the right.
    private var header: some View {
        HStack(alignment: .center, spacing: 10) {
            VStack(alignment: .leading, spacing: 0) {
                Button { picking = true } label: {
                    HStack(spacing: 8) {
                        Text(title).font(.system(size: 28, weight: .bold)).foregroundStyle(pal.ink).lineLimit(1).minimumScaleFactor(0.7)
                        Image(systemName: "chevron.down").font(.system(size: 10, weight: .bold)).foregroundStyle(pal.ink)
                            .frame(width: 24, height: 24).background(pal.faint, in: Circle())
                    }
                }
                .buttonStyle(.plain)
                Text(subtitle).font(.system(size: 13)).foregroundStyle(pal.muted).lineLimit(1)
            }
            Spacer(minLength: 4)
            RoundButton(icon: "magnifyingglass") { router.path.append(Route.search) }
                .accessibilityLabel("Search")
            RoundButton(icon: "ellipsis") { withAnimation(.snappy(duration: 0.2)) { toolsOpen = true } }
                .accessibilityLabel("List tools")
            RoundButton(icon: "square.and.pencil", dark: true) { router.draft = Draft(mailbox: store.only ?? store.mailboxes.first?.id) }
                .accessibilityLabel("Compose")
        }
        .frame(height: 48)
        .padding(.horizontal, 16).padding(.top, 8)
    }

    private var subtitle: String {
        let n = store.list(tab).filter(\.unread).count
        var parts = [n == 0 ? "No unread" : "\(n) unread"]
        if let at = store.mailboxes.compactMap(\.last_sync).max() {
            parts.append("Synced " + Date(timeIntervalSince1970: TimeInterval(at)).formatted(date: .omitted, time: .shortened))
        }
        return parts.joined(separator: " · ")
    }

    /// The list tools: a white card under the "…", which turns dark while it is open.
    private var toolsMenu: some View {
        let close = { withAnimation(.snappy(duration: 0.2)) { toolsOpen = false } }
        return ZStack(alignment: .topTrailing) {
            pal.dim.ignoresSafeArea().onTapGesture(perform: close)
            VStack(alignment: .trailing, spacing: 10) {
                RoundButton(icon: "ellipsis", dark: true, action: close)
                    .padding(.trailing, 54)
                CardMenu(items: [
                    MenuItem(icon: "envelope", title: "Unread only", toggle: Binding(get: { unreadOnly }, set: { v in withAnimation(.snappy) { unreadOnly = v } })),
                    .line,
                    MenuItem(icon: "checkmark", title: "Mark all as read") {
                        let n = store.list(tab).filter(\.unread).count
                        withAnimation { store.markAllRead(store.list(tab), token: session.token); fold = false }
                        if n == 0 { store.toast = Toast(text: "Everything is already read") }
                    },
                    MenuItem(icon: "archivebox", title: "Archive all read mail") {
                        store.archiveAll(store.list(tab).filter { !$0.unread }, token: session.token)
                    },
                    MenuItem(icon: "arrow.clockwise", title: "Refresh now") {
                        Task {
                            if let t = session.token { try? await API.syncNow(token: t) }
                            await reload()
                        }
                    },
                ], width: 272, close: close)
            }
            .padding(.horizontal, 16).padding(.top, 10)
            .transition(.opacity)
        }
    }

    /// Unread mail in one white card; read mail folded in a second card under "Already read".
    /// A folder (Sent, Archive…): all its mail in one card, newest first.
    private var card: some View {
        let list = store.list(tab)
        let inFolder = store.folder != "inbox"
        let unread = inFolder ? list.filter { !unreadOnly || $0.unread } : list.filter(\.unread)
        let read = inFolder || unreadOnly ? [] : list.filter { !$0.unread }
        let showRead = fold || unread.isEmpty
        return List {
            if store.mailboxes.isEmpty && !store.loading && store.error == nil {
                VStack(spacing: 0) {
                    EmptyState(icon: "tray.and.arrow.down", title: "Add your first mailbox", text: "Lofimail reads your mail from it every few minutes.")
                    PillButton(title: "Add a Mailbox", icon: "plus", height: 52) { router.path.append(Route.addMailbox) }
                        .padding(.horizontal, 40)
                }
                .wideRow().listRowBackground(Color.clear)
            } else if unread.isEmpty && read.isEmpty && inFolder {
                EmptyState(icon: "tray", title: store.loading ? "Loading…" : (store.error != nil ? "Couldn't load your mail" : "Nothing in \(title)"),
                           text: store.error ?? "")
                    .wideRow().listRowBackground(Color.clear)
            } else if unread.isEmpty && read.isEmpty {
                EmptyState(icon: tab == .starred ? "star" : "checkmark",
                           title: store.loading ? "Loading…" : (store.error != nil ? "Couldn't load your mail" : (tab == .starred ? "No starred mail" : "All done")),
                           text: store.error ?? (tab == .starred ? "Star a mail to keep it here." : "Nothing left here."))
                    .wideRow().listRowBackground(Color.clear)
            }
            ForEach(Array(unread.enumerated()), id: \.element.id) { k, m in
                row(m, list, first: k == 0, last: k == unread.count - 1)
            }
            if !read.isEmpty {
                if !unread.isEmpty { Color.clear.frame(height: 14).wideRow().listRowBackground(Color.clear) }
                Button { withAnimation(.snappy) { fold.toggle() } } label: {
                    HStack(spacing: 10) {
                        Image(systemName: "checkmark").font(.system(size: 14, weight: .semibold)).foregroundStyle(pal.green).frame(width: 18)
                        Text("Already read").font(.system(size: 15.5, weight: .semibold)).foregroundStyle(pal.ink)
                        Text("\(read[0].who)\(read.count > 1 ? " and others" : "") · \(read.count)")
                            .font(.system(size: 14)).foregroundStyle(pal.muted).lineLimit(1)
                        Spacer()
                        Image(systemName: "chevron.down").font(.system(size: 12, weight: .semibold)).foregroundStyle(pal.muted)
                            .frame(width: 16).rotationEffect(.degrees(showRead ? 180 : 0))
                    }
                    .padding(.horizontal, 16).frame(height: 50).contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                .wideRow()
                .listRowBackground(ListCard(first: true, last: !showRead))
                if showRead {
                    ForEach(Array(read.enumerated()), id: \.element.id) { k, m in
                        row(m, list, first: false, last: k == read.count - 1)
                    }
                }
            }
        }
        .listStyle(.plain)
        .scrollContentBackground(.hidden)
        .contentMargins(.horizontal, 16, for: .scrollContent)
        .contentMargins(.bottom, 100, for: .scrollContent)
        .environment(\.defaultMinListRowHeight, 0)
        .refreshable { await reload() }
    }

    private func row(_ m: Mail, _ list: [Mail], first: Bool, last: Bool) -> some View {
        MailRow(m: m)
            .padding(.top, first ? 4 : 0).padding(.bottom, last ? 4 : 0)
            .wideRow()
            .listRowBackground(ListCard(first: first, last: last))
            .onTapGesture { router.open(m, in: list, store: store, token: session.token) }
            .modifier(MailSwipes(m: m))
    }

    /// The five tabs in one white bar: the chosen one is a dark pill with its name and unread count.
    private var tabBar: some View {
        HStack(spacing: 0) {
            ForEach(Self.tabs, id: \.0) { t, label, icon in
                // In a folder no tab is chosen; a tab goes back to the Inbox.
                let on = tab == t && store.folder == "inbox"
                let n = t == .starred ? 0 : store.inbox(t).filter(\.unread).count
                Button { withAnimation(.snappy) { tab = t; fold = false; store.folder = "inbox" } } label: {
                    HStack(spacing: 6) {
                        Image(systemName: on && t == .starred ? "star.fill" : icon).font(.system(size: on ? 16 : 18, weight: .medium))
                        if on {
                            Text(label).font(.system(size: 14.5, weight: .semibold))
                            if n > 0 {
                                Text("\(n)").font(.system(size: 11.5, weight: .semibold)).monospacedDigit()
                                    .foregroundStyle(pal.pill)
                                    .padding(.horizontal, 6).frame(minWidth: 20, minHeight: 16)
                                    .background(pal.pillInk, in: Capsule())
                            }
                        }
                    }
                    .foregroundStyle(on ? pal.pillInk : pal.ink)
                    .padding(.horizontal, on ? 14 : 0)
                    .frame(minWidth: 52, minHeight: 48)
                    .background(on ? pal.pill : .clear, in: Capsule())
                    .contentShape(Capsule())
                }
                .buttonStyle(.plain)
                .accessibilityLabel(label)
                if t != .starred { Spacer(minLength: 0) }
            }
        }
        .padding(.horizontal, 6)
        .frame(height: 60)
        .background(pal.card, in: Capsule())
        .cardShadow(pal)
    }

    private func reload() async {
        guard let token = session.token else { return }
        do {
            try await store.load(token: token)
        } catch {
            if (error as? API.Failure)?.status == 401 { session.forget() } else { store.error = error.localizedDescription }
        }
    }
}
