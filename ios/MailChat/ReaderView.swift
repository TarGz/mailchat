import QuickLook
import SwiftUI

/// An open mail (or conversation). Swipe right: archive, then the next mail. Swipe left: keep it
/// in Read, then the next mail.
/// Keep scrolling past the end: the next mail; after the last one, back to the list.
struct ReaderView: View {
    @Environment(Session.self) private var session
    @Environment(Store.self) private var store
    @Environment(Router.self) private var router
    @Environment(\.pal) private var pal
    @Environment(\.dismiss) private var dismiss
    /// Regular width (an iPad): the mail in a centred column, as on the Mac, with ↑ ↓.
    @Environment(\.horizontalSizeClass) private var size
    let ids: [Int64]
    @State private var id: Int64
    @State private var drag: CGFloat = 0
    @State private var over: CGFloat = 0
    @State private var enter: Edge = .bottom
    /// The "…" menu: over the bottom bar, or under the conversation's top "…".
    @State private var menu: Edge?
    @State private var snoozing = false
    /// The snooze sheet, as tall as its choices: one row less once "Later today" has gone.
    static var snoozeHeight: CGFloat { SnoozeSheet.choices().count >= 4 ? 382 : 382 - 46 }
    @State private var snoozeDetent: PresentationDetent = .height(ReaderView.snoozeHeight)
    @State private var reply = ""
    /// The whole mail shown, for the HTML / Text switch.
    @State private var full: API.Message?
    /// Open in Browser: the mail as a page, previewed by iOS.
    @State private var page: URL?
    /// Show Original: the mail's source as received.
    @State private var source: Source?
    /// Show the plain text instead of the HTML; kept for every mail.
    @AppStorage("plainText") private var plain = false
    /// A conversation shows its mails as designed (HTML) instead of chat bubbles; kept for every one.
    @AppStorage("conversationHTML") private var conversationHTML = false
    /// Opened on an unread mail: only unread mails come next; after the last one, back to the list.
    @State private var unreadRun: Bool?

    private let go: CGFloat = 110
    private let pull: CGFloat = 90

    init(ids: [Int64], start: Int64) {
        self.ids = ids
        _id = State(initialValue: start)
    }

    private var next: Mail? {
        guard let i = ids.firstIndex(of: id) else { return nil }
        return ids[(i + 1)...].lazy.compactMap { store.mail($0) }.first { unreadRun != true || $0.unread }
    }

    private var prev: Mail? {
        guard let i = ids.firstIndex(of: id) else { return nil }
        return ids[..<i].reversed().lazy.compactMap { store.mail($0) }.first
    }

    private var wide: Bool { size == .regular }

    /// The switch shows for every mail with an HTML part: Text is its text part, or the HTML stripped.
    private var both: Bool { !(full?.html ?? "").isEmpty }

