import SwiftUI

/// The Mac's signature: a style and six fields, or "custom" text.
struct Signature: Codable, Equatable {
    var style = "simple"
    var name = ""
    var role = ""
    var company = ""
    var website = ""
    var phone = ""
    var social = ""
    var custom = ""

    static let styles: [(id: String, name: String, about: String)] = [
        ("simple", "Simple", "Name and website"), ("pro", "Business", "Name, role, company, phone"),
        ("creator", "Creator", "Name, role, links"), ("custom", "Custom", "Write it yourself"),
    ]
    static let fields: [(key: WritableKeyPath<Signature, String>, id: String, label: String, hint: String)] = [
        (\.name, "name", "Name", "Julien Terraz"), (\.role, "role", "Role", "Creative Technologist"), (\.company, "company", "Company", "Targz"),
        (\.website, "website", "Website", "targz.fr"), (\.phone, "phone", "Phone", "+33 6 12 34 56 78"), (\.social, "social", "Social profile link", "instagram.com/targz"),
    ]
    /// Which fields each style shows.
    static let uses: [String: [String]] = [
        "simple": ["name", "website"], "pro": ["name", "role", "company", "phone", "website"], "creator": ["name", "role", "website", "social"], "custom": [],
    ]

    var styleName: String { Self.styles.first { $0.id == style }?.name ?? "Simple" }

    var isEmpty: Bool { rendered.characters.isEmpty }

    /// "https://www.targz.fr/" shows "targz.fr" and links there.
    static func site(_ s: String) -> (shown: String, url: URL?) {
        let t = s.trimmingCharacters(in: .whitespaces)
        var bare = t
        for p in ["https://", "http://", "www."] where bare.hasPrefix(p) { bare = String(bare.dropFirst(p.count)) }
        if bare.hasSuffix("/") { bare.removeLast() }
        return (bare, URL(string: t.hasPrefix("http") ? t : "https://" + bare))
    }

    /// Any platform: only "@name" is shown, and it links to the profile. A bare name has no link.
    static func social(_ s: String) -> (shown: String, url: URL?) {
        var t = s.trimmingCharacters(in: .whitespaces)
        if t.hasPrefix("@") { t.removeFirst() }
        let (shown, url) = site(t)
        let path = shown.split(whereSeparator: { $0 == "?" || $0 == "#" }).first.map(String.init) ?? ""
        guard path.contains("/") else { return ("@" + path, nil) }
        var handle = path.split(separator: "/").last.map(String.init) ?? ""
        if handle.hasPrefix("@") { handle.removeFirst() }
        return ("@" + handle, url)
    }

    /// The signature as the mail shows it: bold name, links.
    var rendered: AttributedString {
        if style == "custom" {
            return (try? AttributedString(markdown: custom, options: .init(interpretedSyntax: .inlineOnlyPreservingWhitespace))) ?? AttributedString(custom)
        }
        func t(_ s: String) -> AttributedString? { let x = s.trimmingCharacters(in: .whitespaces); return x.isEmpty ? nil : AttributedString(x) }
        func link(_ p: (shown: String, url: URL?)) -> AttributedString {
            var a = AttributedString(p.shown)
            if let u = p.url { a.link = u; a.underlineStyle = .single }
            return a
        }
        func joined(_ parts: [AttributedString?]) -> AttributedString? {
            let l = parts.compactMap { $0 }
            guard var out = l.first else { return nil }
            for x in l.dropFirst() { out += AttributedString(" · ") + x }
            return out
        }
        var nameB = t(name)
        nameB?.inlinePresentationIntent = .stronglyEmphasized
        let web = website.isEmpty ? nil : link(Self.site(website))
        let soc = social.isEmpty ? nil : link(Self.social(social))
        let lines: [AttributedString?] = switch style {
        case "pro": [nameB, joined([t(role), t(company)]), t(phone), web]
        case "creator": [nameB, t(role), joined([web, soc])]
        default: [t(name), web]
        }
        var out = AttributedString()
        for (i, l) in lines.compactMap({ $0 }).enumerated() {
            if i > 0 { out += AttributedString("\n") }
            out += l
        }
        return out
    }
}
