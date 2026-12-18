import SwiftUI

/// Home on iPad, laid out as on the Mac: the mailbox menu, a wide search and Compose on top;
/// the tabs with their unread count, the sync time and one "…" for the list tools below; then
/// one line per mail. Settings are in the mailbox menu, behind the gear.
struct WideHome: View {
    @Environment(Session.self) private var session
    @Environment(Store.self) private var store
    @Environment(Router.self) private var router
    @Environment(\.pal) private var pal
    @Binding var tab: Tab
    @Binding var fold: Bool
    @Binding var picking: Bool
    let reload: () async -> Void
    @State private var unreadOnly = false
    @State private var menuOpen = false

    private static let tabs: [(Tab, String, String)] = [(.today, "Today", "clock"), (.people, "People", "bookmark.fill"), (.orders, "Orders", "creditcard"), (.others, "Others", "doc.text"), (.starred, "Starred", "star")]

    var body: some View {
        GeometryReader { g in
            let narrow = g.size.width < 900
            VStack(spacing: 16) {
                topBar
                HStack(spacing: 10) {
                    tabs(narrow)
                    Spacer(minLength: 0)
                    tools(narrow)
                }
                list(narrow)
            }
            .padding(.horizontal, narrow ? 24 : 40)
            .padding(.top, 12)
        }
    }

    private var topBar: some View {
        HStack(spacing: 12) {
            Button { menuOpen = true } label: {
                HStack(spacing: 8) {
                    if let only = store.only { RoundedRectangle(cornerRadius: 4).fill(store.color(only)).frame(width: 12, height: 12) }
                    Text(store.folder != "inbox" ? store.folder.capitalized : store.only.flatMap { id in store.mailboxes.first { $0.id == id }?.email } ?? "All Inboxes")
                        .font(.system(size: 28, weight: .bold)).lineLimit(1)
                    Image(systemName: "chevron.down").font(.system(size: 12, weight: .bold))
                        .frame(width: 28, height: 28).background(pal.card, in: Circle())
                }
                .foregroundStyle(pal.ink)
            }
            .buttonStyle(.plain)
            .popover(isPresented: $menuOpen, arrowEdge: .top) {
                WideMailboxMenu(tab: $tab, close: { menuOpen = false })
                    .environment(\.pal, pal).environment(store).environment(router).environment(session)
            }
            Button { router.path.append(Route.search) } label: {
                HStack(spacing: 10) {
                    Image(systemName: "magnifyingglass")
                    Text("Search mail")
                    Spacer()
                }
                .font(.system(size: 16)).foregroundStyle(pal.muted)
                .padding(.horizontal, 18).frame(height: 46)
                .background(pal.card, in: Capsule()).cardShadow(pal)
            }
            .buttonStyle(Press())
            Button { router.draft = Draft(mailbox: store.only ?? store.mailboxes.first?.id) } label: {
                Label("Compose", systemImage: "square.and.pencil")
                    .font(.system(size: 15.5, weight: .semibold)).foregroundStyle(pal.pillInk)
                    .padding(.horizontal, 20).frame(height: 46).background(pal.pill, in: Capsule())
            }
            .buttonStyle(Press())
        }
    }

    private func tabs(_ narrow: Bool) -> some View {
        HStack(spacing: 4) {
            ForEach(Self.tabs, id: \.0) { t, label, icon in
                // In a folder no tab is chosen; a tab goes back to the Inbox.
                let on = tab == t && store.folder == "inbox"
                let n = store.inbox(t).filter(\.unread).count
                Button { withAnimation(.snappy) { tab = t; fold = false; store.folder = "inbox" } } label: {
                    HStack(spacing: 7) {
                        Image(systemName: on && t == .starred ? "star.fill" : icon).font(.system(size: 15, weight: .medium))
                        if on || !narrow { Text(label).font(.system(size: 15, weight: .medium)) }
                        if n > 0 && t != .starred {
                            Text("\(n)").font(.system(size: 11.5, weight: .semibold)).monospacedDigit()
                                .foregroundStyle(on ? pal.pill : pal.ink)
                                .padding(.horizontal, 6).frame(minWidth: 20, minHeight: 20)
                                .background(on ? pal.pillInk : pal.faint, in: Capsule())
                        }
                    }
                    .foregroundStyle(on ? pal.pillInk : pal.ink)
                    .padding(.horizontal, 14).frame(height: 40)
                    .background(on ? pal.pill : .clear, in: Capsule())
                }
                .buttonStyle(.plain)
                .accessibilityLabel(label)
            }
        }
        .padding(4)
        .background(pal.card, in: Capsule()).cardShadow(pal)
    }

