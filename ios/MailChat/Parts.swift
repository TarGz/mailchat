import SwiftUI

/// A sender's circle, as in the mockup: a solid colour picked from the name with two white
/// initials. Their photo, or their site's logo, replaces it when found, round too.
struct AvatarView: View {
    @Environment(\.pal) private var pal
    let name: String
    /// The sender's address: their photo or their site's logo replaces the initials when found.
    var email: String?
    var size: CGFloat = 40
    /// Another colour than the name's (dark for your own account, grey for spam).
    var fill: Color?
    @State private var pic: Avatars.Pic?

    var body: some View {
        let colors = pal.avatars
        Circle()
            .fill(fill ?? colors[(name.lowercased().stableHash % colors.count + colors.count) % colors.count])
            .frame(width: size, height: size)
            .overlay(
                Text(Self.initials(name))
                    .font(.system(size: size * 0.38, weight: .semibold))
                    .foregroundStyle(fill == pal.pill ? pal.pillInk : .white)
            )
            .overlay {
                if let pic {
                    if pic.logo {
                        // A logo: round like every sender picture, on the card colour.
                        Image(uiImage: pic.image).resizable().scaledToFit().padding(size * 0.18)
                            .frame(width: size, height: size)
                            .background(pal.card, in: Circle())
                            .clipShape(Circle())
                            .overlay(Circle().stroke(pal.faint, lineWidth: 1))
                    } else {
                        Image(uiImage: pic.image).resizable().scaledToFill().frame(width: size, height: size).clipShape(Circle())
                    }
                }
            }
            .task(id: email) {
                guard let email, fill == nil else { return }
                pic = await Avatars.shared.pic(for: email)
            }
    }

    /// "Sophie Martin" → SM, "Amazon" → A, "julien.terraz@…" → JT.
    static func initials(_ name: String) -> String {
        var s = name.trimmingCharacters(in: .whitespacesAndNewlines)
        if s.contains("@") && !s.contains(" ") { s = String(s.split(separator: "@").first ?? "") }
        let words = s.contains(" ") ? s.split(separator: " ") : s.split { $0 == "." || $0 == "_" || $0 == "-" }
        let letters = words.compactMap { $0.first { $0.isLetter || $0.isNumber } }.prefix(2)
        return letters.isEmpty ? "?" : String(letters).uppercased()
    }
}

extension String {
    /// HTML tags in what should be plain text.
    var looksLikeHTML: Bool {
        let low = prefix(4000).lowercased()
        return ["<div", "<table", "<html", "<p>", "<p ", "<br", "<span", "<td"].filter { low.contains($0) }.count >= 2
    }

    /// HTML as plain text: no style, script or comments, blocks end a line, tags go, common
    /// entities become their characters.
    var htmlStripped: String {
        var s = self
        for re in ["(?is)<(style|script|head)[^>]*>.*?</\\1>", "(?s)<!--.*?-->"] {
            s = s.replacingOccurrences(of: re, with: "", options: .regularExpression)
        }
        s = s.replacingOccurrences(of: "(?i)<br\\s*/?>", with: "\n", options: .regularExpression)
        // Every block, and every table cell, is a paragraph with an empty line around it: newsletters
        // are built of tables, and gluing their cells gives "accountIf this was you". `tidy` then
        // keeps one empty line at most.
        s = s.replacingOccurrences(of: "(?i)</?(p|div|tr|td|th|li|ul|ol|h[1-6]|table|tbody|blockquote|section|article|header|footer|center)(\\s[^>]*)?>", with: "\n\n", options: .regularExpression)
        s = s.replacingOccurrences(of: "(?i)<a\\s[^>]*href=\"(https?://[^\"]+)\"[^>]*>(.*?)</a>", with: "$2<$1>", options: .regularExpression)
        s = s.replacingOccurrences(of: "<(?!https?://)[^>]*>", with: "", options: .regularExpression)
        let entities = ["&nbsp;": " ", "&amp;": "&", "&lt;": "<", "&gt;": ">", "&quot;": "\"", "&#39;": "'", "&apos;": "'", "&rsquo;": "’", "&eacute;": "é", "&egrave;": "è", "&agrave;": "à", "&ccedil;": "ç", "&euro;": "€", "&zwnj;": "", "&#8203;": ""]
        for (k, v) in entities { s = s.replacingOccurrences(of: k, with: v) }
        // Numeric entities such as &#8217; or &#x2019;.
        return s.replacing(/&#(x?)([0-9a-fA-F]+);/) { m in
            guard let n = UInt32(m.output.2, radix: m.output.1.isEmpty ? 10 : 16), let c = Unicode.Scalar(n) else { return String(m.output.0) }
            return String(Character(c))
        }
    }

