import SwiftUI
import UIKit
import UserNotifications

/// New-mail notifications: iOS asks once, then this iPhone's token goes to the MailChat server,
/// which sends a notification for each new mail from a person (see server/src/push.rs).
@MainActor
enum Push {
    /// This iPhone's address at Apple, once iOS gives it.
    static var device: String?
    /// The MailChat session to send it with.
    static var session: String?
    /// Turned off in iOS Settings: the toggle says so.
    static var denied = false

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
        guard granted else { return }
        UIApplication.shared.registerForRemoteNotifications()
        await upload()
    }

    static func disable(session token: String) async {
        guard let device else { return }
        try? await API.removeDevice(token: token, device: device)
    }

    static func upload() async {
        guard let device, let session else { return }
        try? await API.addDevice(token: session, device: device, env: env)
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
        print("Notifications: \(error.localizedDescription)")
    }

    /// A notification while the app is open still shows, at the top.
    func userNotificationCenter(_ c: UNUserNotificationCenter, willPresent n: UNNotification) async -> UNNotificationPresentationOptions {
        [.banner, .sound]
    }
}
