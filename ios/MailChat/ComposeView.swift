import SwiftUI

/// A new message or a reply: To with suggestions, From, subject, text, and the From mailbox's signature.
struct ComposeView: View {
    @Environment(Session.self) private var session
    @Environment(Store.self) private var store
    @Environment(\.pal) private var pal
    @Environment(\.dismiss) private var dismiss
    @State var draft: Draft
    @State private var toText = ""
    @State private var pickFrom = false
    @State private var sending = false
    @State private var discard = false
    @FocusState private var focus: Field?

    private enum Field { case to, subject, body }

    private var from: API.Mailbox? { store.mailboxes.first { $0.id == draft.mailbox } ?? store.mailboxes.first }

    private var suggestions: [Contact] {
        let q = toText.lowercased().trimmingCharacters(in: .whitespaces)
        guard !q.isEmpty else { return [] }
        return store.contacts.filter { ($0.name + " " + $0.addr).lowercased().contains(q) && !draft.to.map(\.addr).contains($0.addr) }
            .prefix(4).map { Contact(name: $0.name, addr: $0.addr) }
    }

    var body: some View {
        VStack(spacing: 0) {
            HStack {
                RoundButton(icon: "xmark") {
                    if draft.body.isEmpty && (draft.isReply || draft.to.isEmpty) { dismiss() } else { discard = true }
                }
                Spacer()
                Text(draft.isReply ? "Reply" : "New Message").font(.system(size: 17, weight: .semibold)).foregroundStyle(pal.ink)
                Spacer()
                RoundButton(icon: "paperclip") { store.toast = Toast(text: "Attachments come later") }
            }
            .padding(.horizontal, 16).padding(.top, 8).padding(.bottom, 8)

            ScrollView {
                VStack(alignment: .leading, spacing: 0) {
                    row("To") {
                        FlowChips(contacts: draft.to) { c in draft.to.removeAll { $0 == c } }
                        TextField(draft.to.isEmpty ? "Name or email" : "", text: $toText)
                            .font(.system(size: 16.5)).focused($focus, equals: .to)
                            .keyboardType(.emailAddress).textInputAutocapitalization(.never).autocorrectionDisabled()
                            .onSubmit(addTyped)
                    }
                    if !suggestions.isEmpty {
                        VStack(spacing: 0) {
                            ForEach(suggestions, id: \.addr) { c in
                                Button { draft.to.append(c); toText = "" } label: {
                                    HStack(spacing: 12) {
                                        AvatarView(name: c.name, email: c.addr, size: 30)
                                        VStack(alignment: .leading, spacing: 1) {
                                            Text(c.name).font(.system(size: 15.5)).foregroundStyle(pal.ink)
                                            Text(c.addr).font(.system(size: 13)).foregroundStyle(pal.muted)
                                        }
                                        Spacer()
                                    }
                                    .padding(.horizontal, 16).padding(.vertical, 10).contentShape(Rectangle())
                                }
                                .buttonStyle(.plain)
                            }
                        }
                        .background(pal.card, in: RoundedRectangle(cornerRadius: 22)).cardShadow(pal)
                        .padding(.horizontal, 16).padding(.vertical, 8)
                    }
                    row("From") {
                        Button { pickFrom = true } label: {
                            HStack(spacing: 7) {
                                if let from { RoundedRectangle(cornerRadius: 3).fill(store.color(from.id)).frame(width: 10, height: 10) }
                                Text(from?.email ?? "").font(.system(size: 15.5)).foregroundStyle(pal.ink)
                                Image(systemName: "chevron.down").font(.system(size: 11, weight: .semibold)).foregroundStyle(pal.muted)
                            }
                        }
                    }
                    TextField("Subject", text: $draft.subject, axis: .vertical)
                        .font(.system(size: 23, weight: .bold)).focused($focus, equals: .subject)
                        .padding(.horizontal, 24).padding(.top, 18).padding(.bottom, 4)
                    TextField("What do you want to say?", text: $draft.body, axis: .vertical)
                        .font(.system(size: 16.5)).lineSpacing(4).lineLimit(6...)
                        .focused($focus, equals: .body)
                        .padding(.horizontal, 24).padding(.vertical, 8)
                    if let from, let sig = store.signatures[from.email], !sig.isEmpty {
                        VStack(alignment: .leading, spacing: 6) {
                            Text("SIGNATURE · \(sig.styleName.uppercased())").font(.system(size: 11.5, weight: .semibold)).foregroundStyle(pal.muted).kerning(0.5)
                            Text(sig.rendered).font(.system(size: 14.5)).foregroundStyle(pal.ink).tint(pal.blue)
                        }
                        .padding(.top, 14)
                        .overlay(alignment: .top) { Rectangle().fill(pal.faint).frame(height: 1) }
                        .padding(.horizontal, 24).padding(.top, 10)
                    }
                }
                .padding(.bottom, 110)
            }
            .scrollDismissesKeyboard(.interactively)
        }
        .background(pal.paper.ignoresSafeArea())
        .safeAreaInset(edge: .bottom) {
            PillButton(title: sending ? "Sending…" : "Send", icon: "paperplane", height: 60) { send() }
                .disabled(draft.to.isEmpty && toText.isEmpty || sending)
                .opacity(draft.to.isEmpty && toText.isEmpty ? 0.35 : 1)
                .padding(.horizontal, 12).padding(.bottom, 4)
        }
        .confirmationDialog("Send from", isPresented: $pickFrom) {
            ForEach(store.mailboxes) { b in Button(b.email) { draft.mailbox = b.id } }
        }
        .confirmationDialog("Discard this message?", isPresented: $discard, titleVisibility: .visible) {
            Button("Discard", role: .destructive) { dismiss() }
        }
        .onAppear { focus = draft.isReply ? .body : .to }
    }

