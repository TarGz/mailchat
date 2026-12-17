import Foundation
import Observation

/// Who is signed in. The email is in UserDefaults, the token in the keychain.
@MainActor @Observable
final class Session {
    private(set) var email: String?
    private(set) var token: String?

    init() {
        if let e = UserDefaults.standard.string(forKey: "email"), let t = Keychain.load(e) {
            email = e
            token = t
        }
    }

    func signIn(email: String, password: String) async throws {
        let e = email.trimmingCharacters(in: .whitespaces).lowercased()
        keep(e, try await API.signIn(email: e, password: password))
    }

    func signUp(email: String, password: String, invite: String) async throws {
        let e = email.trimmingCharacters(in: .whitespaces).lowercased()
        keep(e, try await API.signUp(email: e, password: password, invite: invite.trimmingCharacters(in: .whitespaces)))
    }

    private func keep(_ e: String, _ t: String) {
        Keychain.save(t, for: e)
        UserDefaults.standard.set(e, forKey: "email")
        self.email = e
        token = t
    }

    func signOut() async {
        if let t = token { await API.signOut(token: t) }
        forget()
    }

    /// The token no longer works: back to the sign-in screen.
    func forget() {
        if let e = email { Keychain.delete(e) }
        UserDefaults.standard.removeObject(forKey: "email")
        email = nil
        token = nil
    }
}
