import PhotosUI
import SwiftUI
import UniformTypeIdentifiers

/// A new message or a reply, as in the mockup: Cancel, the title and Send on top; From, To (with
/// Cc and Bcc behind "Cc Bcc") and Subject in one card with the text, the signature and the
/// attached files; Attach, Bold and Link at the bottom. Names typed in To, Cc or Bcc bring a
/// floating card of senders. Cancel keeps what was written in Drafts.
struct ComposeView: View {
    @Environment(Session.self) private var session
    @Environment(Store.self) private var store
    @Environment(\.pal) private var pal
    @Environment(\.dismiss) private var dismiss
    @State var draft: Draft
    @State private var toText = ""
    @State private var ccText = ""
    @State private var bccText = ""
    @State private var copies = false
    @State private var pickFrom = false
    @State private var sending = false
    /// The draft as it opened: Cancel saves only when something changed.
    @State private var opened = ""
    @State private var attaching = false
    @State private var pickingFile = false
    @State private var pickingPhoto = false
    @State private var photos: [PhotosPickerItem] = []
    /// Where the cursor is in the text, for Bold and Link.
    @State private var selection: TextSelection?
    @FocusState private var focus: Field?

    private enum Field { case to, cc, bcc, subject, body }

    private var from: API.Mailbox? { store.mailboxes.first { $0.id == draft.mailbox } ?? store.mailboxes.first }

    private var canSend: Bool { !(draft.to.isEmpty && toText.trimmingCharacters(in: .whitespaces).isEmpty) && !sending }

    /// Senders whose name or address has what is typed, not already on the message.
    private func suggestions(_ typed: String) -> [Contact] {
        let q = typed.lowercased().trimmingCharacters(in: .whitespaces)
        guard !q.isEmpty else { return [] }
        let taken = Set((draft.to + draft.cc + draft.bcc).map { $0.addr.lowercased() })
        return Array(store.contacts.filter { ($0.name + " " + $0.addr).lowercased().contains(q) && !taken.contains($0.addr.lowercased()) }.prefix(4))
    }

    var body: some View {
        VStack(spacing: 0) {
            ZStack {
                Text(draft.isReply ? "Reply" : "New Message").font(.system(size: 17, weight: .semibold)).foregroundStyle(pal.ink)
                HStack {
                    Button("Cancel") { cancel() }
                        .font(.system(size: 16)).foregroundStyle(pal.ink)
                        .disabled(sending)
                    Spacer()
                    RoundButton(icon: "paperplane", dark: true) { send() }
                        .disabled(!canSend)
                        .opacity(canSend ? 1 : 0.35)
                        .accessibilityLabel("Send")
                }
            }
            .frame(height: 44)
            .padding(.horizontal, 16).padding(.top, 8).padding(.bottom, 14)

            ScrollView {
                VStack(alignment: .leading, spacing: 0) {
                    row("From") {
                        Button { pickFrom = true } label: {
                            HStack {
                                Text(from?.email ?? "").font(.system(size: 15.5)).foregroundStyle(pal.ink).lineLimit(1)
                                Spacer()
                                Image(systemName: "chevron.down").font(.system(size: 11, weight: .semibold)).foregroundStyle(pal.muted).frame(width: 14)
                            }
                            .contentShape(Rectangle())
                        }
                        .buttonStyle(.plain)
                    }
                    people("To", $draft.to, $toText, .to)
                    if copies {
                        people("Cc", $draft.cc, $ccText, .cc)
                        people("Bcc", $draft.bcc, $bccText, .bcc)
                    }
                    row("Subject") {
                        TextField("", text: $draft.subject).font(.system(size: 15.5)).foregroundStyle(pal.ink).focused($focus, equals: .subject)
                    }
                    VStack(alignment: .leading, spacing: 14) {
                        TextField("", text: $draft.body, selection: $selection, axis: .vertical)
                            .font(.system(size: 15.5)).lineSpacing(4).lineLimit(6...)
                            .foregroundStyle(pal.ink)
                            .focused($focus, equals: .body)
                        if let from, let sig = store.signatures[from.email], !sig.isEmpty {
                            Text(String(sig.rendered.characters)).font(.system(size: 13.5)).foregroundStyle(pal.muted)
                        }
                        if !draft.files.isEmpty {
                            Flow(spacing: 8) {
                                ForEach(draft.files) { f in fileChip(f) }
                            }
                        }
                    }
                    .padding(.horizontal, 16).padding(.top, 14).padding(.bottom, 16)
                }
                .background(pal.card, in: RoundedRectangle(cornerRadius: 22))
                .cardShadow(pal)
                .padding(.horizontal, 16)
                .padding(.bottom, 90)
            }
            .scrollDismissesKeyboard(.interactively)
        }
        .background(pal.paper.ignoresSafeArea())
        .safeAreaInset(edge: .bottom) { tools }
        .confirmationDialog("Send from", isPresented: $pickFrom) {
            ForEach(store.mailboxes) { b in Button(b.email) { draft.mailbox = b.id } }
        }
        .confirmationDialog("Attach", isPresented: $attaching) {
            Button("Photo Library") { pickingPhoto = true }
            Button("Files") { pickingFile = true }
        }
        .fileImporter(isPresented: $pickingFile, allowedContentTypes: [.item], allowsMultipleSelection: true) { result in
            guard case let .success(urls) = result else { return }
            for url in urls { attachFile(url) }
        }
        .photosPicker(isPresented: $pickingPhoto, selection: $photos, matching: .images)
        .onChange(of: photos) { _, items in
            guard !items.isEmpty else { return }
            photos = []
            Task {
                for (i, item) in items.enumerated() {
                    guard let data = try? await item.loadTransferable(type: Data.self) else { continue }
                    let type = item.supportedContentTypes.first ?? .jpeg
                    let name = "Photo\(items.count > 1 ? " \(i + 1)" : "").\(type.preferredFilenameExtension ?? "jpg")"
                    draft.files.append(Draft.File(name: name, mime: type.preferredMIMEType ?? "image/jpeg", data: data))
                }
            }
        }
        .onAppear {
            focus = draft.isReply ? .body : .to
            opened = fingerprint
        }
    }