    var body: some View {
        ZStack(alignment: .bottom) {
            pal.paper.ignoresSafeArea()
            if let m = store.mail(id) {
                VStack(spacing: 0) {
                    topBar(m)
                    pageView(m)
                        .id(id)
                        .transition(.asymmetric(insertion: .move(edge: enter).combined(with: .opacity), removal: .opacity))
                }
                edges
                if m.count == 1 && m.folder != "spam" && full?.event == nil { nextHint.padding(.bottom, 56 + 15) }
                if menu != nil { pal.dim.ignoresSafeArea().onTapGesture(perform: closeMenu).transition(.opacity) }
                Group {
                    if m.count > 1 { replyBar(m) } else if m.folder == "spam" { spamBar(m) } else if wide { wideBar(m) } else { bottomBar(m) }
                }
                .frame(maxWidth: wide ? 724 : .infinity)
                if menu == .bottom {
                    CardMenu(items: menuItems(m), close: closeMenu)
                        .frame(maxWidth: .infinity, alignment: .leading)
                        .padding(.leading, 20).padding(.bottom, 56 + 12)
                        .transition(.opacity)
                }
                if menu == .top {
                    VStack(alignment: .trailing, spacing: 10) {
                        RoundButton(icon: "ellipsis", dark: true, action: closeMenu)
                        CardMenu(items: menuItems(m), close: closeMenu)
                    }
                    .padding(.horizontal, 16).padding(.top, 8)
                    .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topTrailing)
                    .transition(.opacity)
                }
            }
        }
        .toolbar(.hidden, for: .navigationBar)
        .sheet(isPresented: $snoozing) {
            SnoozeSheet(detent: $snoozeDetent) { until in
                snoozing = false
                leave(.snooze(until))
            }
            .presentationDetents([.height(ReaderView.snoozeHeight), .large], selection: $snoozeDetent)
            .presentationDragIndicator(.visible)
            .presentationCornerRadius(28)
            .presentationBackground(pal.card)
        }
        .quickLookPreview($page)
        .sheet(item: $source) { s in SourcePage(text: s.text) }
        .task(id: id) {
            router.current = id
            full = nil
            guard let m = store.mail(id) else { return }
            if unreadRun == nil { unreadRun = m.unread }
            store.setRead(m, true, token: session.token)
            if let t = session.token { full = try? await store.full(id, token: t) }
        }
    }

    private func closeMenu() { withAnimation(.snappy(duration: 0.2)) { menu = nil } }

    // MARK: parts

    private func topBar(_ m: Mail) -> some View {
        HStack(spacing: 12) {
            RoundButton(icon: "chevron.left") { dismiss() }
            if m.count > 1 {
                // A conversation: who, the subject and how many messages; the name opens their page.
                Button { router.path.append(Route.person(m.fromAddr)) } label: {
                    HStack(spacing: 12) {
                        AvatarView(name: m.who, email: m.fromAddr, size: 36)
                        VStack(alignment: .leading, spacing: 0) {
                            Text("\(m.who) ›").font(.system(size: 16, weight: .semibold)).foregroundStyle(pal.ink).lineLimit(1)
                            Text("\(store.thread(m).first?.subject ?? m.subject) · \(m.count) messages").font(.system(size: 13)).foregroundStyle(pal.muted).lineLimit(1)
                        }
                    }
                }
                .buttonStyle(.plain)
            }
            Spacer(minLength: 0)
            if wide {
                HStack(spacing: 0) {
                    step("chevron.up", prev)
                    step("chevron.down", next)
                }
                .background(pal.card, in: Capsule()).cardShadow(pal)
            }
            if m.count > 1 {
                // Every mail has the switch, a conversation too (Targz, 2026-12-31).
                HStack(spacing: 0) {
                    viewChoice("HTML", conversationHTML) { conversationHTML = true }
                    viewChoice("Text", !conversationHTML) { conversationHTML = false }
                }
                .padding(3)
                .background(pal.faint, in: Capsule())
                RoundButton(icon: "ellipsis") { withAnimation(.snappy(duration: 0.2)) { menu = .top } }
                    .accessibilityLabel("More")
            } else if both {
                HStack(spacing: 0) {
                    viewChoice("HTML", !plain) { plain = false }
                    viewChoice("Text", plain) { plain = true }
                }
                .padding(3)
                .background(pal.faint, in: Capsule())
            }
        }
        .frame(height: 44)
        .padding(.horizontal, wide ? 24 : 16).padding(.top, 8)
    }

    private func viewChoice(_ label: String, _ on: Bool, _ pick: @escaping () -> Void) -> some View {
        Button { withAnimation(.snappy) { pick() } } label: {
            Text(label).font(.system(size: 13, weight: on ? .semibold : .regular))
                .foregroundStyle(on ? pal.ink : pal.muted)
                .padding(.horizontal, 12).frame(height: 25)
                .background(on ? pal.card : .clear, in: Capsule())
        }
        .buttonStyle(.plain)
    }

    /// ↑ or ↓ on iPad: the previous or next mail of the list.
    private func step(_ icon: String, _ to: Mail?) -> some View {
        Button {
            guard let to else { return }
            enter = icon == "chevron.up" ? .top : .bottom
            withAnimation(.snappy) { id = to.id }
        } label: {
            Image(systemName: icon).font(.system(size: 17, weight: .medium)).foregroundStyle(pal.ink)
                .frame(width: 48, height: 44)
        }
        .buttonStyle(Press())
        .disabled(to == nil).opacity(to == nil ? 0.3 : 1)
    }

    private func pageView(_ m: Mail) -> some View {
        ScrollView {
            Group {
                if m.count > 1 { ConversationBody(thread: store.thread(m)) } else { MailCard(m: m) }
            }
            .padding(.horizontal, 16)
            .frame(maxWidth: wide ? 724 : .infinity)
            .frame(maxWidth: .infinity)
            .padding(.top, 14)
            .padding(.bottom, 150)
            .offset(x: drag * 0.6)
            .rotationEffect(.degrees(Double(drag) * 0.012))
        }
        .defaultScrollAnchor(m.count > 1 ? .bottom : .top)
        .onScrollGeometryChange(for: CGFloat.self) { g in
            let maxY = max(0, g.contentSize.height + g.contentInsets.top + g.contentInsets.bottom - g.containerSize.height) - g.contentInsets.top
            return g.contentOffset.y - maxY
        } action: { _, new in
            over = max(0, new)
        }
        .onScrollPhaseChange { old, new in
            if old == .interacting, new != .interacting, over > pull { goNext() }
        }
        .simultaneousGesture(
            DragGesture(minimumDistance: 18)
                .onChanged { v in
                    if abs(v.translation.width) > abs(v.translation.height) * 1.3 { drag = v.translation.width }
                }
                .onEnded { _ in
                    if drag > go { leave(.archive) } else if drag < -go { leave(.keep) } else { withAnimation(.spring(duration: 0.3)) { drag = 0 } }
                }
        )
    }

    private var edges: some View {
        let k = min(1, abs(drag) / go)
        let hit = abs(drag) > go
        return HStack {
            edge("archivebox", "Archive", pal.ink, pal.soft, hit).opacity(drag > 0 ? k : 0)
            Spacer()
            edge("checkmark", "Read · next", pal.green, pal.greenBg, hit).opacity(drag < 0 ? k : 0)
        }
        .allowsHitTesting(false)
        .frame(maxHeight: .infinity)
    }

    private func edge(_ icon: String, _ label: String, _ c: Color, _ bg: Color, _ hit: Bool) -> some View {
        VStack(spacing: 8) {
            Image(systemName: icon).font(.system(size: 22, weight: .medium))
                .foregroundStyle(hit ? .white : c)
                .frame(width: 56, height: 56).background(hit ? c : pal.card, in: Circle()).cardShadow(pal)
                .scaleEffect(hit ? 1.15 : 1)
            Text(label).font(.system(size: 14, weight: .semibold)).foregroundStyle(c)
        }
        .frame(width: 130)
        .frame(maxHeight: .infinity)
        .background(LinearGradient(colors: [bg, bg.opacity(0)], startPoint: label == "Spam" ? .leading : .trailing, endPoint: label == "Spam" ? .trailing : .leading))
        .animation(.snappy(duration: 0.15), value: hit)
    }

    /// "Next · Sophie" above the bar, always. Scrolling past the end darkens it, then turns it
    /// green when letting go opens that mail.
    private var nextHint: some View {
        let k = min(1, over / pull)
        return Group {
            if let n = next { Text("Next · \(n.who)") } else { Text("Back to the list") }
        }
        .font(.system(size: 13, weight: k >= 1 ? .semibold : .regular))
        .foregroundStyle(k >= 1 ? pal.green : (k > 0 ? pal.ink : pal.muted))
        .lineLimit(1)
        .padding(.horizontal, 40)
        .allowsHitTesting(false)
        .animation(.snappy(duration: 0.15), value: k >= 1)
    }

    /// iPhone: Archive, Star, Snooze and "…" in one white capsule, then Reply.
    private func bottomBar(_ m: Mail) -> some View {
        HStack(spacing: 10) {
            HStack(spacing: 0) {
                barButton("archivebox", "Archive") { leave(.archive) }
                barButton(m.starred ? "star.fill" : "star", m.starred ? "Remove from Starred" : "Star", tint: m.starred ? pal.amber : nil) { store.toggleStar(m, token: session.token) }
                if m.snoozedUntil != nil {
                    // Opened from Snoozed: back to the Inbox now.
                    barButton("clock.fill", "Unsnooze", tint: pal.rust) { store.unsnooze(m, token: session.token) }
                } else {
                    barButton("clock", "Snooze") { snoozeDetent = .height(ReaderView.snoozeHeight); snoozing = true }
                }
                Button { withAnimation(.snappy(duration: 0.2)) { menu = menu == nil ? .bottom : nil } } label: {
                    Image(systemName: "ellipsis").font(.system(size: 18, weight: .semibold))
                        .foregroundStyle(menu == .bottom ? pal.pillInk : pal.ink)
                        .frame(width: 44, height: 44)
                        .background(menu == .bottom ? pal.pill : .clear, in: Circle())
                        .frame(width: 48, height: 56)
                }
                .buttonStyle(Press())
                .accessibilityLabel("More")
            }
            .padding(.horizontal, 6)
            .background(pal.card, in: Capsule()).cardShadow(pal)
            Button { router.reply(to: m) } label: {
                HStack(spacing: 8) {
                    Image(systemName: "arrowshape.turn.up.left").font(.system(size: 15, weight: .semibold))
                    Text("Reply").font(.system(size: 15.5, weight: .semibold))
                }
                .foregroundStyle(pal.pillInk)
                .frame(maxWidth: .infinity, minHeight: 56).background(pal.pill, in: Capsule())
            }
            .buttonStyle(Press())
        }
        .padding(.horizontal, 16)
    }

    /// A mail in Spam: Delete, or back to the Inbox.
    private func spamBar(_ m: Mail) -> some View {
        HStack(spacing: 10) {
            RoundButton(icon: "trash", size: 56) { leave(.trash) }
                .accessibilityLabel("Delete")
            Button { leave(.notSpam) } label: {
                HStack(spacing: 8) {
                    Image(systemName: "tray").font(.system(size: 15, weight: .semibold))
                    Text("Not Spam").font(.system(size: 15.5, weight: .semibold))
                }
                .foregroundStyle(pal.pillInk)
                .frame(maxWidth: .infinity, minHeight: 56).background(pal.pill, in: Capsule())
            }
            .buttonStyle(Press())
        }
        .padding(.horizontal, 16)
    }

    /// iPad, as on the Mac: Archive, Star, Spam and "…" in one capsule, then Reply.
    private func wideBar(_ m: Mail) -> some View {
        HStack(spacing: 10) {
            HStack(spacing: 0) {
                barButton("archivebox", "Archive") { leave(.archive) }
                barButton(m.starred ? "star.fill" : "star", m.starred ? "Remove from Starred" : "Star", tint: m.starred ? pal.amber : nil) { store.toggleStar(m, token: session.token) }
                barButton("xmark.octagon", "Move to Spam") { leave(.spam) }
                Menu {
                    ForEach(menuItems(m)) { item in
                        if item.divider {
                            Divider()
                        } else {
                            Button(role: item.destructive ? .destructive : nil, action: item.action) { Label(item.title, systemImage: item.icon) }
                        }
                    }
                } label: {
                    Image(systemName: "ellipsis").font(.system(size: 18, weight: .semibold)).foregroundStyle(pal.ink).frame(width: 52, height: 56)
                }
                .accessibilityLabel("More")
            }
            .padding(.horizontal, 6)
            .background(pal.card, in: Capsule()).cardShadow(pal)
            Button { router.reply(to: m) } label: {
                Label("Reply", systemImage: "arrowshape.turn.up.left")
                    .font(.system(size: 16, weight: .semibold)).foregroundStyle(pal.pillInk)
                    .frame(width: 160, height: 56).background(pal.pill, in: Capsule())
            }
            .buttonStyle(Press())
        }
        .padding(.bottom, 4)
    }

    private func barButton(_ icon: String, _ label: String, tint: Color? = nil, _ action: @escaping () -> Void) -> some View {
        Button(action: action) {
            Image(systemName: icon).font(.system(size: 19)).foregroundStyle(tint ?? pal.ink).frame(width: 48, height: 56)
        }
        .buttonStyle(Press())
        .accessibilityLabel(label)
    }

    /// What "…" holds, as in the mockup.
    private func menuItems(_ m: Mail) -> [MenuItem] {
        var items: [MenuItem] = [
            MenuItem(icon: "arrowshape.turn.up.left.2", title: "Reply All") { withFull(m) { full in router.replyAll(to: m, full: full, mine: store.isMine) } },
            MenuItem(icon: "arrowshape.turn.up.right", title: "Forward") { withFull(m) { full in router.forward(m, text: full.plain) } },
            MenuItem(icon: "envelope", title: "Mark as Unread") { store.setRead(m, false, token: session.token); dismiss() },
            MenuItem(icon: "checkmark.square", title: "Add to Todo") { Task { store.toast = Toast(text: await Todo.add(m, token: session.token)) } },
            MenuItem(icon: "chevron.left.forwardslash.chevron.right", title: "Show Original") { showOriginal(m) },
            MenuItem(icon: "globe", title: "Open in Browser") { openInBrowser(m) },
            .line,
        ]
        // Wrong category: this sender's mail, past and future, goes to another one.
        for c in [Category.people, .orders, .others] where c != m.category {
            items.append(MenuItem(icon: c.icon, title: "Move to \(c.rawValue.capitalized)") { store.move(m, to: c, token: session.token) })
        }
        items += [
            .line,
            MenuItem(icon: "xmark.bin", title: "Move to Spam") { leave(.spam) },
            MenuItem(icon: "nosign", title: "Block Sender") { store.block(m.fromAddr, token: session.token); dismiss() },
            MenuItem(icon: "trash", title: "Delete", destructive: true) { leave(.trash) },
        ]
        return items
    }

    /// The whole mail (who it went to, its text), then do something with it.
    private func withFull(_ m: Mail, _ then: @escaping (API.Message) -> Void) {
        Task {
            guard let token = session.token else { return }
            do { then(try await store.full(m.id, token: token)) } catch { store.toast = Toast(text: error.localizedDescription) }
        }
    }

    /// The mail's source, from the server, in a page of its own.
    private func showOriginal(_ m: Mail) {
        Task {
            guard let token = session.token else { return }
            do { source = Source(text: try await API.raw(token: token, id: m.id)) } catch { store.toast = Toast(text: error.localizedDescription) }
        }
    }

    /// The mail as an HTML file on this iPhone, shown by iOS's preview (it works offline).
    private func openInBrowser(_ m: Mail) {
        withFull(m) { full in
            let inner: String
            if let html = full.html, !html.isEmpty {
                inner = html
            } else {
                let text = full.plain.replacingOccurrences(of: "&", with: "&amp;").replacingOccurrences(of: "<", with: "&lt;")
                inner = "<pre style=\"white-space:pre-wrap;font:-apple-system-body\">\(text)</pre>"
            }
            let title = m.subject.replacingOccurrences(of: "<", with: "&lt;")
            let doc = "<html><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width, initial-scale=1\"><title>\(title)</title></head><body>\(inner)</body></html>"
            let url = FileManager.default.temporaryDirectory.appendingPathComponent("mail-\(m.id).html")
            do {
                try doc.write(to: url, atomically: true, encoding: .utf8)
                page = url
            } catch {
                store.toast = Toast(text: error.localizedDescription)
            }
        }
    }

    private func replyBar(_ m: Mail) -> some View {
        HStack(alignment: .bottom, spacing: 10) {
            TextField("Write your reply", text: $reply, axis: .vertical)
                .font(.system(size: 15.5)).lineLimit(1...5)
                .padding(.horizontal, 18).padding(.vertical, 15).frame(minHeight: 52)
                .background(pal.card, in: RoundedRectangle(cornerRadius: 26)).cardShadow(pal)
            RoundButton(icon: "paperplane", dark: true, size: 52) { sendReply(m) }
                .accessibilityLabel("Send")
        }
        .padding(.horizontal, 16)
    }

    // MARK: actions

    private enum Leave { case archive, keep, spam, notSpam, trash, snooze(Date) }

    private func leave(_ how: Leave) {
        guard let m = store.mail(id) else { return }
        let n = next
        // Archive flies right, as the swipe that does it; everything else flies left.
        let right: Bool = if case .archive = how { true } else { false }
        withAnimation(.easeIn(duration: 0.22)) { drag = right ? 600 : -600 }
        Task { @MainActor in
            try? await Task.sleep(for: .milliseconds(220))
            switch how {
            case .archive: store.archive(m, token: session.token)
            case .keep: store.setRead(m, true, token: session.token)
            case .spam: store.spam(m, token: session.token)
            case .notSpam: store.notSpam(m, token: session.token)
            case .trash: store.trash(m, token: session.token)
            case let .snooze(until): store.snooze(m, until: until, token: session.token)
            }
            drag = 0
            if let n {
                enter = right ? .leading : .trailing
                withAnimation(.snappy) { id = n.id }
            } else {
                dismiss()
            }
        }
    }

    private func goNext() {
        over = 0
        guard let n = next else {
            dismiss()
            store.toast = Toast(text: "That was the last one")
            return
        }
        enter = .bottom
        withAnimation(.snappy) { id = n.id }
    }

    private func sendReply(_ m: Mail) {
        let text = reply
        guard !text.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty else { return }
        reply = ""
        let subject = m.subject.lowercased().hasPrefix("re:") ? m.subject : "Re: " + m.subject
        // The reply goes under the newest mail of the conversation.
        let last = store.thread(m).last?.id ?? m.id
        Task {
            guard let token = session.token else { return }
            do {
                try await API.send(token: token, API.Outgoing(mailbox: m.mailboxId, to: [m.fromAddr], subject: subject, text: text, in_reply_to: last))
                store.toast = Toast(text: "Sent")
            } catch {
                reply = text
                store.toast = Toast(text: error.localizedDescription)
            }
        }
    }
}