    /// Mail text without its empty space: lines made only of spaces (or invisible characters)
    /// count as empty, runs of empty lines become one, runs of spaces become one.
    var tidy: String {
        let invisible = CharacterSet(charactersIn: "\u{00A0}\u{200B}\u{200C}\u{200D}\u{2060}\u{FEFF}\u{034F}\u{00AD}").union(.whitespaces)
        var out: [String] = []
        for raw in replacingOccurrences(of: "\r\n", with: "\n").split(separator: "\n", omittingEmptySubsequences: false) {
            let line = raw.replacingOccurrences(of: "[ \\t\u{00A0}]{2,}", with: " ", options: .regularExpression)
                .trimmingCharacters(in: invisible)
            if line.isEmpty {
                if out.last?.isEmpty == false { out.append("") }
            } else {
                out.append(line)
            }
        }
        return out.joined(separator: "\n").trimmingCharacters(in: .whitespacesAndNewlines)
    }

    /// The text with its web addresses and mail addresses as links you can touch. Plain-text
    /// mail writes a link as "label<https://…>": the label becomes the link, the <…> goes.
    var linked: AttributedString {
        // "( https://… )" around an address: the brackets go, the address is shortened below.
        var plain = self
        var labelled: [(String, URL)] = []
        // Markdown links, as newsletters write their text part: "[^**Read Online**^](https://…)".
        // The words stay and become the link; the brackets, the ^ and the ** go.
        if let re = try? NSRegularExpression(pattern: "\\^?\\[([^\\]\\n]+)\\]\\((https?://[^)\\s]+)\\)\\^?") {
            let ns = plain as NSString
            for m in re.matches(in: plain, range: NSRange(location: 0, length: ns.length)).reversed() {
                let label = ns.substring(with: m.range(at: 1))
                    .replacingOccurrences(of: "[\\^*_]", with: "", options: .regularExpression)
                    .trimmingCharacters(in: .whitespaces)
                if let url = URL(string: ns.substring(with: m.range(at: 2))), !label.isEmpty { labelled.append((label, url)) }
                plain = (plain as NSString).replacingCharacters(in: m.range, with: label)
            }
        }
        // After the Markdown links, which need their brackets.
        plain = plain.replacingOccurrences(of: "\\(\\s*(https?://[^\\s)]+)\\s*\\)", with: "$1", options: .regularExpression)
        if let re = try? NSRegularExpression(pattern: "([^\\s<>]+)<(https?://[^>\\s]+)>") {
            let ns = plain as NSString
            for m in re.matches(in: plain, range: NSRange(location: 0, length: ns.length)).reversed() {
                let label = ns.substring(with: m.range(at: 1))
                if let url = URL(string: ns.substring(with: m.range(at: 2))) { labelled.append((label, url)) }
                plain = (plain as NSString).replacingCharacters(in: m.range, with: label)
            }
        }
        // Each address found becomes a link; a long web address shows as its site only
        // ("bnpparibas.com ↗"), the way the HTML hides it behind its words.
        var out = AttributedString()
        var at = plain.startIndex
        if let d = try? NSDataDetector(types: NSTextCheckingResult.CheckingType.link.rawValue) {
            for m in d.matches(in: plain, range: NSRange(plain.startIndex..., in: plain)) {
                guard let url = m.url, let r = Range(m.range, in: plain) else { continue }
                out += AttributedString(String(plain[at..<r.lowerBound]))
                let text = String(plain[r])
                var piece = AttributedString(text.count > 40 && url.host != nil ? Self.site(url) + " ↗" : text)
                piece.link = url
                out += piece
                at = r.upperBound
            }
        }
        out += AttributedString(String(plain[at...]))
        for (label, url) in labelled {
            if let r = out.range(of: label) { out[r].link = url }
        }
        return out
    }

    /// t3.messagerie.bnpparibas.com → bnpparibas.com
    static func site(_ url: URL) -> String {
        let parts = (url.host ?? "").split(separator: ".").map(String.init)
        guard parts.count > 2 else { return parts.joined(separator: ".") }
        let n = parts.count
        let take = parts[n - 1].count == 2 && ["co", "com", "org", "net", "gouv"].contains(parts[n - 2]) ? 3 : 2
        return parts[(n - take)...].joined(separator: ".")
    }

