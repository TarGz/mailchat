import SwiftUI

/// Home on iPad, laid out as on the Mac: the mailbox, a wide search, Settings and Compose on
/// top; the tabs with their unread count and the list tools below; then one line per mail.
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
            Button { picking = true } label: {
                HStack(spacing: 8) {
                    if let only = store.only { RoundedRectangle(cornerRadius: 4).fill(store.color(only)).frame(width: 12, height: 12) }
                    Text(store.only.flatMap { id in store.mailboxes.first { $0.id == id }?.email } ?? "All Inboxes")
                        .font(.system(size: 28, weight: .bold)).lineLimit(1)
                    Image(systemName: "chevron.down").font(.system(size: 12, weight: .bold))
                        .frame(width: 28, height: 28).background(pal.card, in: Circle())
                }
                .foregroundStyle(pal.ink)
            }
            .buttonStyle(.plain)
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
            RoundButton(icon: "gearshape", size: 46) { router.path.append(Route.settings) }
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
                let on = tab == t
                let n = store.list(t).filter(\.unread).count
                Button { withAnimation(.snappy) { tab = t; fold = false } } label: {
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

    private func tools(_ narrow: Bool) -> some View {
        HStack(spacing: 2) {
            tool(unreadOnly ? "envelope.badge.fill" : "envelope.badge", on: unreadOnly) { withAnimation(.snappy) { unreadOnly.toggle() } }
                .accessibilityLabel("Show unread mail only")
            tool("checkmark.circle") {
                let n = store.list(tab).filter(\.unread).count
                withAnimation { store.markAllRead(tab, token: session.token) }
                store.toast = Toast(text: n == 0 ? "Everything is already read" : "\(n) marked as read")
            }
            .accessibilityLabel("Mark all as read")
            if !narrow, let at = store.mailboxes.compactMap(\.last_sync).max() {
                HStack(spacing: 6) {
                    Circle().fill(pal.green).frame(width: 7, height: 7)
                    Text("Synced " + Date(timeIntervalSince1970: TimeInterval(at)).formatted(date: .omitted, time: .shortened))
                }
                .font(.system(size: 13)).foregroundStyle(pal.muted).padding(.horizontal, 8)
            }
            tool("arrow.clockwise") { Task { await reload() } }
                .accessibilityLabel("Refresh")
        }
        .padding(.horizontal, 6).padding(.vertical, 3)
        .background(pal.card, in: Capsule()).cardShadow(pal)
    }

    private func tool(_ icon: String, on: Bool = false, _ action: @escaping () -> Void) -> some View {
        Button(action: action) {
            Image(systemName: icon).font(.system(size: 16, weight: .medium)).foregroundStyle(pal.ink)
                .frame(width: 40, height: 40).background(on ? pal.faint : .clear, in: Circle())
        }
        .buttonStyle(Press())
    }

    private func list(_ narrow: Bool) -> some View {
        let all = store.list(tab)
        let unread = all.filter(\.unread), read = unreadOnly ? [] : all.filter { !$0.unread }
        return List {
            if store.mailboxes.isEmpty && !store.loading && store.error == nil {
                VStack(spacing: 0) {
                    EmptyState(icon: "tray.and.arrow.down", title: "Add your first mailbox", text: "MailChat reads your mail from it every 3 minutes.")
                    PillButton(title: "Add a Mailbox", icon: "plus", height: 52) { router.path.append(Route.addMailbox) }
                        .frame(maxWidth: 360)
                }
                .frame(maxWidth: .infinity)
                .wideRow()
            } else if unread.isEmpty && read.isEmpty {
                EmptyState(icon: tab == .starred ? "star" : "checkmark",
                           title: store.loading ? "Loading…" : (store.error != nil ? "Couldn't load your mail" : (tab == .starred ? "No starred mail" : "All done")),
                           text: store.error ?? (tab == .starred ? "Star a mail to keep it here." : "Nothing left here."))
                    .frame(maxWidth: .infinity)
                    .wideRow()
            }
            if !unread.isEmpty {
                Section { ForEach(unread) { m in row(m, all, narrow) } }
            }
            if !read.isEmpty {
                Section {
                    Button { withAnimation(.snappy) { fold.toggle() } } label: {
                        HStack(spacing: 12) {
                            Image(systemName: "checkmark.circle").foregroundStyle(pal.green)
                            Text("Already read").fontWeight(.semibold).foregroundStyle(pal.ink)
                            Text("\(read[0].who)\(read.count > 1 ? " and others" : "") · \(read.count) message\(read.count > 1 ? "s" : "")")
                                .foregroundStyle(pal.muted).lineLimit(1)
                            Spacer()
                            Image(systemName: "chevron.down").font(.system(size: 13, weight: .semibold)).foregroundStyle(pal.muted)
                                .rotationEffect(.degrees(fold || unread.isEmpty ? 180 : 0))
                        }
                        .font(.system(size: 15)).padding(.horizontal, 20).padding(.vertical, 16).contentShape(Rectangle())
                    }
                    .buttonStyle(.plain)
                    .wideRow()
                    if fold || unread.isEmpty { ForEach(read) { m in row(m, all, narrow) } }
                }
            }
        }
        .listStyle(.insetGrouped)
        .scrollContentBackground(.hidden)
        .listSectionSpacing(14)
        .contentMargins(.horizontal, 0, for: .scrollContent)
        .contentMargins(.bottom, 40, for: .scrollContent)
        .environment(\.defaultMinListRowHeight, 0)
        .refreshable { await reload() }
    }

    private func row(_ m: Mail, _ all: [Mail], _ narrow: Bool) -> some View {
        WideRow(m: m, narrow: narrow)
            .wideRow()
            .listRowBackground(pal.card)
            .onTapGesture { router.open(m, in: all) }
            .modifier(MailSwipes(m: m))
    }
}