/// One mail, as in the mockup: the sender ("Name ›" opens their page) and the subject on the
/// paper, an invitation's card, then the message and its files in a white card. In Spam: a red
/// banner, the address instead of "to me", and nothing loaded from the web.
struct MailCard: View {
    @Environment(Session.self) private var session
    @Environment(Store.self) private var store
    @Environment(Router.self) private var router
    @Environment(\.pal) private var pal
    let m: Mail
    /// The name opens the sender page (not from the Original sheet).
    var linked = true
    @State private var full: API.Message?
    @State private var error: String?
    @AppStorage("plainText") private var plain = false
    /// A downloaded file, previewed by iOS (Share is in the preview).
    @State private var file: URL?
    /// The file on its way, by index.
    @State private var downloading: Int?

    private var spam: Bool { m.folder == "spam" }
    private var both: Bool { !(full?.html ?? "").isEmpty }

    var body: some View {
        VStack(alignment: .leading, spacing: 14) {
            if spam {
                HStack(spacing: 10) {
                    Image(systemName: "nosign").font(.system(size: 15, weight: .medium)).frame(width: 18)
                    Text("In Spam. Links and pictures are off.").font(.system(size: 14, weight: .medium))
                }
                .foregroundStyle(pal.red)
                .padding(.horizontal, 14).frame(maxWidth: .infinity, minHeight: 42, alignment: .leading)
                .background(pal.redBg, in: RoundedRectangle(cornerRadius: 16))
            }
            HStack(spacing: 12) {
                AvatarView(name: m.who, email: m.fromAddr, size: 44, fill: spam ? pal.muted : nil)
                VStack(alignment: .leading, spacing: 0) {
                    Button { router.path.append(Route.person(m.fromAddr)) } label: {
                        Text(linked ? "\(m.who) ›" : m.who).font(.system(size: 16, weight: .semibold)).foregroundStyle(pal.ink).lineLimit(1)
                    }
                    .buttonStyle(.plain)
                    .disabled(!linked)
                    Text("\(spam ? m.fromAddr : "to me") · \(m.date.shortLabel)").font(.system(size: 13)).foregroundStyle(pal.muted).lineLimit(1)
                }
                Spacer(minLength: 8)
                // An invitation shows its card instead of a category.
                if !spam && full?.event == nil { CategoryTag(category: m.category) }
            }
            Text(m.subject.isEmpty ? "(no subject)" : m.subject)
                .font(.system(size: 24, weight: .bold)).foregroundStyle(pal.ink)
                .fixedSize(horizontal: false, vertical: true)
            if let e = full?.event { InviteCard(m: m, event: e) }
            // In the Original sheet the reader's top bar is not there: the switch sits on the card.
            if !linked && both {
                Picker("View", selection: $plain) {
                    Text("HTML").tag(false)
                    Text("Text").tag(true)
                }
                .pickerStyle(.segmented).frame(width: 160)
            }
            VStack(alignment: .leading, spacing: 16) {
                if let full {
                    if let html = full.html, !html.isEmpty, !(plain && both) {
                        HTMLView(html: html, safe: spam)
                    } else {
                        let t = full.plain.tidy
                        Text(spam ? AttributedString(t) : t.linked).font(.system(size: 15.5)).lineSpacing(4).foregroundStyle(pal.ink).textSelection(.enabled)
                            .frame(maxWidth: .infinity, alignment: .leading)
                    }
                    ForEach(files(full), id: \.index) { a in attachment(a) }
                } else if let error {
                    Label(error, systemImage: "exclamationmark.circle").foregroundStyle(pal.red)
                } else {
                    ProgressView().frame(maxWidth: .infinity).padding(.vertical, 30)
                }
            }
            .padding(20)
            .frame(maxWidth: .infinity, alignment: .leading)
            .background(pal.card, in: RoundedRectangle(cornerRadius: 22))
            .cardShadow(pal)
        }
        .task(id: m.id) {
            guard let token = session.token else { return }
            do { full = try await store.full(m.id, token: token) } catch { self.error = error.localizedDescription }
        }
        .quickLookPreview($file)
    }