    /// One line of the card: its grey label, then what it holds, a line under it.
    private func row<C: View>(_ label: String, @ViewBuilder _ content: () -> C) -> some View {
        HStack(alignment: .center, spacing: 10) {
            Text(label).font(.system(size: 15)).foregroundStyle(pal.muted)
            content()
        }
        .padding(.horizontal, 16).frame(minHeight: 49)
        .overlay(alignment: .bottom) { Rectangle().fill(pal.faint).frame(height: 1).offset(y: 1) }
        .padding(.bottom, 1)
    }

    /// To, Cc or Bcc: blue chips, the field, and the floating card of senders under it.
    private func people(_ label: String, _ list: Binding<[Contact]>, _ typed: Binding<String>, _ field: Field) -> some View {
        let found = focus == field ? suggestions(typed.wrappedValue) : []
        return HStack(alignment: .top, spacing: 10) {
            Text(label).font(.system(size: 15)).foregroundStyle(pal.muted).padding(.top, 15)
            Flow(spacing: 6, fillLast: true) {
                ForEach(list.wrappedValue, id: \.addr) { c in chip(c) { list.wrappedValue.removeAll { $0 == c } } }
                TextField("", text: typed)
                    .font(.system(size: 15.5)).foregroundStyle(pal.ink).focused($focus, equals: field)
                    .keyboardType(.emailAddress).textInputAutocapitalization(.never).autocorrectionDisabled()
                    .frame(minHeight: 26)
                    .onSubmit { add(typed, to: list) }
            }
            .padding(.vertical, 11)
            if field == .to && !copies {
                Button("Cc Bcc") { withAnimation(.snappy) { copies = true } }
                    .font(.system(size: 14, weight: .medium)).foregroundStyle(pal.muted)
                    .padding(.top, 16)
            }
        }
        .padding(.horizontal, 16).frame(minHeight: 49)
        .overlay(alignment: .bottom) { Rectangle().fill(pal.faint).frame(height: 1).offset(y: 1) }
        .padding(.bottom, 1)
        .overlay(alignment: .bottom) {
            if !found.isEmpty {
                suggestionCard(found) { c in
                    list.wrappedValue.append(c)
                    typed.wrappedValue = ""
                }
                .alignmentGuide(.bottom) { d in d[.top] - 2 }
                .padding(.horizontal, 16)
            }
        }
        .zIndex(1)
    }

    /// The senders matching what is typed, in a card floating over the form.
    private func suggestionCard(_ found: [Contact], pick: @escaping (Contact) -> Void) -> some View {
        VStack(spacing: 0) {
            ForEach(found, id: \.addr) { c in
                Button { pick(c) } label: {
                    HStack(spacing: 12) {
                        AvatarView(name: c.name, email: c.addr, size: 34)
                        VStack(alignment: .leading, spacing: 0) {
                            Text(c.name).font(.system(size: 15.5, weight: .semibold)).foregroundStyle(pal.ink).lineLimit(1)
                            Text(c.addr).font(.system(size: 13)).foregroundStyle(pal.muted).lineLimit(1)
                        }
                        Spacer(minLength: 0)
                    }
                    .padding(.horizontal, 14).frame(height: 50).contentShape(Rectangle())
                }
                .buttonStyle(.plain)
            }
        }
        .padding(.vertical, 6)
        .background(pal.card, in: RoundedRectangle(cornerRadius: 18))
        .menuShadow(pal)
    }

