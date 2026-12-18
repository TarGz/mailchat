import SwiftUI

/// An open mail (or conversation). Swipe left: archive, then the next mail. Swipe right: spam.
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
    @State private var more = false
    @State private var reply = ""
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

    var body: some View {
        ZStack(alignment: .bottom) {
            pal.paper.ignoresSafeArea()
            if let m = store.mail(id) {
                VStack(spacing: 0) {
                    topBar(m)
                    page(m)
                        .id(id)
                        .transition(.asymmetric(insertion: .move(edge: enter).combined(with: .opacity), removal: .opacity))
                }
                edges
                pullHint
                Group { if m.count > 1 { replyBar(m) } else if wide { wideBar(m) } else { bottomBar(m) } }
                    .frame(maxWidth: wide ? 724 : .infinity)
            }
        }
        .toolbar(.hidden, for: .navigationBar)
        .confirmationDialog("", isPresented: $more) {
            if let m = store.mail(id) {
                Button("Mark as Unread") { store.setRead(m, false, token: session.token); dismiss() }
                Button("Archive") { leave(.archive) }
                Button("Move to Spam", role: .destructive) { leave(.spam) }
            }
        }
        .task(id: id) {
            if let m = store.mail(id) {
                if unreadRun == nil { unreadRun = m.unread }
                store.setRead(m, true, token: session.token)
            }
        }
    }

    // MARK: parts

    private func topBar(_ m: Mail) -> some View {
        HStack {
            RoundButton(icon: "chevron.left") { dismiss() }
            Spacer()
            if m.count > 1 {
                VStack(spacing: 3) {
                    AvatarView(name: m.who, email: m.fromAddr, badge: (store.letter(m.mailboxId), store.color(m.mailboxId)), size: 30)
                    Text(m.who).font(.system(size: 13, weight: .semibold)).foregroundStyle(pal.ink).lineLimit(1)
                }
                Spacer()
            }
            if wide {
                HStack(spacing: 0) {
                    step("chevron.up", prev)
                    step("chevron.down", next)
                }
                .background(pal.card, in: Capsule()).cardShadow(pal)
            }
            if !wide || m.count > 1 {
                RoundButton(icon: m.starred ? "star.fill" : "star", on: m.starred) { store.toggleStar(m, token: session.token) }
            }
        }
        .padding(.horizontal, wide ? 24 : 16).padding(.top, 8).padding(.bottom, 6)
    }

    /// ↑ or ↓ on iPad: the previous or next mail of the list.
    private func step(_ icon: String, _ to: Mail?) -> some View {
        Button {
            guard let to else { return }
            enter = icon == "chevron.up" ? .top : .bottom
            withAnimation(.snappy) { id = to.id }
        } label: {
            Image(systemName: icon).font(.system(size: 17, weight: .medium)).foregroundStyle(pal.ink)
                .frame(width: 48, height: 48)
        }
        .buttonStyle(Press())
        .disabled(to == nil).opacity(to == nil ? 0.3 : 1)
    }

    private func page(_ m: Mail) -> some View {
        ScrollView {
            Group {
                if m.count > 1 { ConversationBody(thread: store.thread(m)) } else { MailCard(m: m) }
            }
            .padding(.horizontal, 12)
            .frame(maxWidth: wide ? 724 : .infinity)
            .frame(maxWidth: .infinity)
            .padding(.top, 4)
            .padding(.bottom, 120)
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
                    if drag < -go { leave(.archive) } else if drag > go { leave(.spam) } else { withAnimation(.spring(duration: 0.3)) { drag = 0 } }
                }
        )
    }

    private var edges: some View {
        let k = min(1, abs(drag) / go)
        let hit = abs(drag) > go
        return HStack {
            edge("xmark.octagon", "Spam", pal.red, pal.redBg, hit).opacity(drag > 0 ? k : 0)
            Spacer()
            edge("archivebox", "Archive", pal.green, pal.greenBg, hit).opacity(drag < 0 ? k : 0)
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

    private var pullHint: some View {
        let k = min(1, over / pull)
        return VStack(spacing: 8) {
            Group {
                if let n = next { Text("Next · ") + Text(n.who).fontWeight(.semibold) } else { Text("Back to the list") }
            }
            .font(.system(size: 14))
            Capsule().fill(pal.pillInk.opacity(0.2)).frame(height: 4)
                .overlay(alignment: .leading) { Capsule().fill(k >= 1 ? pal.green : pal.pillInk).frame(width: 180 * k) }
                .frame(width: 180)
        }
        .foregroundStyle(pal.pillInk)
        .padding(.horizontal, 16).padding(.top, 10).padding(.bottom, 12)
        .background(pal.pill, in: RoundedRectangle(cornerRadius: 20))
        .opacity(k)
        .offset(y: (1 - k) * 20 - 82)
        .allowsHitTesting(false)
    }

    private func bottomBar(_ m: Mail) -> some View {
        HStack(spacing: 10) {
            RoundButton(icon: "archivebox", size: 60) { leave(.archive) }
            PillButton(title: "Reply", icon: "arrowshape.turn.up.left", height: 60) { router.reply(to: m) }
            RoundButton(icon: "ellipsis", size: 60) { more = true }
        }
        .padding(.horizontal, 12).padding(.bottom, 4)
    }

    /// iPad, as on the Mac: Archive, Star, Spam and "…" in one capsule, then Reply.
    private func wideBar(_ m: Mail) -> some View {
        HStack(spacing: 10) {
            HStack(spacing: 0) {
                barButton("archivebox", "Archive") { leave(.archive) }
                barButton(m.starred ? "star.fill" : "star", m.starred ? "Remove from Starred" : "Star", tint: m.starred ? pal.amber : nil) { store.toggleStar(m, token: session.token) }
                barButton("xmark.octagon", "Move to Spam") { leave(.spam) }
                Menu { moreItems(m) } label: {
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
            Image(systemName: icon).font(.system(size: 19, weight: .medium)).foregroundStyle(tint ?? pal.ink).frame(width: 52, height: 56)
        }
        .buttonStyle(Press())
        .accessibilityLabel(label)
    }

    /// What is not one of the everyday actions.
    @ViewBuilder private func moreItems(_ m: Mail) -> some View {
        Button { withFull(m) { full in router.replyAll(to: m, full: full, mine: store.isMine) } } label: { Label("Reply All", systemImage: "arrowshape.turn.up.left.2") }
        Button { withFull(m) { full in router.forward(m, text: full.plain) } } label: { Label("Forward", systemImage: "arrowshape.turn.up.right") }
        Button { store.setRead(m, false, token: session.token); dismiss() } label: { Label("Mark as Unread", systemImage: "envelope.badge") }
        Divider()
        Button(role: .destructive) { leave(.trash) } label: { Label("Delete", systemImage: "trash") }
    }

    /// The whole mail (who it went to, its text), then do something with it.
    private func withFull(_ m: Mail, _ then: @escaping (API.Message) -> Void) {
        Task {
            guard let token = session.token else { return }
            do { then(try await API.message(token: token, id: m.id)) } catch { store.toast = Toast(text: error.localizedDescription) }
        }
    }

    private func replyBar(_ m: Mail) -> some View {
        HStack(alignment: .bottom, spacing: 10) {
            TextField("Reply to \(m.who.split(separator: " ").first.map(String.init) ?? m.who)…", text: $reply, axis: .vertical)
                .font(.system(size: 16.5)).lineLimit(1...5)
                .padding(.horizontal, 18).padding(.vertical, 17)
                .background(pal.card, in: RoundedRectangle(cornerRadius: 28)).cardShadow(pal)
            if reply.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
                RoundButton(icon: "ellipsis", size: 56) { more = true }
            } else {
                RoundButton(icon: "arrow.up", dark: true, size: 56) { sendReply(m) }
            }
        }
        .padding(.horizontal, 12).padding(.bottom, 4)
    }

    // MARK: actions

    private enum Leave { case archive, spam, trash }

    private func leave(_ how: Leave) {
        guard let m = store.mail(id) else { return }
        let n = next
        withAnimation(.easeIn(duration: 0.22)) { drag = how == .spam ? 600 : -600 }
        Task { @MainActor in
            try? await Task.sleep(for: .milliseconds(220))
            switch how {
            case .archive: store.archive(m, token: session.token)
            case .spam: store.spam(m, token: session.token)
            case .trash: store.trash(m, token: session.token)
            }
            drag = 0
            if let n {
                enter = how == .spam ? .leading : .trailing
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
        reply = ""
        Task {
            guard let token = session.token else { return }
            do {
                try await API.send(token: token, mailbox: m.mailboxId, to: [m.fromAddr], subject: "Re: " + m.subject, body: text)
                store.toast = Toast(text: "Sent")
            } catch {
                reply = text
                store.toast = Toast(text: (error as? API.Failure)?.status == 404 ? "Sending isn't on the Lofimail server yet" : error.localizedDescription)
            }
        }
    }
}

/// One mail, whole, in one card: sender, subject, category, then the message.
struct MailCard: View {
    @Environment(Session.self) private var session
    @Environment(Store.self) private var store
    @Environment(\.pal) private var pal
    let m: Mail
    @State private var full: API.Message?
    @State private var error: String?
    /// Show the plain text instead of the HTML; kept for every mail.
    @AppStorage("plainText") private var plain = false

    /// The switch shows only when the mail has both an HTML and a text part.
    private var both: Bool { !(full?.html ?? "").isEmpty && !(full?.text ?? "").trimmingCharacters(in: .whitespacesAndNewlines).isEmpty }

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            HStack(spacing: 12) {
                AvatarView(name: m.who, email: m.fromAddr, badge: (store.letter(m.mailboxId), store.color(m.mailboxId)), size: 52)
                VStack(alignment: .leading, spacing: 1) {
                    Text(m.who).font(.system(size: 16.5, weight: .semibold)).foregroundStyle(pal.ink)
                    Text(m.fromAddr).font(.system(size: 13.5)).foregroundStyle(pal.muted)
                    Text("To \(m.mailbox) · \(m.date.shortLabel)").font(.system(size: 13.5)).foregroundStyle(pal.muted)
                }
            }
            .padding(.horizontal, 12).padding(.bottom, 14)
            Text(m.subject.isEmpty ? "(no subject)" : m.subject)
                .font(.system(size: 23, weight: .bold)).foregroundStyle(pal.ink)
                .padding(.horizontal, 12).padding(.bottom, 10)
            HStack {
                CategoryTag(category: m.category)
                Spacer()
                if both {
                    HStack(spacing: 0) {
                        viewChoice("HTML", !plain) { plain = false }
                        viewChoice("Text", plain) { plain = true }
                    }
                    .padding(3)
                    .background(pal.soft, in: Capsule())
                }
            }
            .padding(.horizontal, 12)
            Rectangle().fill(pal.faint).frame(height: 1).padding(.top, 14)
            Group {
                if let full {
                    if let html = full.html, !html.isEmpty, !(plain && both) {
                        HTMLView(html: html)
                    } else {
                        Text(full.plain.tidy.linked).font(.system(size: 16)).lineSpacing(4).foregroundStyle(pal.ink).textSelection(.enabled)
                            .frame(maxWidth: .infinity, alignment: .leading)
                    }
                } else if let error {
                    Label(error, systemImage: "exclamationmark.circle").foregroundStyle(pal.red)
                } else {
                    ProgressView().frame(maxWidth: .infinity).padding(.vertical, 30)
                }
            }
            .padding(.horizontal, 12).padding(.top, 18).padding(.bottom, 12)
        }
        .padding(.top, 20).padding(.horizontal, 8).padding(.bottom, 6)
        .background(pal.card, in: RoundedRectangle(cornerRadius: 28))
        .cardShadow(pal)
        .task(id: m.id) {
            guard let token = session.token else { return }
            do { full = try await API.message(token: token, id: m.id) } catch { self.error = error.localizedDescription }
        }
    }
}

extension MailCard {
    func viewChoice(_ label: String, _ on: Bool, _ pick: @escaping () -> Void) -> some View {
        Button { withAnimation(.snappy) { pick() } } label: {
            Text(label).font(.system(size: 12.5, weight: .semibold))
                .foregroundStyle(on ? pal.ink : pal.muted)
                .padding(.horizontal, 11).frame(minHeight: 26)
                .background(on ? pal.card : .clear, in: Capsule())
        }
        .buttonStyle(.plain)
    }
}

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
            .padding(.horizontal, 11).padding(.vertical, 5).background(bg, in: Capsule())
    }
}