    /// The file's bytes from the server, kept as a file on this iPhone under its own name.
    private func download(_ a: API.Attachment) {
        guard let token = session.token, downloading == nil else { return }
        downloading = a.index
        Task {
            defer { downloading = nil }
            do {
                let data = try await API.attachment(token: token, id: m.id, index: a.index)
                let dir = FileManager.default.temporaryDirectory.appendingPathComponent("files-\(m.id)-\(a.index)")
                try FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
                let name = a.name.replacingOccurrences(of: "/", with: "-").replacingOccurrences(of: ":", with: "-")
                let url = dir.appendingPathComponent(name.isEmpty ? "file" : name)
                try data.write(to: url)
                file = url
            } catch {
                store.toast = Toast(text: "Couldn't download \(a.name): \(error.localizedDescription)")
            }
        }
    }

    /// The mail's files, without the invitation's .ics when the invitation shows as a card.
    private func files(_ full: API.Message) -> [API.Attachment] {
        let all = full.attachments
        guard full.event != nil else { return all }
        return all.filter { a in
            let mime = a.mime.lowercased()
            return !(mime.hasPrefix("text/calendar") || mime.hasPrefix("application/ics") || a.name.lowercased().hasSuffix(".ics"))
        }
    }

    /// A file of the mail: icon, name, size, and the download arrow.
    private func attachment(_ a: API.Attachment) -> some View {
        HStack(spacing: 10) {
            Image(systemName: "doc").font(.system(size: 17)).foregroundStyle(pal.rust).frame(width: 20)
            VStack(alignment: .leading, spacing: 0) {
                Text(a.name).font(.system(size: 14.5, weight: .semibold)).foregroundStyle(pal.ink).lineLimit(1)
                Text(ByteCountFormatter.string(fromByteCount: a.size, countStyle: .file)).font(.system(size: 12.5)).foregroundStyle(pal.muted)
            }
            Spacer(minLength: 8)
            Group {
                if downloading == a.index {
                    ProgressView().controlSize(.small)
                } else {
                    Image(systemName: "arrow.down").font(.system(size: 16, weight: .medium)).foregroundStyle(pal.ink)
                }
            }
            .frame(width: 18, height: 18)
        }
        .padding(.horizontal, 12).frame(height: 52)
        .background(pal.soft, in: RoundedRectangle(cornerRadius: 14))
        .contentShape(Rectangle())
        .onTapGesture { download(a) }
        .accessibilityAddTraits(.isButton)
        .accessibilityLabel("Download \(a.name)")
    }
}