    /// The same number on every launch (Swift's hashValue changes per run).
    var stableHash: Int { unicodeScalars.reduce(5381) { ($0 &* 33) &+ Int($1.value) } }
}

/// The text with the searched words marked.
func highlighted(_ s: String, _ q: String, mark: Color) -> AttributedString {
    var a = AttributedString(s)
    for w in q.split(separator: " ") where !w.isEmpty {
        if let r = a.range(of: String(w), options: .caseInsensitive) { a[r].backgroundColor = mark }
    }
    return a
}

/// One line of a list, as in the mockup: unread dot, avatar, sender and time, subject, the start
/// of the text. Read mail: the sender in grey, the subject regular.
struct MailRow: View {
    @Environment(\.pal) private var pal
    let m: Mail
    var query = ""

    var body: some View {
        let mark = pal.dark ? Color(hex: 0x6B5418) : Color(hex: 0xFCE3A6)
        // Outside the Inbox (search finds every folder) the preview says where the mail is.
        let preview = m.folder == "inbox" ? m.preview : m.folder.capitalized + " · " + m.preview
        HStack(alignment: .top, spacing: 12) {
            AvatarView(name: m.listName, email: m.listAddr, size: 40, fill: m.folder == "spam" ? pal.muted : nil)
                .padding(.top, 4)
            VStack(alignment: .leading, spacing: 2) {
                HStack(alignment: .firstTextBaseline, spacing: 6) {
                    (Text(highlighted(m.listName, query, mark: mark))
                        + Text(m.count > 1 ? " · \(m.count)" : "").font(.system(size: 13)).foregroundStyle(pal.muted))
                        .font(.system(size: 15.5, weight: m.unread ? .semibold : .regular))
                        .foregroundStyle(m.unread ? pal.ink : pal.muted)
                        .lineLimit(1)
                    Spacer(minLength: 6)
                    if m.starred { Image(systemName: "star.fill").font(.system(size: 11)).foregroundStyle(pal.amber) }
                    Text(m.date.shortLabel).font(.system(size: 13)).monospacedDigit().foregroundStyle(pal.muted)
                }
                Text(highlighted(m.subject.isEmpty ? "(no subject)" : m.subject, query, mark: mark))
                    .font(.system(size: 15, weight: m.unread ? .medium : .regular))
                    .foregroundStyle(pal.ink)
                    .lineLimit(1)
                Text(highlighted(preview, query, mark: mark)).font(.system(size: 14)).foregroundStyle(pal.muted).lineLimit(1)
            }
        }
        .padding(.vertical, 12)
        .padding(.leading, 30)
        .padding(.trailing, 16)
        .overlay(alignment: .topLeading) {
            if m.unread { Circle().fill(pal.blue).frame(width: 8, height: 8).padding(.leading, 10).padding(.top, 32) }
        }
        .contentShape(Rectangle())
    }
}

/// Swipe left: archive. Swipe right: spam. A full swipe does it.
struct MailSwipes: ViewModifier {
    @Environment(\.pal) private var pal
    @Environment(Store.self) private var store
    @Environment(Session.self) private var session
    let m: Mail

    /// Swipe right: Archive and Spam on the left, one tap each (no full swipe, so no Spam by
    /// mistake). Swipe left: Read on the right (Unread on a read mail); the mail goes into Read.
    ///
    /// Every one of them takes the row out of the list it is in, so each says so (role
    /// .destructive): the List then slides the row out with the swipe, in one movement. Without it
    /// the swipe closed first, then the row vanished on a second, different animation, and the
    /// rows under it jumped up: the lag Targz saw (2026-12-31).
    func body(content: Content) -> some View {
        content
            .swipeActions(edge: .leading, allowsFullSwipe: false) {
                Button(role: m.folder == "archive" ? nil : .destructive) { store.archive(m, token: session.token) } label: { Label("Archive", systemImage: "archivebox") }.tint(pal.pill)
                Button(role: m.folder == "spam" ? nil : .destructive) { store.spam(m, token: session.token) } label: { Label("Spam", systemImage: "xmark.octagon") }.tint(pal.red)
            }
            .swipeActions(edge: .trailing, allowsFullSwipe: true) {
                Button(role: m.folder == "inbox" ? .destructive : nil) { withAnimation(Store.leaving) { store.setRead(m, m.unread, token: session.token) } } label: {
                    Label(m.unread ? "Read" : "Unread", systemImage: m.unread ? "checkmark" : "envelope.badge")
                }
                .tint(m.unread ? pal.green : pal.blue)
            }
    }
}

