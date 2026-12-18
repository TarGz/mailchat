import CryptoKit
import SwiftUI
import UIKit

/// Sender pictures, as on the Mac (app/src/avatars.rs): the person's Gravatar photo, or else the
/// logo of the sender's website. Kept on this iPhone two weeks, misses too. Gravatar gets a hash of
/// the address, never the address. Shared mail providers (gmail.com…) are never asked for a logo:
/// theirs would stand for every person writing from them.
actor Avatars {
    static let shared = Avatars()

    struct Pic {
        let image: UIImage
        let logo: Bool
    }

    private var memory: [String: Pic?] = [:]
    private var asking: [String: Task<Pic?, Never>] = [:]
    private let keep: TimeInterval = 14 * 86_400

    private static let freeMail: Set<String> = [
        "gmail.com", "googlemail.com", "outlook.com", "outlook.fr", "hotmail.com", "hotmail.fr", "live.com", "live.fr", "msn.com",
        "yahoo.com", "yahoo.fr", "ymail.com", "icloud.com", "me.com", "mac.com", "aol.com", "gmx.com", "gmx.fr", "gmx.de",
        "proton.me", "protonmail.com", "pm.me", "orange.fr", "wanadoo.fr", "free.fr", "sfr.fr", "neuf.fr", "laposte.net",
        "bbox.fr", "numericable.fr", "yandex.com", "zoho.com", "fastmail.com", "hey.com", "mail.com", "tutanota.com",
    ]

    func pic(for email: String) async -> Pic? {
        let key = email.trimmingCharacters(in: .whitespaces).lowercased()
        guard key.contains("@") else { return nil }
        if let hit = memory[key] { return hit }
        if let t = asking[key] { return await t.value }
        let t = Task { await Self.find(key, keep: keep) }
        asking[key] = t
        let p = await t.value
        memory[key] = p
        asking[key] = nil
        return p
    }

    private static var dir: URL? {
        guard let c = FileManager.default.urls(for: .cachesDirectory, in: .userDomainMask).first else { return nil }
        let d = c.appendingPathComponent("avatars", isDirectory: true)
        try? FileManager.default.createDirectory(at: d, withIntermediateDirectories: true)
        return d
    }

    private static func fresh(_ u: URL, keep: TimeInterval) -> Bool {
        guard let m = (try? FileManager.default.attributesOfItem(atPath: u.path))?[.modificationDate] as? Date else { return false }
        return Date().timeIntervalSince(m) < keep
    }

    private static func find(_ email: String, keep: TimeInterval) async -> Pic? {
        guard let d = dir else { return nil }
        let id = SHA256.hash(data: Data(email.utf8)).map { String(format: "%02x", $0) }.joined()
        let photo = d.appendingPathComponent("p_\(id).png"), noPhoto = d.appendingPathComponent("p_\(id).none")
        if fresh(photo, keep: keep), let i = UIImage(contentsOfFile: photo.path) { return Pic(image: i, logo: false) }
        if !fresh(noPhoto, keep: keep) {
            if let i = await get("https://gravatar.com/avatar/\(id)?d=404&s=128", min: 32) {
                try? i.pngData()?.write(to: photo)
                return Pic(image: i, logo: false)
            }
            FileManager.default.createFile(atPath: noPhoto.path, contents: Data())
        }
        guard let domain = email.split(separator: "@").last.map(String.init), !freeMail.contains(domain) else { return nil }
        let site = siteOf(domain)
        let logo = d.appendingPathComponent("d_\(site).png"), noLogo = d.appendingPathComponent("d_\(site).none")
        if fresh(logo, keep: keep), let i = UIImage(contentsOfFile: logo.path) { return Pic(image: i, logo: true) }
        if fresh(noLogo, keep: keep) { return nil }
        for (url, min) in [("https://\(site)/apple-touch-icon.png", 48.0), ("https://\(site)/favicon.ico", 32.0)] {
            if let i = await get(url, min: min) {
                try? i.pngData()?.write(to: logo)
                return Pic(image: i, logo: true)
            }
        }
        FileManager.default.createFile(atPath: noLogo.path, contents: Data())
        return nil
    }

    /// The picture at url, if it answers with an image at least min pixels wide.
    private static func get(_ url: String, min: CGFloat) async -> UIImage? {
        guard let u = URL(string: url) else { return nil }
        var req = URLRequest(url: u, timeoutInterval: 10)
        req.setValue("Lofimail", forHTTPHeaderField: "User-Agent")
        guard let (data, resp) = try? await URLSession.shared.data(for: req),
              (resp as? HTTPURLResponse)?.statusCode == 200, data.count < 600_000,
              let i = UIImage(data: data), i.size.width * i.scale >= min else { return nil }
        return i
    }

    /// news.shop.example.co.uk → example.co.uk; mail.example.com → example.com.
    private static func siteOf(_ domain: String) -> String {
        let parts = domain.split(separator: ".").map(String.init)
        guard parts.count > 2 else { return parts.joined(separator: ".") }
        let n = parts.count
        let take = parts[n - 1].count == 2 && ["co", "com", "org", "net", "gov", "ac", "edu", "gouv"].contains(parts[n - 2]) ? 3 : 2
        return parts[(n - take)...].joined(separator: ".")
    }
}