/// The category, as the mockup's small square-cornered chip.
struct CategoryTag: View {
    @Environment(\.pal) private var pal
    let category: Category

    var body: some View {
        let (label, fg, bg): (String, Color, Color) = switch category {
        case .people: ("People", pal.rust, pal.rustBg)
        case .orders: ("Orders", pal.green, pal.greenBg)
        case .others: ("Others", pal.blue, pal.blueBg)
        }
        Text(label).font(.system(size: 12.5, weight: .semibold)).foregroundStyle(fg)
            .padding(.horizontal, 10).frame(height: 23).background(bg, in: RoundedRectangle(cornerRadius: 8))
    }
}

/// An invitation above the message: the day, what and when, where, and the three answers.
struct InviteCard: View {
    @Environment(Session.self) private var session
    @Environment(Store.self) private var store
    @Environment(\.pal) private var pal
    let m: Mail
    let event: API.Event
    /// The answer on its way.
    @State private var sending: String?

    private var start: Date? { event.start.map { Date(timeIntervalSince1970: TimeInterval($0)) } }

    private var allDay: Bool { event.all_day }

    /// An all-day event is a day, not an instant: read in UTC so it stays on its day everywhere.
    private func format(_ d: Date, _ pattern: String) -> String {
        let f = DateFormatter()
        f.dateFormat = pattern
        if allDay { f.timeZone = TimeZone(identifier: "UTC") }
        return f.string(from: d)
    }