/// The Read and Archived folds at the bottom of the home, as the List rows they are. Read only
/// shows when it holds something; swipe it right to archive all of it, left to mark it all unread.
struct HomeFolds<Row: View>: View {
    @Environment(\.pal) private var pal
    @Environment(Store.self) private var store
    @Environment(Session.self) private var session
    let read: [Mail]
    let archived: [Mail]
    @Binding var readOpen: Bool
    @Binding var archivedOpen: Bool
    let radius: CGFloat
    let row: (Mail, _ last: Bool) -> Row

    var body: some View {
        if !read.isEmpty {
            head("checkmark", pal.green, "Read · \(read.count)", names(read), open: readOpen) { readOpen.toggle() }
                .listRowBackground(card(true, !readOpen))
                .swipeActions(edge: .leading, allowsFullSwipe: true) {
                    Button { withAnimation(.snappy) { readOpen = false; store.archiveAll(read, token: session.token) } } label: {
                        Label("Archive all", systemImage: "archivebox")
                    }
                    .tint(pal.pill)
                }
                .swipeActions(edge: .trailing, allowsFullSwipe: true) {
                    Button { withAnimation(.snappy) { readOpen = false; store.markAllUnread(read, token: session.token) } } label: {
                        Label("All unread", systemImage: "envelope.badge")
                    }
                    .tint(pal.blue)
                }
            if readOpen {
                ForEach(Array(read.enumerated()), id: \.element.id) { k, m in row(m, k == read.count - 1) }
            }
            if !archived.isEmpty { Color.clear.frame(height: 12).wideRow().listRowBackground(Color.clear) }
        }
        if !archived.isEmpty {
            head("archivebox", pal.ink, "Archived", names(archived), open: archivedOpen) { archivedOpen.toggle() }
                .listRowBackground(card(true, !archivedOpen))
            if archivedOpen {
                ForEach(Array(archived.enumerated()), id: \.element.id) { k, m in row(m, k == archived.count - 1) }
            }
        }
    }

    private func names(_ ms: [Mail]) -> String {
        let who = Array(NSOrderedSet(array: ms.map(\.who))) as? [String] ?? []
        return who.count > 2 ? "\(who[0]), \(who[1]) and \(who.count - 2) more" : who.joined(separator: ", ")
    }

    private func head(_ icon: String, _ c: Color, _ title: String, _ sub: String, open: Bool, _ tap: @escaping () -> Void) -> some View {
        Button { withAnimation(.snappy) { tap() } } label: {
            HStack(spacing: 10) {
                Image(systemName: icon).font(.system(size: 14, weight: .semibold)).foregroundStyle(c).frame(width: 18)
                Text(title).font(.system(size: 15.5, weight: .semibold)).foregroundStyle(pal.ink)
                Text(sub).font(.system(size: 14)).foregroundStyle(pal.muted).lineLimit(1)
                Spacer()
                Image(systemName: "chevron.down").font(.system(size: 12, weight: .semibold)).foregroundStyle(pal.muted)
                    .frame(width: 16).rotationEffect(.degrees(open ? 180 : 0))
            }
            .padding(.horizontal, 16).frame(height: 52).contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .wideRow()
    }

    private func card(_ first: Bool, _ last: Bool) -> some View {
        UnevenRoundedRectangle(topLeadingRadius: first ? radius : 0, bottomLeadingRadius: last ? radius : 0,
                               bottomTrailingRadius: last ? radius : 0, topTrailingRadius: first ? radius : 0)
            .fill(pal.card)
    }
}

/// The empty room between the new mail and the folds, so the folds sit at the bottom of the
/// screen while there is room, and scroll away under the tabs when the new mail fills it.
struct DockSpace: View {
    let height: CGFloat
    var body: some View {
        Color.clear.frame(height: max(0, height)).wideRow().listRowBackground(Color.clear)
    }
}

extension View {
    /// Keep `space` the height that makes the List's content exactly fill the screen.
    func docking(_ space: Binding<CGFloat>) -> some View {
        onScrollGeometryChange(for: CGFloat.self) { g in
            g.containerSize.height - g.contentInsets.top - g.contentInsets.bottom - g.contentSize.height
        } action: { _, free in
            let next = max(0, space.wrappedValue + free)
            if abs(next - space.wrappedValue) > 0.5 { space.wrappedValue = next }
        }
    }
}

/// The toast at the bottom: what just happened, and Undo.
struct ToastView: View {
    @Environment(\.pal) private var pal
    let toast: Toast
    let close: () -> Void

