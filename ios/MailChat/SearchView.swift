import SwiftUI

/// Search or command, as in the mockup: Back and the field on one line, then the commands that
/// match what is typed (the Mac's ⌘K list), then the mail of every mailbox and folder with the
/// words marked, as the server finds it.
struct SearchView: View {
    @Environment(Session.self) private var session
    @Environment(Store.self) private var store
    @Environment(Router.self) private var router
    @Environment(\.pal) private var pal
    @Environment(\.dismiss) private var dismiss
    @State private var q = ""
    /// What the server found for `found` (the words asked).
    @State private var results: [Mail] = []
    @State private var found = ""
    @FocusState private var focused: Bool

    /// One command: its icon, its label (the Mac's), what it does.
    private struct Command: Identifiable {
        var id: String { title }
        let icon: String
        let title: String
        let run: () -> Void
    }

    /// The Mac's commands that make sense here. Those about the current mail need one opened.
    private var commands: [Command] {
        let current = router.current.flatMap { store.mail($0) }
        var all = [Command(icon: "square.and.pencil", title: "Compose") { router.draft = Draft(mailbox: store.only ?? store.mailboxes.first?.id) }]
        if let m = current {
            all.append(Command(icon: "arrowshape.turn.up.left", title: "Reply to current message") { router.reply(to: m) })
            all.append(Command(icon: "archivebox", title: "Archive current message") { store.archive(m, token: session.token) })
        }
        all += [
            Command(icon: "checkmark", title: "Mark all as read") {
                let list = store.everything
                if list.contains(where: \.unread) { store.markAllRead(list, token: session.token) } else { store.toast = Toast(text: "Everything is already read") }
            },
            Command(icon: "arrow.clockwise", title: "Refresh now") {
                Task {
                    guard let t = session.token else { return }
                    try? await API.syncNow(token: t)
                    try? await store.load(token: t)
                }
            },
            Command(icon: "tag", title: "Reclassify All Mail") { store.toast = Toast(text: "Reclassified all mail · \(store.reclassify()) changed") },
            Command(icon: "gearshape", title: "Settings") { router.path.append(Route.settings) },
        ]
        let words = q.lowercased().split(separator: " ").map(String.init)
        return all.filter { c in words.allSatisfy(c.title.lowercased().contains) }
    }

    var body: some View {
        let cmds = commands
        // Still waiting for the server: no "No results" yet, and not the last search's mail either,
        // which stayed on screen under the new words (Targz, 2026-12-31).
        let waiting = found != q.trimmingCharacters(in: .whitespaces)
        let hits = waiting ? [] : results.compactMap(store.current)
        VStack(spacing: 0) {
            HStack(spacing: 10) {
                RoundButton(icon: "chevron.left") { dismiss() }
                HStack(spacing: 10) {
                    Image(systemName: "magnifyingglass").font(.system(size: 15, weight: .medium)).foregroundStyle(pal.muted).frame(width: 18)
                    TextField("Search or command", text: $q)
                        .font(.system(size: 16)).foregroundStyle(pal.ink).focused($focused).submitLabel(.search)
                        .autocorrectionDisabled().textInputAutocapitalization(.never)
                    if !q.isEmpty {
                        Button { q = "" } label: {
                            Image(systemName: "xmark").font(.system(size: 12, weight: .semibold)).foregroundStyle(pal.muted).frame(width: 14, height: 14)
                        }
                        .accessibilityLabel("Clear")
                    }
                }
                .padding(.leading, 16).padding(.trailing, 14).frame(height: 44)
                .background(pal.card, in: Capsule()).cardShadow(pal)
            }
            .padding(.horizontal, 16).padding(.top, 8).padding(.bottom, 14)

            List {
                if !cmds.isEmpty {
                    head("Commands")
                    ForEach(Array(cmds.enumerated()), id: \.element.id) { k, c in
                        Button {
                            // Back to the home first, so what the command opens comes on top of it.
                            if !router.path.isEmpty { router.path.removeLast() }
                            c.run()
                        } label: { PlainRow(icon: c.icon, title: c.title, chevron: false) }
                            .buttonStyle(.plain)
                            .padding(.top, k == 0 ? 4 : 0).padding(.bottom, k == cmds.count - 1 ? 4 : 0)
                            .wideRow().listRowBackground(ListCard(first: k == 0, last: k == cmds.count - 1))
                    }
                }
                if !q.isEmpty {
                    if waiting {
                        // The server also asks the mail servers now: a search can take a few seconds.
                        HStack(spacing: 10) {
                            ProgressView().controlSize(.small).tint(pal.muted)
                            Text("Searching all mailboxes…").font(.system(size: 13)).foregroundStyle(pal.muted)
                        }
                        .frame(maxWidth: .infinity, alignment: .leading).padding(.top, cmds.isEmpty ? 0 : 14).padding(.bottom, 14)
                        .wideRow().listRowBackground(Color.clear)
                        .transition(.opacity)
                    }
                    if cmds.isEmpty && !waiting {
                        Text("\(hits.count) result\(hits.count == 1 ? "" : "s") · all mailboxes and folders")
                            .font(.system(size: 13)).foregroundStyle(pal.muted)
                            .frame(maxWidth: .infinity, alignment: .leading).padding(.bottom, 14)
                            .wideRow().listRowBackground(Color.clear)
                    } else if !hits.isEmpty {
                        head("Mails")
                    }
                    if hits.isEmpty && !waiting {
                        EmptyState(icon: "magnifyingglass", title: "No results for “\(q)”", text: "Try a name, or a word from the subject.")
                            .wideRow().listRowBackground(Color.clear)
                    }
                    ForEach(Array(hits.enumerated()), id: \.element.id) { k, m in
                        MailRow(m: m, query: q)
                            .padding(.top, k == 0 ? 4 : 0).padding(.bottom, k == hits.count - 1 ? 4 : 0)
                            .wideRow().listRowBackground(ListCard(first: k == 0, last: k == hits.count - 1))
                            .onTapGesture { router.open(m, in: hits, store: store, token: session.token) }
                            .modifier(MailSwipes(m: m))
                    }
                }
            }
            .listStyle(.plain)
            .scrollContentBackground(.hidden)
            .contentMargins(.horizontal, 16, for: .scrollContent)
            .environment(\.defaultMinListRowHeight, 0)
            .scrollDismissesKeyboard(.immediately)
        }
        .background(pal.paper.ignoresSafeArea())
        .toolbar(.hidden, for: .navigationBar)
        .onAppear { focused = true }
        // Asks the server once typing stops for 300 ms: a new letter cancels the wait.
        .task(id: q) {
            let words = q.trimmingCharacters(in: .whitespaces)
            guard !words.isEmpty, let token = session.token else {
                results = []
                found = words
                return
            }
            try? await Task.sleep(for: .milliseconds(300))
            guard !Task.isCancelled else { return }
            do {
                let got = try await store.search(words, token: token)
                guard !Task.isCancelled else { return }
                results = got
            } catch {
                guard !Task.isCancelled else { return }
                results = []
                store.toast = Toast(text: error.localizedDescription)
            }
            found = words
        }
    }

    /// "COMMANDS", "MAILS": with 14pt above the second one.
    private func head(_ text: String) -> some View {
        SmallHead(text: text)
            .padding(.bottom, 14).padding(.top, text == "Commands" ? 0 : 14)
            .wideRow().listRowBackground(Color.clear)
    }
}