    /// "Fri 21 March · 18:30 – 21:00", or "Fri 21 March · All day".
    private var when: String {
        guard let start else { return "" }
        if allDay { return format(start, "EEE d MMMM") + " · All day" }
        var s = format(start, "EEE d MMMM · HH:mm")
        if let e = event.end {
            let end = Date(timeIntervalSince1970: TimeInterval(e))
            s += " – " + format(end, Calendar.current.isDate(end, inSameDayAs: start) ? "HH:mm" : "EEE d MMMM HH:mm")
        }
        return s
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            HStack(spacing: 14) {
                VStack(spacing: 0) {
                    Text(start.map { format($0, "MMM").uppercased() } ?? "").font(.system(size: 11, weight: .bold))
                    Text(start.map { format($0, "d") } ?? "").font(.system(size: 22, weight: .bold))
                }
                .foregroundStyle(pal.rust)
                .frame(width: 54, height: 53)
                .background(pal.rustBg, in: RoundedRectangle(cornerRadius: 12))
                VStack(alignment: .leading, spacing: 0) {
                    Text(event.summary.isEmpty ? m.subject : event.summary).font(.system(size: 16, weight: .semibold)).foregroundStyle(pal.ink).lineLimit(2)
                    if !when.isEmpty { Text(when).font(.system(size: 13.5)).foregroundStyle(pal.muted) }
                }
                Spacer(minLength: 0)
            }
            if !event.location.isEmpty {
                let place = event.location
                HStack(spacing: 8) {
                    Image(systemName: "mappin.and.ellipse").font(.system(size: 13)).frame(width: 16)
                    Text(place).font(.system(size: 14)).lineLimit(2)
                }
                .foregroundStyle(pal.muted)
            }
            HStack(spacing: 8) {
                answer("Accept", dark: true)
                answer("Maybe")
                answer("Decline")
            }
        }
        .padding(18)
        .background(pal.card, in: RoundedRectangle(cornerRadius: 22))
        .cardShadow(pal)
    }

    /// Accept, Maybe or Decline. Once answered, the answer given is the dark one and the three are off.
    private func answer(_ label: String, dark: Bool = false) -> some View {
        let given = store.answered[m.id]
        let on = given.map { $0 == label } ?? dark
        return Button {
            sending = label
            Task {
                await store.rsvp(m, label, token: session.token)
                sending = nil
            }
        } label: {
            Text(label).font(.system(size: 15, weight: .semibold))
                .foregroundStyle(on ? pal.pillInk : pal.ink)
                .frame(maxWidth: .infinity, minHeight: 40)
                .background(on ? pal.pill : pal.soft, in: Capsule())
                .opacity(given != nil && !on ? 0.45 : 1)
        }
        .buttonStyle(Press())
        .disabled(given != nil || sending != nil)
    }
}

