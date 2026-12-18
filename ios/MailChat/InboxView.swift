import SwiftUI

/// Home: the four tabs of the Mac (Today, People, Orders, Others) and Starred.
struct InboxView: View {
    @Environment(Session.self) private var session
    @Environment(Store.self) private var store
    @Environment(Router.self) private var router
    @Environment(\.pal) private var pal
    /// Regular width (an iPad): the Mac's layout instead of the iPhone's.
    @Environment(\.horizontalSizeClass) private var size
    @State private var tab: Tab = .people
    @State private var fold = false
    @State private var picking = false
    @State private var moreOpen = false

    private static let tabs: [(Tab, String, String)] = [(.today, "Today", "clock"), (.people, "People", "bookmark.fill"), (.orders, "Orders", "creditcard"), (.others, "Others", "doc.text")]

    var body: some View {
        @Bindable var router = router
        NavigationStack(path: $router.path) {
            ZStack(alignment: .bottom) {
                pal.paper.ignoresSafeArea()
                if size == .regular {
                    WideHome(tab: $tab, fold: $fold, picking: $picking, reload: reload)
                } else {
                VStack(spacing: 14) {
                    HStack(spacing: 12) {
                        RoundButton(icon: "gearshape") { router.path.append(Route.settings) }
                        RoundButton(icon: "magnifyingglass") { router.path.append(Route.search) }
                        Spacer()
                        RoundButton(icon: "square.and.pencil", dark: true, size: 54) { router.draft = Draft(mailbox: store.only ?? store.mailboxes.first?.id) }
                    }
                    .padding(.horizontal, 16)
                    card
                }
                tabBar.padding(.horizontal, 12).padding(.bottom, 4)
                }
            }
            .toolbar(.hidden, for: .navigationBar)
            .navigationDestination(for: Route.self) { r in destination(r) }
        }
        .task { await reload() }
        .sheet(isPresented: $picking) { MailboxPicker().presentationDetents([.height(CGFloat(190 + 64 * store.mailboxes.count))]) }
        .confirmationDialog("", isPresented: $moreOpen) {
            Button("Archive All Read Mail") {
                store.list(tab).filter { !$0.unread }.forEach { store.archive($0, token: session.token) }
            }
            Button("Refresh Now") {
                Task {
                    if let t = session.token { try? await API.syncNow(token: t) }
                    await reload()
                }
            }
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
        }
    }

    private var title: String { tab == .starred ? "Starred" : Self.tabs.first { $0.0 == tab }?.1 ?? "" }

    private var card: some View {
        let list = store.list(tab)
        let unread = list.filter(\.unread), read = list.filter { !$0.unread }
        let showRead = fold || unread.isEmpty
        return VStack(spacing: 0) {
            HStack {
                Text(title).font(.system(size: 28, weight: .bold)).foregroundStyle(pal.ink)
                Spacer()
                Button { picking = true } label: {
                    HStack(spacing: 5) {
                        if let only = store.only { RoundedRectangle(cornerRadius: 3).fill(store.color(only)).frame(width: 9, height: 9) }
                        Text(store.only.flatMap { id in store.mailboxes.first { $0.id == id }?.email.split(separator: "@").last.map(String.init) } ?? "All Inboxes")
                        Image(systemName: "chevron.down").font(.system(size: 11, weight: .semibold))
                    }
                    .font(.system(size: 15)).foregroundStyle(pal.muted)
                }
            }
            .padding(.horizontal, 22).padding(.top, 22).padding(.bottom, 6)

            List {
                if store.mailboxes.isEmpty && !store.loading && store.error == nil {
                    VStack(spacing: 0) {
                        EmptyState(icon: "tray.and.arrow.down", title: "Add your first mailbox", text: "Lofimail reads your mail from it every few minutes.")
                        PillButton(title: "Add a Mailbox", icon: "plus", height: 52) { router.path.append(Route.addMailbox) }
                            .padding(.horizontal, 40)
                    }
                    .plainRow(pal)
                } else if list.isEmpty {
                    EmptyState(icon: tab == .starred ? "star" : "checkmark",
                               title: store.loading ? "Loading…" : (store.error != nil ? "Couldn't load your mail" : (tab == .starred ? "No starred mail" : "All done")),
                               text: store.error ?? (tab == .starred ? "Star a mail to keep it here." : "Nothing left here."))
                        .plainRow(pal)
                }
                ForEach(unread) { m in row(m, list) }
                if !read.isEmpty {
                    Button { withAnimation(.snappy) { fold.toggle() } } label: {
                        HStack(spacing: 10) {
                            Text("Read · \(read.count)")
                            Image(systemName: "chevron.down").rotationEffect(.degrees(showRead ? 180 : 0)).font(.system(size: 11, weight: .bold))
                            Rectangle().fill(pal.faint).frame(height: 1)
                        }
                        .font(.system(size: 13, weight: .semibold)).foregroundStyle(pal.muted)
                        .padding(.horizontal, 26).padding(.top, 14).padding(.bottom, 8)
                    }
                    .plainRow(pal)
                    if showRead { ForEach(read) { m in row(m, list) } }
                }
                if !unread.isEmpty {
                    HStack(spacing: 10) {
                        Button { moreOpen = true } label: {
                            Image(systemName: "ellipsis").font(.system(size: 18, weight: .semibold)).foregroundStyle(pal.ink)
                                .frame(width: 70, height: 48).overlay(RoundedRectangle(cornerRadius: 16).stroke(pal.faint))
                        }
                        Button { withAnimation { store.markAllRead(tab, token: session.token); fold = true } } label: {
                            Text("Mark all as read").font(.system(size: 16, weight: .semibold)).foregroundStyle(pal.pillInk)
                                .frame(maxWidth: .infinity, minHeight: 48).background(pal.pill, in: RoundedRectangle(cornerRadius: 16))
                        }
                    }
                    .buttonStyle(Press())
                    .padding(.horizontal, 20).padding(.top, 14).padding(.bottom, 4)
                    .plainRow(pal)
                }
            }
            .listStyle(.plain)
            .scrollContentBackground(.hidden)
            .contentMargins(.bottom, 110, for: .scrollContent)
            .refreshable { await reload() }
        }
        .background(pal.card)
        .clipShape(UnevenRoundedRectangle(topLeadingRadius: 30, topTrailingRadius: 30))
        .cardShadow(pal)
        .padding(.horizontal, 12)
        .ignoresSafeArea(edges: .bottom)
    }