    /// The sync time, then one "…" with the list tools.
    private func tools(_ narrow: Bool) -> some View {
        HStack(spacing: 10) {
            if let at = store.mailboxes.compactMap(\.last_sync).max() {
                HStack(spacing: 6) {
                    Circle().fill(pal.green).frame(width: 7, height: 7)
                    Text("Synced " + Date(timeIntervalSince1970: TimeInterval(at)).formatted(date: .omitted, time: .shortened))
                }
                .font(.system(size: 13)).foregroundStyle(pal.muted)
            }
            Menu {
                Toggle(isOn: Binding(get: { unreadOnly }, set: { v in withAnimation(.snappy) { unreadOnly = v } })) {
                    Label("Unread Only", systemImage: "envelope.badge")
                }
                Divider()
                Button {
                    let n = store.list(tab).filter(\.unread).count
                    withAnimation { store.markAllRead(store.list(tab), token: session.token) }
                    store.toast = Toast(text: n == 0 ? "Everything is already read" : "\(n) marked as read")
                } label: { Label("Mark All as Read", systemImage: "checkmark.circle") }
                Button {
                    store.list(tab).filter { !$0.unread }.forEach { store.archive($0, token: session.token) }
                } label: { Label("Archive All Read Mail", systemImage: "archivebox") }
                Button {
                    Task {
                        if let t = session.token { try? await API.syncNow(token: t) }
                        await reload()
                    }
                } label: { Label("Refresh Now", systemImage: "arrow.clockwise") }
            } label: {
                Image(systemName: "ellipsis").font(.system(size: 17, weight: .semibold)).foregroundStyle(pal.ink)
                    .frame(width: 44, height: 44).background(pal.card, in: Circle()).cardShadow(pal)
            }
            .accessibilityLabel("List tools")
        }
    }

    private func list(_ narrow: Bool) -> some View {
        let all = store.list(tab)
        // A folder (Sent, Archive…): all its mail in one card, newest first.
        let inFolder = store.folder != "inbox"
        let unread = inFolder ? all.filter { !unreadOnly || $0.unread } : all.filter(\.unread)
        let read = inFolder || unreadOnly ? [] : all.filter { !$0.unread }
        let openRead = fold || unread.isEmpty
        return List {
            if store.mailboxes.isEmpty && !store.loading && store.error == nil {
                VStack(spacing: 0) {
                    EmptyState(icon: "tray.and.arrow.down", title: "Add your first mailbox", text: "Lofimail reads your mail from it every few minutes.")
                    PillButton(title: "Add a Mailbox", icon: "plus", height: 52) { router.path.append(Route.addMailbox) }
                        .frame(maxWidth: 360)
                }
                .frame(maxWidth: .infinity)
                .wideRow().listRowBackground(Color.clear)
            } else if unread.isEmpty && read.isEmpty && inFolder {
                EmptyState(icon: "tray", title: store.loading ? "Loading…" : (store.error != nil ? "Couldn't load your mail" : "Nothing in \(store.folder.capitalized)"),
                           text: store.error ?? "")
                    .frame(maxWidth: .infinity)
                    .wideRow().listRowBackground(Color.clear)
            } else if unread.isEmpty && read.isEmpty {
                EmptyState(icon: tab == .starred ? "star" : "checkmark",
                           title: store.loading ? "Loading…" : (store.error != nil ? "Couldn't load your mail" : (tab == .starred ? "No starred mail" : "All done")),
                           text: store.error ?? (tab == .starred ? "Star a mail to keep it here." : "Nothing left here."))
                    .frame(maxWidth: .infinity)
                    .wideRow().listRowBackground(Color.clear)
            }
            ForEach(Array(unread.enumerated()), id: \.element.id) { k, m in
                row(m, all, narrow, first: k == 0, last: k == unread.count - 1)
            }
            if !read.isEmpty {
                if !unread.isEmpty { Color.clear.frame(height: 14).wideRow().listRowBackground(Color.clear) }
                Button { withAnimation(.snappy) { fold.toggle() } } label: {
                    HStack(spacing: 12) {
                        Image(systemName: "checkmark.circle.fill").font(.system(size: 15)).foregroundStyle(pal.green)
                        Text("Already read").fontWeight(.semibold).foregroundStyle(pal.ink)
                        Text("\(read[0].who)\(read.count > 1 ? " and others" : "") · \(read.count) message\(read.count > 1 ? "s" : "")")
                            .foregroundStyle(pal.muted).lineLimit(1)
                        Spacer()
                        Image(systemName: "chevron.down").font(.system(size: 11, weight: .bold)).foregroundStyle(pal.ink)
                            .frame(width: 26, height: 26).background(pal.faint, in: Circle())
                            .rotationEffect(.degrees(openRead ? 180 : 0))
                    }
                    .font(.system(size: 14.5)).padding(.horizontal, 18).frame(height: 50).contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                .wideRow()
                .listRowBackground(card(first: true, last: !openRead))
                if openRead {
                    ForEach(Array(read.enumerated()), id: \.element.id) { k, m in
                        row(m, all, narrow, first: false, last: k == read.count - 1)
                    }
                }
            }
        }
        .listStyle(.plain)
        .scrollContentBackground(.hidden)
        .contentMargins(.bottom, 40, for: .scrollContent)
        .environment(\.defaultMinListRowHeight, 0)
        .refreshable { await reload() }
    }

    /// The white list card, as on the Mac: rounded only at its two ends.
    private func card(first: Bool, last: Bool) -> some View {
        let r: CGFloat = 18
        return UnevenRoundedRectangle(topLeadingRadius: first ? r : 0, bottomLeadingRadius: last ? r : 0,
                                      bottomTrailingRadius: last ? r : 0, topTrailingRadius: first ? r : 0)
            .fill(pal.card)
    }

    private func row(_ m: Mail, _ all: [Mail], _ narrow: Bool, first: Bool, last: Bool) -> some View {
        WideRow(m: m, narrow: narrow)
            .wideRow()
            .listRowBackground(card(first: first, last: last))
            .onTapGesture { router.open(m, in: all, store: store, token: session.token) }
            .modifier(MailSwipes(m: m))
    }
}

/// One mail on one line, as on the Mac: unread dot, picture, sender, subject and the start of
/// the text, star, count, time, category.
struct WideRow: View {
    @Environment(\.pal) private var pal
    let m: Mail
    let narrow: Bool