/// A conversation as chat: their mail on the left, yours on the right, without the quoted part.
struct ConversationBody: View {
    @Environment(Session.self) private var session
    @Environment(Store.self) private var store
    @Environment(\.pal) private var pal
    let thread: [Mail]
    @State private var texts: [Int64: String] = [:]
    /// The mail whose original is shown in a sheet.
    @State private var original: Mail?

    var body: some View {
        VStack(spacing: 6) {
            if let first = thread.first {
                Text("\(first.subject) · \(thread.count) messages").font(.system(size: 12, weight: .medium)).foregroundStyle(pal.muted)
                    .multilineTextAlignment(.center).padding(.vertical, 12)
            }
            ForEach(thread) { m in
                let mine = store.isMine(m.fromAddr)
                VStack(alignment: .leading, spacing: 4) {
                    // A mail with nothing but a signature: its subject stands for it.
                    let own = texts[m.id] ?? m.preview
                    Text((own.isEmpty ? m.subject : own).tidy.linked).font(.system(size: 16)).lineSpacing(2)
                    HStack(spacing: 10) {
                        Text(m.date.shortLabel).opacity(0.55)
                        Button("Original") { original = m }.buttonStyle(.plain).fontWeight(.semibold).opacity(0.75)
                    }
                    .font(.system(size: 11.5))
                }
                .foregroundStyle(mine ? pal.pillInk : pal.ink)
                .padding(.horizontal, 15).padding(.vertical, 11)
                .background(mine ? pal.pill : pal.card, in: UnevenRoundedRectangle(topLeadingRadius: 22, bottomLeadingRadius: mine ? 22 : 8, bottomTrailingRadius: mine ? 8 : 22, topTrailingRadius: 22))
                .shadow(color: .black.opacity(mine ? 0 : 0.05), radius: 1, y: 1)
                .frame(maxWidth: 310, alignment: mine ? .trailing : .leading)
                .frame(maxWidth: .infinity, alignment: mine ? .trailing : .leading)
            }
        }
        .sheet(item: $original) { m in
            NavigationStack {
                ScrollView { MailCard(m: m).padding(12) }
                    .background(pal.paper)
                    .toolbar { ToolbarItem(placement: .topBarTrailing) { Button("Done") { original = nil } } }
            }
        }
        .task(id: thread.map(\.id)) {
            guard let token = session.token else { return }
            for m in thread where texts[m.id] == nil {
                if let full = try? await API.message(token: token, id: m.id) {
                    texts[m.id] = Self.ownText(full.plain.isEmpty ? m.preview : full.plain)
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
