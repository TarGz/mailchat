import SwiftUI

/// A sender's page (tap on "Name ›"): their circle, name and address, how much they wrote, Write
/// and Block, then their mail. The server counts it all, what you sent them too ("from you").
struct PersonPage: View {
    @Environment(Session.self) private var session
    @Environment(Store.self) private var store
    @Environment(Router.self) private var router
    @Environment(\.pal) private var pal
    @Environment(\.dismiss) private var dismiss
    let addr: String
    @State private var person: API.Person?
    @State private var theirs: [Mail] = []

    var body: some View {
        let mails = theirs.compactMap(store.current)
        let name = person.map { $0.name.isEmpty ? addr : $0.name } ?? store.contacts.first { $0.addr.caseInsensitiveCompare(addr) == .orderedSame }?.name ?? addr
        VStack(spacing: 0) {
            HStack {
                RoundButton(icon: "chevron.left") { dismiss() }
                Spacer()
            }
            .frame(height: 44)
            .padding(.horizontal, 16).padding(.top, 8).padding(.bottom, 14)
            ScrollView {
                VStack(spacing: 14) {
                    VStack(spacing: 0) {
                        AvatarView(name: name, email: addr, size: 72)
                        Text(name).font(.system(size: 24, weight: .bold)).foregroundStyle(pal.ink).lineLimit(1).padding(.top, 6)
                        Text(addr).font(.system(size: 14)).foregroundStyle(pal.muted).lineLimit(1).padding(.top, 6)
                    }
                    HStack(spacing: 10) {
                        stat(person.map { "\($0.from_them)" } ?? "–", "from them")
                        stat(person.map { "\($0.from_you)" } ?? "–", "from you")
                        stat(person?.since.map { String(Calendar.current.component(.year, from: Date(timeIntervalSince1970: TimeInterval($0)))) } ?? "–", "since")
                    }
                    HStack(spacing: 10) {
                        pill("Write", "square.and.pencil", dark: true) {
                            router.draft = Draft(to: [Contact(name: name, addr: addr)], mailbox: mails.first?.mailboxId ?? store.mailboxes.first?.id)
                        }
                        pill("Block", "nosign", dark: false) { store.block(addr, token: session.token); dismiss() }
                    }
                    if !mails.isEmpty {
                        SmallHead(text: "Messages from them")
                        VStack(spacing: 0) {
                            ForEach(mails) { m in
                                MailRow(m: m)
                                    .onTapGesture { router.open(m, in: mails, store: store, token: session.token) }
                            }
                        }
                        .padding(.vertical, 4)
                        .background(pal.card, in: RoundedRectangle(cornerRadius: 22))
                        .cardShadow(pal)
                    }
                }
                .padding(.horizontal, 16).padding(.bottom, 40)
            }
        }
        .background(pal.paper.ignoresSafeArea())
        .toolbar(.hidden, for: .navigationBar)
        .task(id: addr) {
            guard let token = session.token else { return }
            do {
                (person, theirs) = try await store.person(addr, token: token)
            } catch {
                store.toast = Toast(text: error.localizedDescription)
            }
        }
    }

    private func stat(_ value: String, _ label: String) -> some View {
        VStack(spacing: 0) {
            Text(value).font(.system(size: 20, weight: .bold)).foregroundStyle(pal.ink)
            Text(label).font(.system(size: 12.5)).foregroundStyle(pal.muted)
        }
        .frame(maxWidth: .infinity, minHeight: 63)
        .background(pal.card, in: RoundedRectangle(cornerRadius: 18))
        .cardShadow(pal)
    }

    private func pill(_ title: String, _ icon: String, dark: Bool, _ action: @escaping () -> Void) -> some View {
        Button(action: action) {
            HStack(spacing: 8) {
                Image(systemName: icon).font(.system(size: 15, weight: .semibold))
                Text(title).font(.system(size: 15.5, weight: .semibold))
            }
            .foregroundStyle(dark ? pal.pillInk : pal.ink)
            .frame(maxWidth: .infinity, minHeight: 46)
            .background(dark ? pal.pill : pal.card, in: Capsule())
            .cardShadow(pal)
        }
        .buttonStyle(Press())
    }
}