    var body: some View {
        HStack(spacing: 0) {
            Circle().fill(m.unread ? pal.blue : .clear).frame(width: 7, height: 7)
                .frame(width: 22)
            AvatarView(name: m.listName, email: m.listAddr, size: 28)
                .padding(.trailing, 12)
            Text(m.listName)
                .font(.system(size: 14.5, weight: m.unread ? .semibold : .regular))
                .foregroundStyle(m.unread ? pal.ink : pal.muted)
                .lineLimit(1)
                .frame(width: narrow ? 120 : 140, alignment: .leading)
                .padding(.trailing, 12)
            (Text(m.subject.isEmpty ? "(no subject)" : m.subject).font(.system(size: 14.5, weight: m.unread ? .semibold : .regular))
                .foregroundColor(m.unread ? pal.ink : pal.muted)
                + Text(narrow ? "" : "  " + m.preview).font(.system(size: 13.5)).foregroundColor(pal.muted))
                .lineLimit(1)
                .frame(maxWidth: .infinity, alignment: .leading)
            HStack(spacing: 10) {
                if m.starred { Image(systemName: "star.fill").font(.system(size: 12)).foregroundStyle(pal.amber) }
                if m.count > 1 {
                    Text("\(m.count)").font(.system(size: 11.5)).foregroundStyle(pal.muted).monospacedDigit()
                        .padding(.horizontal, 6).frame(minWidth: 18, minHeight: 18).background(pal.faint, in: Capsule())
                }
                Text(m.date.shortLabel).font(.system(size: 13)).foregroundStyle(pal.muted).monospacedDigit()
                if !narrow { chip }
            }
            .padding(.leading, 12)
        }
        .padding(.leading, 6).padding(.trailing, 16)
        .frame(height: 50)
        .contentShape(Rectangle())
    }

    /// The category, as the Mac's small square-cornered chip.
    private var chip: some View {
        let (label, fg, bg): (String, Color, Color) = switch m.category {
        case .people: ("People", pal.rust, pal.rustBg)
        case .orders: ("Orders", pal.green, pal.greenBg)
        case .others: ("Others", pal.blue, pal.blueBg)
        }
        return Text(label).font(.system(size: 11.5, weight: .medium)).foregroundStyle(fg)
            .padding(.horizontal, 8).frame(height: 20)
            .background(bg, in: RoundedRectangle(cornerRadius: 6))
    }
}

extension View {
    /// A row of the iPad list: no inset, no separator.
    func wideRow() -> some View {
        listRowInsets(EdgeInsets()).listRowSeparator(.hidden)
    }
}

/// The mailbox menu (a sheet under the title on iPhone, a popover on iPad), as in the mockup:
/// All Inboxes, Sent, Starred, Drafts, a row of Trash, Archive, Spam and Snoozed, the mailboxes
/// with a dot when they have unread mail, then Add Account and the gear for Settings.
/// The folders set `store.folder`; the home then loads that folder's mail.
struct WideMailboxMenu: View {
    @Environment(Store.self) private var store
    @Environment(Router.self) private var router
    @Environment(\.pal) private var pal
    @Binding var tab: Tab
    /// In a sheet on iPhone: as wide as the screen.
    var sheet = false
    let close: () -> Void