/// One mail on one line, as on the Mac: account mark, unread dot, picture, sender, subject and
/// the start of the text, time, category.
struct WideRow: View {
    @Environment(\.pal) private var pal
    @Environment(Store.self) private var store
    let m: Mail
    let narrow: Bool

    var body: some View {
        HStack(spacing: 12) {
            Circle().fill(m.unread ? pal.blue : .clear).frame(width: 8, height: 8)
            AvatarView(name: m.who, email: m.fromAddr, size: 36)
            (Text(m.who) + Text(m.count > 1 ? "  \(m.count)" : "").foregroundStyle(pal.muted).fontWeight(.regular))
                .font(.system(size: 15.5, weight: m.unread ? .semibold : .regular))
                .foregroundStyle(m.unread ? pal.ink : pal.ink.opacity(0.75))
                .lineLimit(1)
                .frame(width: narrow ? 130 : 170, alignment: .leading)
            (Text(m.subject.isEmpty ? "(no subject)" : m.subject).font(.system(size: 15.5, weight: m.unread ? .semibold : .regular))
                .foregroundColor(m.unread ? pal.ink : pal.ink.opacity(0.75))
                + Text(narrow ? "" : "   " + m.preview).font(.system(size: 14)).foregroundColor(pal.muted))
                .lineLimit(1)
                .frame(maxWidth: .infinity, alignment: .leading)
            HStack(spacing: 5) {
                if m.starred { Image(systemName: "star.fill").font(.system(size: 11)).foregroundStyle(pal.amber) }
                Text(m.date.shortLabel).monospacedDigit()
            }
            .font(.system(size: 13.5)).foregroundStyle(pal.muted)
            .frame(width: 76, alignment: .trailing)
            if !narrow { CategoryTag(category: m.category).frame(width: 78) }
        }
        .padding(.leading, 14).padding(.trailing, 16)
        .frame(height: 62)
        .overlay(alignment: .leading) {
            RoundedRectangle(cornerRadius: 2).fill(store.color(m.mailboxId)).frame(width: 3).padding(.vertical, 14)
        }
        .contentShape(Rectangle())
    }
}

extension View {
    /// A row of the iPad list: no inset, no separator.
    func wideRow() -> some View {
        listRowInsets(EdgeInsets()).listRowSeparator(.hidden)
    }
}
