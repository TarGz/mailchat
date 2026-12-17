import SwiftUI

/// Search: people, recent searches, then live results with the words marked.
struct SearchView: View {
    @Environment(Store.self) private var store
    @Environment(Router.self) private var router
    @Environment(\.pal) private var pal
    @Environment(\.dismiss) private var dismiss
    @State private var q = ""
    @State private var filter: SearchFilter = .all
    @FocusState private var focused: Bool

    var body: some View {
        VStack(spacing: 0) {
            HStack {
                Button("Done") { store.remember(q); dismiss() }
                    .font(.system(size: 15.5, weight: .semibold)).foregroundStyle(pal.ink)
                    .padding(.horizontal, 18).frame(height: 44).background(pal.card, in: Capsule()).cardShadow(pal)
                Spacer()
                Text("Search").font(.system(size: 17, weight: .semibold)).foregroundStyle(pal.ink)
                Spacer()
                Color.clear.frame(width: 76, height: 1)
            }
            .padding(.horizontal, 16).padding(.top, 8)

            HStack(spacing: 10) {
                Image(systemName: "magnifyingglass").foregroundStyle(pal.muted)
                TextField("Search mail", text: $q)
                    .font(.system(size: 17)).focused($focused).submitLabel(.search)
                    .autocorrectionDisabled().textInputAutocapitalization(.never)
                    .onSubmit { store.remember(q) }
                if !q.isEmpty {
                    Button { q = "" } label: { Image(systemName: "xmark.circle.fill").foregroundStyle(pal.muted.opacity(0.7)) }
                }
            }
            .padding(.horizontal, 16).frame(height: 50).background(pal.card, in: Capsule()).cardShadow(pal)
            .padding(.horizontal, 16).padding(.top, 12)

            ScrollView(.horizontal, showsIndicators: false) {
                HStack(spacing: 8) {
                    ForEach(SearchFilter.allCases, id: \.self) { f in
                        Button(f.rawValue) { withAnimation(.snappy) { filter = f } }
                            .font(.system(size: 14.5, weight: .medium))
                            .foregroundStyle(filter == f ? pal.pillInk : pal.ink)
                            .padding(.horizontal, 15).frame(height: 36)
                            .background(filter == f ? pal.pill : pal.soft, in: Capsule())
                    }
                }
                .padding(.horizontal, 16).padding(.vertical, 12)
            }

            if q.isEmpty && filter == .all { suggestions } else { results }
        }
        .background(pal.paper.ignoresSafeArea())
        .toolbar(.hidden, for: .navigationBar)
        .onAppear { focused = true }
    }

    private var suggestions: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 0) {
                if !store.contacts.isEmpty {
                    SectionHead(text: "People who write to you")
                    ScrollView(.horizontal, showsIndicators: false) {
                        HStack(spacing: 18) {
                            ForEach(store.contacts.prefix(12), id: \.addr) { c in
                                Button { q = c.name } label: {
                                    VStack(spacing: 7) {
                                        AvatarView(name: c.name, email: c.addr, size: 56)
                                        Text(c.name.split(separator: " ").first.map(String.init) ?? c.name)
                                            .font(.system(size: 12.5)).foregroundStyle(pal.ink).lineLimit(1).frame(width: 62)
                                    }
                                }
                            }
                        }
                        .padding(.horizontal, 22)
                    }
                }
                if !store.recent.isEmpty {
                    HStack {
                        SectionHead(text: "Recent searches")
                        Button("Clear") { store.recent = [] }.font(.system(size: 13, weight: .semibold)).foregroundStyle(pal.rust).padding(.trailing, 26).padding(.top, 13)
                    }
                    ForEach(store.recent, id: \.self) { r in
                        Button { q = r } label: {
                            HStack(spacing: 14) {
                                Image(systemName: "clock.arrow.circlepath").foregroundStyle(pal.muted)
                                Text(r).font(.system(size: 16.5)).foregroundStyle(pal.ink)
                                Spacer()
                            }
                            .padding(.horizontal, 26).padding(.vertical, 12).contentShape(Rectangle())
                        }
                    }
                }
            }
        }
        .scrollDismissesKeyboard(.interactively)
    }

    private var results: some View {
        let hits = store.search(q, filter)
        return Group {
            if hits.isEmpty {
                EmptyState(icon: "magnifyingglass", title: q.isEmpty ? "Nothing here" : "No results for “\(q)”", text: "Try a name, a word from the subject, or another filter.")
                Spacer()
            } else {
                VStack(alignment: .leading, spacing: 0) {
                    Text("\(hits.count) result\(hits.count > 1 ? "s" : "")" + (q.isEmpty ? "" : " for “\(q)”"))
                        .font(.system(size: 13)).foregroundStyle(pal.muted).padding(.horizontal, 26).padding(.bottom, 8)
                    List {
                        ForEach(hits) { m in
                            MailRow(m: m, query: q)
                                .plainRow(pal)
                                .onTapGesture { store.remember(q); router.open(m, in: hits) }
                                .modifier(MailSwipes(m: m))
                        }
                    }
                    .listStyle(.plain)
                    .scrollContentBackground(.hidden)
                    .background(pal.card)
                    .clipShape(UnevenRoundedRectangle(topLeadingRadius: 26, topTrailingRadius: 26))
                    .padding(.horizontal, 12)
                    .ignoresSafeArea(edges: .bottom)
                    .scrollDismissesKeyboard(.immediately)
                }
            }
        }
    }
}