    private static let folders: [(String, String, String)] = [("trash", "Trash", "trash"), ("archive", "Archive", "archivebox"), ("spam", "Spam", "xmark.bin"), ("snoozed", "Snoozed", "clock")]

    var body: some View {
        VStack(alignment: .leading, spacing: 2) {
            let n = store.unreadCount(nil)
            row("tray", "All Inboxes", on: store.only == nil && store.folder == "inbox" && tab != .starred, detail: n > 0 ? "\(n) new" : nil) { pick("inbox", nil) }
            row("paperplane", "Sent", on: store.folder == "sent") { pick("sent", nil) }
            row("star", "Starred", on: tab == .starred && store.folder == "inbox") { store.folder = "inbox"; tab = .starred }
            let drafts = store.draftCount
            row("square.and.pencil", "Drafts", on: store.folder == "drafts", detail: drafts > 0 ? "\(drafts)" : nil) { pick("drafts", nil) }
            HStack(spacing: 0) {
                ForEach(Self.folders, id: \.0) { key, label, icon in
                    Button { pick(key, nil); close() } label: {
                        Image(systemName: icon).font(.system(size: 19)).foregroundStyle(store.folder == key ? pal.ink : pal.sub)
                            .frame(width: 44, height: 44)
                            .background(store.folder == key ? pal.soft : .clear, in: Circle())
                            .frame(maxWidth: .infinity, minHeight: 46)
                            .contentShape(Rectangle())
                    }
                    .buttonStyle(.plain)
                    .accessibilityLabel(label)
                }
            }
            line
            ForEach(store.mailboxes) { b in
                row("envelope", b.email, on: store.only == b.id && store.folder == "inbox", dot: store.unreadCount(b.id) > 0) { pick("inbox", b.id) }
            }
            line
            HStack(spacing: 14) {
                Button { close(); router.path.append(Route.addMailbox) } label: {
                    HStack(spacing: 14) {
                        Image(systemName: "plus").font(.system(size: 15, weight: .medium)).frame(width: 17)
                        Text("Add Account").font(.system(size: 16.5))
                    }
                    .foregroundStyle(pal.muted)
                }
                Spacer()
                Button { close(); router.path.append(Route.settings) } label: {
                    Image(systemName: "gearshape").font(.system(size: 18)).foregroundStyle(pal.muted).frame(width: 40, height: 40)
                }
                .accessibilityLabel("Settings")
            }
            .buttonStyle(.plain)
            .padding(.leading, 20).padding(.trailing, 10).frame(height: 46)
        }
        .padding(.horizontal, 12).padding(.top, sheet ? 27 : 8).padding(.bottom, 8)
        .frame(width: sheet ? nil : 360)
        .frame(maxHeight: sheet ? .infinity : nil, alignment: .top)
        .background(pal.card)
        .presentationCompactAdaptation(.popover)
    }

    private var line: some View {
        Rectangle().fill(pal.faint).frame(height: 1).padding(.vertical, 4)
    }

    /// A folder or a mailbox: back to the mail tabs, Starred left.
    private func pick(_ folder: String, _ mailbox: Int64?) {
        store.folder = folder
        store.only = mailbox
        if tab == .starred { tab = .today }
    }

    private func row(_ icon: String, _ title: String, on: Bool, detail: String? = nil, dot: Bool = false, _ pick: @escaping () -> Void) -> some View {
        Button { pick(); close() } label: {
            HStack(spacing: 12) {
                Image(systemName: icon).font(.system(size: 15)).foregroundStyle(pal.ink)
                    .frame(width: 36, height: 36).background(on ? pal.card : pal.soft, in: Circle())
                Text(title).font(.system(size: 16.5, weight: on ? .semibold : .regular)).foregroundStyle(on ? pal.ink : pal.sub).lineLimit(1)
                if dot { Circle().fill(pal.rust).frame(width: 6, height: 6) }
                Spacer()
                if let detail { Text(detail).font(.system(size: 16.5, weight: .medium)).foregroundStyle(pal.rust) }
            }
            .padding(.leading, 10).padding(.trailing, 14).frame(height: 52)
            .background(on ? pal.soft : .clear, in: RoundedRectangle(cornerRadius: 18))
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
    }
}