    /// A person on the message: their name on blue, and × to take them off.
    private func chip(_ c: Contact, remove: @escaping () -> Void) -> some View {
        HStack(spacing: 6) {
            Text(c.name).font(.system(size: 14, weight: .medium)).lineLimit(1)
            Button(action: remove) { Image(systemName: "xmark").font(.system(size: 10, weight: .bold)).frame(width: 12, height: 12) }
                .buttonStyle(.plain)
                .accessibilityLabel("Remove \(c.name)")
        }
        .foregroundStyle(pal.blue)
        .padding(.leading, 10).padding(.trailing, 8).frame(height: 26)
        .background(pal.blueBg, in: Capsule())
    }

    /// An attached file: "name · size" and ×.
    private func fileChip(_ f: Draft.File) -> some View {
        HStack(spacing: 8) {
            Image(systemName: "doc").font(.system(size: 13)).foregroundStyle(pal.rust).frame(width: 16)
            Text("\(f.name) · \(ByteCountFormatter.string(fromByteCount: Int64(f.data.count), countStyle: .file))")
                .font(.system(size: 13.5, weight: .medium)).lineLimit(1)
            Button { draft.files.removeAll { $0.id == f.id } } label: {
                Image(systemName: "xmark").font(.system(size: 10, weight: .bold)).foregroundStyle(pal.muted).frame(width: 12, height: 12)
            }
            .buttonStyle(.plain)
        }
        .foregroundStyle(pal.ink)
        .padding(.leading, 12).padding(.trailing, 10).frame(height: 32)
        .background(pal.soft, in: RoundedRectangle(cornerRadius: 12))
    }

    /// Attach, Bold, Link.
    private var tools: some View {
        HStack(spacing: 10) {
            Button { attaching = true } label: {
                HStack(spacing: 8) {
                    Image(systemName: "paperclip").font(.system(size: 16, weight: .medium))
                    Text("Attach").font(.system(size: 15.5, weight: .semibold))
                }
                .foregroundStyle(pal.ink)
                .padding(.horizontal, 20).frame(height: 48)
                .background(pal.card, in: Capsule()).cardShadow(pal)
            }
            .buttonStyle(Press())
            RoundButton(icon: "bold", size: 48) { wrap("**", "**") }.accessibilityLabel("Bold")
            RoundButton(icon: "link", size: 48) { wrap("[", "](https://)") }.accessibilityLabel("Link")
            Spacer()
        }
        .padding(.horizontal, 16)
    }

    /// Put marks around the selected words, or at the end. Sending turns them into HTML.
    private func wrap(_ open: String, _ close: String) {
        if case let .selection(r)? = selection?.indices, r.lowerBound >= draft.body.startIndex, r.upperBound <= draft.body.endIndex {
            draft.body.replaceSubrange(r, with: open + draft.body[r] + close)
        } else {
            draft.body += open + close
        }
        selection = nil
        focus = .body
    }

    private func attachFile(_ url: URL) {
        let scoped = url.startAccessingSecurityScopedResource()
        defer { if scoped { url.stopAccessingSecurityScopedResource() } }
        guard let data = try? Data(contentsOf: url) else {
            store.toast = Toast(text: "Couldn't read \(url.lastPathComponent)")
            return
        }
        let mime = UTType(filenameExtension: url.pathExtension)?.preferredMIMEType ?? "application/octet-stream"
        draft.files.append(Draft.File(name: url.lastPathComponent, mime: mime, data: data))
    }

    /// What is typed in To, Cc or Bcc becomes a chip when it is an address.
    private func add(_ typed: Binding<String>, to list: Binding<[Contact]>) {
        let t = typed.wrappedValue.trimmingCharacters(in: .whitespaces)
        guard t.contains("@") else { return }
        list.wrappedValue.append(Contact(name: t, addr: t))
        typed.wrappedValue = ""
    }

    /// Everything written, to tell whether Cancel has something to keep.
    private var fingerprint: String {
        let people = [draft.to, draft.cc, draft.bcc].map { $0.map(\.addr).joined(separator: ",") }
        return (people + [toText, ccText, bccText, draft.subject, draft.body] + draft.files.map(\.id.uuidString)).joined(separator: "\u{1}")
    }