    private func row<C: View>(_ label: String, @ViewBuilder _ content: () -> C) -> some View {
        HStack(alignment: .center, spacing: 10) {
            Text(label).font(.system(size: 16.5)).foregroundStyle(pal.muted).frame(width: 44, alignment: .leading)
            content()
            Spacer(minLength: 0)
        }
        .padding(.horizontal, 24).frame(minHeight: 56)
        .overlay(alignment: .bottom) { Rectangle().fill(pal.faint).frame(height: 1).padding(.horizontal, 24) }
    }

    private func addTyped() {
        let t = toText.trimmingCharacters(in: .whitespaces)
        guard t.contains("@") else { return }
        draft.to.append(Contact(name: t, addr: t))
        toText = ""
    }

    private func send() {
        addTyped()
        guard let token = session.token, let from else { return }
        var text = draft.body
        if let sig = store.signatures[from.email], !sig.isEmpty { text += "\n\n" + String(sig.rendered.characters) }
        sending = true
        Task {
            do {
                try await API.send(token: token, mailbox: from.id, to: draft.to.map(\.addr), subject: draft.subject, body: text)
                store.toast = Toast(text: "Sent from \(from.email)")
                dismiss()
            } catch {
                store.toast = Toast(text: (error as? API.Failure)?.status == 404 ? "Sending isn't on the Lofimail server yet" : error.localizedDescription)
            }
            sending = false
        }
    }
}

/// The To chips, each with its ×.
struct FlowChips: View {
    @Environment(\.pal) private var pal
    let contacts: [Contact]
    let remove: (Contact) -> Void

    var body: some View {
        ForEach(contacts, id: \.addr) { c in
            HStack(spacing: 7) {
                AvatarView(name: c.name, email: c.addr, size: 26)
                Text(c.name).font(.system(size: 15)).foregroundStyle(pal.ink).lineLimit(1)
                Button { remove(c) } label: { Image(systemName: "xmark").font(.system(size: 11, weight: .bold)).foregroundStyle(pal.muted) }
            }
            .padding(.leading, 5).padding(.trailing, 10).padding(.vertical, 5)
            .background(pal.card, in: Capsule()).cardShadow(pal)
        }
    }
}
