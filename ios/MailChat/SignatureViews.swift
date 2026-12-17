import SwiftUI

/// One signature per mailbox, as on the Mac.
struct SignaturesPage: View {
    @Environment(Store.self) private var store
    @Environment(\.pal) private var pal

    var body: some View {
        Page(title: "Signatures") {
            ScrollView {
                SectionHead(text: "One per mailbox")
                Group2 {
                    ForEach(Array(store.mailboxes.enumerated()), id: \.element.id) { i, b in
                        if i > 0 { Hairline(inset: 18) }
                        NavigationLink(value: Route.signature(b.email)) {
                            let sig = store.signatures[b.email] ?? Signature()
                            HStack(alignment: .top, spacing: 14) {
                                RoundedRectangle(cornerRadius: 4).fill(store.color(b.id)).frame(width: 12, height: 12).padding(.top, 5)
                                VStack(alignment: .leading, spacing: 2) {
                                    Text(b.email).font(.system(size: 16.5)).foregroundStyle(pal.ink)
                                    Text(sig.styleName).font(.system(size: 12.5)).foregroundStyle(pal.muted).padding(.bottom, 6)
                                    if sig.isEmpty { Text("No signature").font(.system(size: 13.5)).foregroundStyle(pal.muted) } else { Text(sig.rendered).font(.system(size: 13.5)).foregroundStyle(pal.ink).tint(pal.blue) }
                                }
                                Spacer()
                                Image(systemName: "chevron.right").font(.system(size: 13, weight: .semibold)).foregroundStyle(pal.muted.opacity(0.6)).padding(.top, 4)
                            }
                            .padding(.horizontal, 18).padding(.vertical, 16).contentShape(Rectangle())
                        }
                        .buttonStyle(.plain)
                    }
                }
                Note(text: "Kept on this iPhone for now. Your Mac keeps its own until signatures go through your MailChat account.")
            }
        }
    }
}

/// Style (Simple, Business, Creator, Custom), the six fields, and the mail as sent above it.
struct SignatureEditor: View {
    @Environment(Store.self) private var store
    @Environment(\.pal) private var pal
    @Environment(\.dismiss) private var dismiss
    let email: String
    @State private var sig = Signature()

    var body: some View {
        Page(title: "Signature", subtitle: email, trailing: ("Done", { store.signatures[email] = sig; store.toast = Toast(text: "Signature saved"); dismiss() })) {
            VStack(spacing: 0) {
                preview.padding(.horizontal, 12).padding(.top, 6).padding(.bottom, 4)
                ScrollView {
                    VStack(spacing: 0) {
                        SectionHead(text: "Style")
                        ScrollView(.horizontal, showsIndicators: false) {
                            HStack(spacing: 10) { ForEach(Signature.styles, id: \.id) { s in styleCard(s.id, s.name, s.about) } }
                                .padding(.horizontal, 12).padding(.vertical, 4)
                        }
                        if sig.style == "custom" { customEditor } else { fieldsEditor }
                    }
                    .padding(.bottom, 40)
                }
                .scrollDismissesKeyboard(.interactively)
            }
        }
        .onAppear { sig = store.signatures[email] ?? Signature() }
    }