/// A conversation as chat: their mail on the left, yours on the right, without the quoted part.
struct ConversationBody: View {
    @Environment(Session.self) private var session
    @Environment(Store.self) private var store
    @Environment(\.pal) private var pal
    let thread: [Mail]
    @State private var texts: [Int64: String] = [:]
    /// Each mail's HTML, when it has one: shown instead of the bubble when the switch says HTML.
    @State private var htmls: [Int64: String] = [:]
    @AppStorage("conversationHTML") private var asHTML = false
    /// The mail whose original is shown in a sheet.
    @State private var original: Mail?

    var body: some View {
        VStack(spacing: 14) {
            ForEach(thread) { m in
                let mine = store.isMine(m.fromAddr)
                if asHTML, let html = htmls[m.id] {
                    // The mail as designed, full width: a bubble is too narrow for a layout.
                    VStack(alignment: .leading, spacing: 8) {
                        HTMLView(html: html, safe: m.folder == "spam")
                        HStack(spacing: 10) {
                            Text("\(m.who) · \(m.date.shortLabel)")
                            Button("Original") { original = m }.buttonStyle(.plain).fontWeight(.semibold)
                        }
                        .font(.system(size: 12)).foregroundStyle(pal.muted)
                    }
                    .padding(12)
                    .background(pal.card, in: RoundedRectangle(cornerRadius: 20))
                    .cardShadow(pal)
                    .frame(maxWidth: .infinity, alignment: .leading)
                } else {
                VStack(alignment: .leading, spacing: 6) {
                    // A mail with nothing but a signature: its subject stands for it.
                    let own = texts[m.id] ?? m.preview
                    Text((own.isEmpty ? m.subject : own).tidy.linked).font(.system(size: 15.5)).lineSpacing(2)
                    HStack(spacing: 10) {
                        Text(m.date.shortLabel)
                        Button("Original") { original = m }.buttonStyle(.plain).fontWeight(.semibold)
                    }
                    .font(.system(size: 12))
                    .foregroundStyle(mine ? pal.bubbleMeta : pal.muted)
                }
                .foregroundStyle(mine ? pal.pillInk : pal.ink)
                .padding(.horizontal, 14).padding(.vertical, 10)
                .background(mine ? pal.pill : pal.card, in: RoundedRectangle(cornerRadius: 20))
                .cardShadow(pal)
                .frame(maxWidth: 278, alignment: mine ? .trailing : .leading)
                .frame(maxWidth: .infinity, alignment: mine ? .trailing : .leading)
                }
            }
        }
        .sheet(item: $original) { m in
            NavigationStack {
                ScrollView { MailCard(m: m, linked: false).padding(16) }
                    .background(pal.paper)
                    .toolbar { ToolbarItem(placement: .topBarTrailing) { Button("Done") { original = nil } } }
            }
        }
        .task(id: thread.map(\.id)) {
            guard let token = session.token else { return }
            for m in thread where texts[m.id] == nil {
                if let full = try? await store.full(m.id, token: token) {
                    texts[m.id] = Self.ownText(full.plain.isEmpty ? m.preview : full.plain)
                    if let h = full.html, !h.isEmpty { htmls[m.id] = h }
                }
            }
        }
    }

