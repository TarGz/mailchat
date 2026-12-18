import SwiftUI
import UIKit
import UserNotifications

/// New-mail notifications: iOS asks once, then this iPhone's token goes to the Lofimail server,
/// which sends a notification for each new mail from a person (see server/src/push.rs).
@MainActor
enum Push {
    /// This iPhone's address at Apple, once iOS gives it.
    static var device: String?
    /// The Lofimail session to send it with.
    static var session: String?
    /// Turned off in iOS Settings: the toggle says so.
    static var denied = false
    /// Why the last try to register this iPhone failed, for the test button.
    static var problem: String?
    /// The mail of the notification just tapped, until the app opens it.
    static var opening: Int64?

    /// The kinds of mail that notify this iPhone, as chosen in Settings (people by default).
    static var kinds: [String] {
        let d = UserDefaults.standard
        return [("people", true), ("orders", false), ("others", false)].filter { d.object(forKey: "notify.\($0.0)") as? Bool ?? $0.1 }.map(\.0)
    }

    /// Built in Xcode: Apple's test servers. TestFlight and the App Store: the real ones.
    static var env: String {
        #if DEBUG
        "sandbox"
        #else
        "production"
        #endif
    }

    static func enable(session token: String) async {
        session = token
        let granted = (try? await UNUserNotificationCenter.current().requestAuthorization(options: [.alert, .sound, .badge])) ?? false
        denied = !granted
        guard granted else {
            problem = "Notifications are turned off in iOS Settings → Lofimail"
            return
        }
        UIApplication.shared.registerForRemoteNotifications()
        await upload()
    }

    static func disable(session token: String) async {
        guard let device else { return }
        try? await API.removeDevice(token: token, device: device)
    }

    static func upload() async {
        guard let device, let session else { return }
        do {
            try await API.addDevice(token: session, device: device, env: env, kinds: kinds)
            problem = nil
        } catch {
            problem = "This iPhone couldn't register on the server: \(error.localizedDescription)"
        }
    }

    /// A notification from the server now. Nil when it went, else why not.
    static func test(session token: String) async -> String? {
        await enable(session: token)
        guard let device else { return problem ?? "iOS hasn't given this iPhone a notification address yet" }
        if let problem { return problem }
        do {
            try await API.testPush(token: token, device: device)
            return nil
        } catch {
            return error.localizedDescription
        }
    }
}

final class AppDelegate: NSObject, UIApplicationDelegate, UNUserNotificationCenterDelegate {
    func application(_ app: UIApplication, didFinishLaunchingWithOptions _: [UIApplication.LaunchOptionsKey: Any]? = nil) -> Bool {
        UNUserNotificationCenter.current().delegate = self
        return true
    }

    func application(_ app: UIApplication, didRegisterForRemoteNotificationsWithDeviceToken token: Data) {
        let hex = token.map { String(format: "%02x", $0) }.joined()
        Task { @MainActor in
            Push.device = hex
            await Push.upload()
        }
    }

    func application(_ app: UIApplication, didFailToRegisterForRemoteNotificationsWithError error: Error) {
        let why = error.localizedDescription
        Task { @MainActor in Push.problem = "iOS refused notifications: \(why)" }
    }

    /// A notification while the app is open still shows, at the top.
    func userNotificationCenter(_ c: UNUserNotificationCenter, willPresent n: UNNotification) async -> UNNotificationPresentationOptions {
        [.banner, .sound]
    }

    /// A tapped notification: the app fetches the mail again, then opens this one (see Root).
    func userNotificationCenter(_ c: UNUserNotificationCenter, didReceive r: UNNotificationResponse) async {
        guard let id = (r.notification.request.content.userInfo["message"] as? NSNumber)?.int64Value else { return }
        await MainActor.run {
            Push.opening = id
            NotificationCenter.default.post(name: .openMail, object: nil)
        }
    }
}

extension Notification.Name {
    static let openMail = Notification.Name("openMail")
}