    var body: some View {
        HStack(spacing: 16) {
            Text(toast.text).font(.system(size: 14.5))
            if let undo = toast.undo {
                Button("Undo") { undo(); close() }.fontWeight(.semibold).foregroundStyle(pal.dark ? pal.rust : Color(hex: 0xFFB59F))
            }
        }
        .foregroundStyle(pal.pillInk)
        .padding(.vertical, 12)
        .padding(.leading, 18)
        .padding(.trailing, toast.undo == nil ? 18 : 14)
        .background(pal.pill, in: Capsule())
        .shadow(color: .black.opacity(0.25), radius: 15, y: 10)
    }
}

/// Where a list goes when it is empty.
struct EmptyState: View {
    @Environment(\.pal) private var pal
    let icon: String
    let title: String
    let text: String

    var body: some View {
        VStack(spacing: 6) {
            Image(systemName: icon).font(.system(size: 26)).foregroundStyle(pal.ink)
                .frame(width: 64, height: 64).background(pal.soft, in: RoundedRectangle(cornerRadius: 22)).padding(.bottom, 10)
            Text(title).font(.system(size: 17, weight: .semibold)).foregroundStyle(pal.ink)
            Text(text).font(.system(size: 15)).foregroundStyle(pal.muted).multilineTextAlignment(.center)
        }
        .padding(.horizontal, 34)
        .padding(.vertical, 70)
        .frame(maxWidth: .infinity)
    }
}

/// A grouped white card of rows, as in Settings.
struct Group2<C: View>: View {
    @Environment(\.pal) private var pal
    @ViewBuilder let content: C
    var body: some View {
        VStack(spacing: 0) { content }
            .background(pal.card, in: RoundedRectangle(cornerRadius: 26))
            .padding(.horizontal, 12)
    }
}

struct SectionHead: View {
    @Environment(\.pal) private var pal
    let text: String
    var body: some View {
        Text(text).font(.system(size: 13, weight: .semibold)).foregroundStyle(pal.muted)
            .frame(maxWidth: .infinity, alignment: .leading).padding(.horizontal, 26).padding(.top, 22).padding(.bottom, 9)
    }
}

struct Note: View {
    @Environment(\.pal) private var pal
    let text: String
    var body: some View {
        Text(text).font(.system(size: 13)).foregroundStyle(pal.muted).lineSpacing(2)
            .frame(maxWidth: .infinity, alignment: .leading).padding(.horizontal, 26).padding(.top, 10)
    }
}

/// A Settings row: coloured icon, title, detail, value, chevron.
struct Cell: View {
    @Environment(\.pal) private var pal
    let icon: String
    let tint: Color
    let bg: Color
    let title: String
    var detail: String?
    var value: String?
    var chevron = true
    var dot = false

    var body: some View {
        HStack(spacing: 14) {
            Image(systemName: icon).font(.system(size: 17, weight: .medium)).foregroundStyle(tint)
                .frame(width: 38, height: 38).background(bg, in: RoundedRectangle(cornerRadius: 12))
            VStack(alignment: .leading, spacing: 2) {
                Text(title).font(.system(size: 16.5)).foregroundStyle(pal.ink)
                if let detail {
                    HStack(spacing: 6) {
                        if dot { Circle().fill(Color(hex: 0x34A853)).frame(width: 7, height: 7) }
                        Text(detail).font(.system(size: 13)).foregroundStyle(pal.muted)
                    }
                }
            }
            Spacer(minLength: 8)
            if let value { Text(value).font(.system(size: 15)).foregroundStyle(pal.muted) }
            if chevron { Image(systemName: "chevron.right").font(.system(size: 13, weight: .semibold)).foregroundStyle(pal.muted.opacity(0.6)) }
        }
        .padding(.horizontal, 18)
        .padding(.vertical, 12)
        .contentShape(Rectangle())
    }
}

struct Hairline: View {
    @Environment(\.pal) private var pal
    var inset: CGFloat = 70
    var body: some View { Rectangle().fill(pal.faint).frame(height: 1).padding(.leading, inset).padding(.trailing, 18) }
}