    /// The new part of a mail, as in a chat: stops at the signature ("-- "), at the quoted mail
    /// ("> …", "On … wrote:", "Le … a écrit :", Outlook's "From: … Sent:" block or its line of
    /// underscores, "-----Original Message-----") and at "Sent from my iPhone".
    static func ownText(_ s: String) -> String {
        let lines = s.replacingOccurrences(of: "\r\n", with: "\n").split(separator: "\n", omittingEmptySubsequences: false).map(String.init)
        var out: [String] = []
        for (i, line) in lines.enumerated() {
            let t = line.trimmingCharacters(in: .whitespaces)
            let low = t.lowercased()
            let next = i + 1 < lines.count ? lines[i + 1].trimmingCharacters(in: .whitespaces).lowercased() : ""
            let ends = t == "--" || t == "-- "
                || t.hasPrefix(">")
                || (t.count >= 8 && t.allSatisfy { $0 == "_" })
                || low.contains("original message") || low.contains("message d'origine") || low.contains("forwarded message")
                || ((low.hasPrefix("on ") || low.hasPrefix("le ")) && (low.hasSuffix("wrote:") || low.hasSuffix("a écrit :") || low.hasSuffix("a écrit:")))
                || ((low.hasPrefix("on ") || low.hasPrefix("le ")) && (next == "wrote:" || next.hasPrefix("a écrit")))
                || ((low.hasPrefix("from:") || low.hasPrefix("de :") || low.hasPrefix("de:")) && (next.hasPrefix("sent:") || next.hasPrefix("envoyé :") || next.hasPrefix("date:")))
                || low.hasPrefix("sent from my ") || low.hasPrefix("envoyé de mon ")
            if ends { break }
            out.append(line)
        }
        let own = out.joined(separator: "\n").trimmingCharacters(in: .whitespacesAndNewlines)
        // Squeeze the blank lines mail programs pile up: one empty line at most.
        let squeezed = own.replacingOccurrences(of: "\n[ \t]*\n([ \t]*\n)+", with: "\n\n", options: .regularExpression)
        return squeezed
    }
}

/// The mail's source as received, for Show Original.
struct Source: Identifiable {
    let id = UUID()
    let text: String
}

/// Show Original: the source in a monospaced page. A UITextView, which lays out only what
/// shows: a source with files in it runs to megabytes.
struct SourcePage: View {
    @Environment(\.pal) private var pal
    @Environment(\.dismiss) private var dismiss
    let text: String

    var body: some View {
        NavigationStack {
            SourceText(text: text, ink: UIColor(pal.ink))
                .background(pal.paper)
                .navigationTitle("Original").navigationBarTitleDisplayMode(.inline)
                .toolbar { ToolbarItem(placement: .topBarTrailing) { Button("Done") { dismiss() } } }
        }
    }
}

/// Read-only, selectable, 12pt monospaced text that scrolls.
private struct SourceText: UIViewRepresentable {
    let text: String
    let ink: UIColor

    func makeUIView(context _: Context) -> UITextView {
        let v = UITextView()
        v.isEditable = false
        v.isSelectable = true
        v.backgroundColor = .clear
        v.font = .monospacedSystemFont(ofSize: 12, weight: .regular)
        v.textContainerInset = UIEdgeInsets(top: 16, left: 12, bottom: 16, right: 12)
        return v
    }

    func updateUIView(_ v: UITextView, context _: Context) {
        if v.text != text { v.text = text }
        v.textColor = ink
    }
}