    /// The mail for the server. Sending adds the signature and, with **bold** or [links](…), an
    /// HTML part; a draft keeps the text as typed, marks and all, so it opens again the same.
    private func outgoing(_ from: API.Mailbox, sending: Bool) -> API.Outgoing {
        var o = API.Outgoing(mailbox: from.id, to: draft.to.map(\.addr), cc: draft.cc.map(\.addr), bcc: draft.bcc.map(\.addr), subject: draft.subject)
        o.attachments = draft.files.map { API.Outgoing.File(name: $0.name, mime: $0.mime, data: $0.data.base64EncodedString()) }
        o.in_reply_to = draft.inReplyTo
        guard sending else {
            o.text = draft.body
            return o
        }
        let sig = store.signatures[from.email].flatMap { $0.isEmpty ? nil : String($0.rendered.characters) }
        o.text = Rich.plain(draft.body) + (sig.map { "\n\n" + $0 } ?? "")
        if Rich.has(draft.body) { o.html = Rich.html(draft.body, signature: sig) }
        return o
    }

    private func send() {
        add($toText, to: $draft.to)
        add($ccText, to: $draft.cc)
        add($bccText, to: $draft.bcc)
        guard let token = session.token, let from else { return }
        let mail = outgoing(from, sending: true)
        sending = true
        Task {
            do {
                try await API.send(token: token, mail)
                if let old = draft.replaces { await store.dropDraft(old, token: token) }
                store.toast = Toast(text: "Sent from \(from.email)")
                dismiss()
            } catch {
                store.toast = Toast(text: error.localizedDescription)
            }
            sending = false
        }
    }

    /// Close; anything written goes to Drafts first. If that fails, Compose stays open.
    private func cancel() {
        guard fingerprint != opened, let token = session.token, let from else {
            dismiss()
            return
        }
        add($toText, to: $draft.to)
        add($ccText, to: $draft.cc)
        add($bccText, to: $draft.bcc)
        let mail = outgoing(from, sending: false)
        sending = true
        Task {
            do {
                try await API.saveDraft(token: token, mail)
                if let old = draft.replaces { await store.dropDraft(old, token: token) }
                store.toast = Toast(text: "Saved to Drafts")
                dismiss()
                await store.loadCounts(token: token)
                if store.folder == "drafts" { await store.loadFolder(token: token) }
            } catch {
                store.toast = Toast(text: "Couldn't save the draft: \(error.localizedDescription)")
            }
            sending = false
        }
    }
}

/// The two marks Bold and Link put in the text: **bold** and [words](https://…).
enum Rich {
    private static let bold = try! NSRegularExpression(pattern: #"\*\*(.+?)\*\*"#)
    private static let link = try! NSRegularExpression(pattern: #"\[([^\]\n]+)\]\(((?:https?://|mailto:)[^)\s]+)\)"#)

    /// The text has a mark to turn into HTML.
    static func has(_ s: String) -> Bool {
        let all = NSRange(s.startIndex..., in: s)
        return bold.firstMatch(in: s, range: all) != nil || link.firstMatch(in: s, range: all) != nil
    }

    /// The text part: bold without its stars, a link as "words (address)".
    static func plain(_ s: String) -> String {
        var t = bold.stringByReplacingMatches(in: s, range: NSRange(s.startIndex..., in: s), withTemplate: "$1")
        t = link.stringByReplacingMatches(in: t, range: NSRange(t.startIndex..., in: t), withTemplate: "$1 ($2)")
        return t
    }

    /// The HTML part: the text made safe, the marks as <b> and <a>, lines as <br>, then the signature.
    static func html(_ s: String, signature: String?) -> String {
        func esc(_ x: String) -> String {
            x.replacingOccurrences(of: "&", with: "&amp;").replacingOccurrences(of: "<", with: "&lt;")
                .replacingOccurrences(of: ">", with: "&gt;").replacingOccurrences(of: "\"", with: "&quot;")
        }
        var t = esc(s)
        t = bold.stringByReplacingMatches(in: t, range: NSRange(t.startIndex..., in: t), withTemplate: "<b>$1</b>")
        t = link.stringByReplacingMatches(in: t, range: NSRange(t.startIndex..., in: t), withTemplate: "<a href=\"$2\">$1</a>")
        if let signature { t += "\n\n" + esc(signature) }
        t = t.replacingOccurrences(of: "\r\n", with: "\n").replacingOccurrences(of: "\n", with: "<br>")
        return "<div style=\"font-family:-apple-system,Helvetica,Arial,sans-serif\">\(t)</div>"
    }
}