    private func row(_ m: Mail, _ list: [Mail]) -> some View {
        MailRow(m: m)
            .plainRow(pal)
            .onTapGesture { router.open(m, in: list) }
            .modifier(MailSwipes(m: m))
    }

    private var tabBar: some View {
        HStack(spacing: 10) {
            HStack {
                ForEach(Self.tabs, id: \.0) { t, label, icon in
                    let on = tab == t
                    Button { withAnimation(.snappy) { tab = t; fold = false } } label: {
                        HStack(spacing: 7) {
                            Image(systemName: icon).font(.system(size: 18, weight: .medium))
                            if on { Text(label).font(.system(size: 15, weight: .semibold)) }
                        }
                        .foregroundStyle(on ? pal.pillInk : pal.ink)
                        .padding(.horizontal, on ? 16 : 0)
                        .frame(minWidth: 50, minHeight: 50)
                        .background(on ? pal.pill : .clear, in: Capsule())
                        .overlay(alignment: .topTrailing) {
                            if !on && store.hasUnread(t) {
                                Circle().fill(pal.rust).frame(width: 8, height: 8).overlay(Circle().stroke(pal.card, lineWidth: 2)).offset(x: -10, y: 9)
                            }
                        }
                    }
                    .accessibilityLabel(label)
                    if t != .others { Spacer(minLength: 0) }
                }
            }
            .padding(.horizontal, 6)
            .frame(height: 62)
            .background(.regularMaterial, in: Capsule())
            .background(pal.card.opacity(0.6), in: Capsule())
            .cardShadow(pal)
            RoundButton(icon: tab == .starred ? "star.fill" : "star", dark: tab == .starred, size: 62) { withAnimation(.snappy) { tab = .starred } }
                .accessibilityLabel("Starred")
        }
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

extension View {
    /// A list row with no inset, no separator, on the card.
    func plainRow(_ pal: Palette) -> some View {
        listRowInsets(EdgeInsets()).listRowSeparator(.hidden).listRowBackground(pal.card)
    }
}

/// "All Inboxes" or one mailbox.
struct MailboxPicker: View {
    @Environment(Store.self) private var store
    @Environment(\.pal) private var pal
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            Text("Show mail from").font(.system(size: 13, weight: .semibold)).foregroundStyle(pal.muted).padding(.horizontal, 30).padding(.top, 24)
            Group2 {
                option(nil, "All Inboxes", "\(store.mailboxes.count) mailboxes")
                ForEach(store.mailboxes) { b in
                    Hairline(inset: 18)
                    option(b.id, b.email, b.last_sync.map { "Fetched " + Date(timeIntervalSince1970: TimeInterval($0)).formatted(date: .omitted, time: .shortened) } ?? "First fetch on its way")
                }
            }
            Spacer()
        }
        .background(pal.paper)
    }

    private func option(_ id: Int64?, _ title: String, _ detail: String) -> some View {
        Button { store.only = id; dismiss() } label: {
            HStack(spacing: 14) {
                if let id { RoundedRectangle(cornerRadius: 4).fill(store.color(id)).frame(width: 12, height: 12) } else { Image(systemName: "tray.2").foregroundStyle(pal.ink) }
                VStack(alignment: .leading, spacing: 2) {
                    Text(title).font(.system(size: 16.5)).foregroundStyle(pal.ink)
                    Text(detail).font(.system(size: 13)).foregroundStyle(pal.muted)
                }
                Spacer()
                if store.only == id { Image(systemName: "checkmark").fontWeight(.semibold).foregroundStyle(pal.ink) }
            }
            .padding(.horizontal, 18).padding(.vertical, 13).contentShape(Rectangle())
        }
        .buttonStyle(.plain)
    }
}