    private var preview: some View {
        VStack(alignment: .leading, spacing: 0) {
            (Text("To ") + Text("camille@example.com").foregroundStyle(pal.blue)).font(.system(size: 12.5)).foregroundStyle(pal.muted)
            Text("Hi Camille,\nThanks for yesterday, I'll send the files tonight.").font(.system(size: 15)).foregroundStyle(pal.ink).lineSpacing(3)
                .padding(.top, 10).padding(.bottom, 14)
            Rectangle().fill(pal.faint).frame(height: 1).padding(.bottom, 12)
            if sig.isEmpty { Text("No signature").font(.system(size: 14)).italic().foregroundStyle(pal.muted) } else { Text(sig.rendered).font(.system(size: 14.5)).foregroundStyle(pal.ink).tint(pal.blue) }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .padding(.horizontal, 20).padding(.top, 18).padding(.bottom, 20)
        .background(pal.card, in: RoundedRectangle(cornerRadius: 28)).cardShadow(pal)
        .animation(.snappy, value: sig)
    }

    private func styleCard(_ id: String, _ name: String, _ about: String) -> some View {
        let on = sig.style == id
        let bars: [(CGFloat, Color)] = switch id {
        case "simple": [(0.6, pal.ink), (0.45, pal.blue)]
        case "pro": [(0.6, pal.ink), (0.8, pal.muted), (0.5, pal.muted)]
        case "creator": [(0.6, pal.ink), (0.55, pal.muted), (0.75, pal.blue)]
        default: [(0.85, pal.muted), (0.4, pal.ink), (0.65, pal.muted)]
        }
        return Button {
            if id == "custom", sig.style != "custom", sig.custom.trimmingCharacters(in: .whitespaces).isEmpty { sig.custom = Self.markdown(sig) }
            withAnimation(.snappy) { sig.style = id }
        } label: {
            VStack(alignment: .leading, spacing: 0) {
                GeometryReader { g in
                    VStack(alignment: .leading, spacing: 5) {
                        ForEach(Array(bars.enumerated()), id: \.offset) { _, b in Capsule().fill(b.1.opacity(0.7)).frame(width: g.size.width * b.0, height: 6) }
                    }
                }
                .padding(.horizontal, 10).padding(.vertical, 9)
                .frame(height: 52).background(pal.paper, in: RoundedRectangle(cornerRadius: 12)).padding(.bottom, 10)
                Text(name).font(.system(size: 15, weight: .semibold)).foregroundStyle(pal.ink)
                Text(about).font(.system(size: 12)).foregroundStyle(pal.muted).lineLimit(2, reservesSpace: true).padding(.top, 2)
            }
            .padding(12).frame(width: 132)
            .background(pal.card, in: RoundedRectangle(cornerRadius: 20))
            .overlay(RoundedRectangle(cornerRadius: 20).stroke(on ? pal.ink : .clear, lineWidth: 2))
            .cardShadow(pal)
        }
        .buttonStyle(.plain)
    }

    private var fieldsEditor: some View {
        let uses = Signature.uses[sig.style] ?? []
        return VStack(spacing: 0) {
            SectionHead(text: "Details")
            Group2 {
                ForEach(Array(Signature.fields.enumerated()), id: \.offset) { i, f in
                    if i > 0 { Hairline(inset: 18) }
                    let used = uses.contains(f.id)
                    VStack(alignment: .leading, spacing: 3) {
                        HStack {
                            Text(f.label).font(.system(size: 12.5, weight: .semibold)).foregroundStyle(pal.muted)
                            Spacer()
                            if !used { Text("Not in \(sig.styleName)").font(.system(size: 12.5, weight: .medium)).foregroundStyle(pal.muted.opacity(0.6)) }
                        }
                        TextField(f.hint, text: Binding(get: { sig[keyPath: f.key] }, set: { sig[keyPath: f.key] = $0 }))
                            .font(.system(size: 16.5)).foregroundStyle(used ? pal.ink : pal.muted)
                            .keyboardType(f.id == "phone" ? .phonePad : (f.id == "website" || f.id == "social" ? .URL : .default))
                            .textInputAutocapitalization(f.id == "website" || f.id == "social" ? .never : .words)
                            .autocorrectionDisabled()
                        if f.id == "social", !sig.social.isEmpty {
                            let s = Signature.social(sig.social)
                            (Text("Shows as ") + Text(s.shown).foregroundStyle(pal.blue) + Text(s.url == nil ? " (no link)" : ""))
                                .font(.system(size: 12.5)).foregroundStyle(pal.muted)
                        }
                    }
                    .padding(.horizontal, 18).padding(.vertical, 11)
                }
            }
            Note(text: "The social link works for any platform: only @name is shown, and it links to your profile.")
        }
    }

    private var customEditor: some View {
        VStack(spacing: 0) {
            SectionHead(text: "Your text")
            VStack(spacing: 0) {
                HStack(spacing: 6) {
                    toolbarButton("B", bold: true) { sig.custom += "****" }
                    toolbarButton("Link", bold: false) { sig.custom += "[text](https://)" }
                    Spacer()
                }
                .padding(.horizontal, 10).padding(.vertical, 8)
                Rectangle().fill(pal.faint).frame(height: 1)
                TextEditor(text: $sig.custom)
                    .font(.system(size: 16)).scrollContentBackground(.hidden)
                    .frame(minHeight: 140).padding(.horizontal, 10).padding(.vertical, 6)
            }
            .background(pal.card, in: RoundedRectangle(cornerRadius: 26)).padding(.horizontal, 12)
            Note(text: "Bold: **words**. Link: [text](https://address). The preview above shows the result.")
        }
    }

    private func toolbarButton(_ t: String, bold: Bool, _ action: @escaping () -> Void) -> some View {
        Button(action: action) {
            Text(t).font(.system(size: 15, weight: bold ? .heavy : .semibold)).foregroundStyle(pal.ink)
                .padding(.horizontal, 12).frame(minWidth: 44, minHeight: 36).background(pal.soft, in: RoundedRectangle(cornerRadius: 12))
        }
        .buttonStyle(.plain)
    }

    /// What the fields make, written as markdown, to start a Custom signature from.
    static func markdown(_ s: Signature) -> String {
        var md = ""
        for run in s.rendered.runs {
            var t = String(s.rendered[run.range].characters)
            if let url = run.link { t = "[\(t)](\(url.absoluteString))" }
            if run.inlinePresentationIntent == .stronglyEmphasized { t = "**\(t)**" }
            md += t
        }
        return md
    }
}
