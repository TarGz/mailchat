import SwiftUI

/// Sign in with the MailChat account made on the Mac: the mailboxes come with it.
struct SignInView: View {
    @Environment(Session.self) private var session
    @Environment(\.pal) private var pal
    @State private var email = ""
    @State private var password = ""
    @State private var busy = false
    @State private var error: String?
    @FocusState private var field: Field?

    private enum Field { case email, password }

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 26) {
                VStack(alignment: .leading, spacing: 0) {
                    Image(systemName: "ellipsis.bubble.fill").font(.system(size: 32)).foregroundStyle(.white)
                        .frame(width: 72, height: 72)
                        .background(LinearGradient(colors: [Color(hex: 0xFFD96A), Color(hex: 0xDF9612)], startPoint: .top, endPoint: .bottom), in: RoundedRectangle(cornerRadius: 22))
                        .shadow(color: Color(hex: 0xDF9612).opacity(0.3), radius: 12, y: 10)
                    Text("MailChat").font(.system(size: 34, weight: .bold)).foregroundStyle(pal.ink).padding(.top, 20)
                    Text("Sign in with your MailChat account. Your mailboxes come with it.").font(.system(size: 16.5)).foregroundStyle(pal.muted).padding(.top, 8)
                }
                .padding(.top, 50)

                VStack(spacing: 16) {
                    box("Email", focused: field == .email) {
                        TextField("you@example.com", text: $email)
                            .textContentType(.username).keyboardType(.emailAddress)
                            .textInputAutocapitalization(.never).autocorrectionDisabled()
                            .focused($field, equals: .email).submitLabel(.next).onSubmit { field = .password }
                    }
                    box("Password", focused: field == .password) {
                        SecureField("Your MailChat password", text: $password)
                            .textContentType(.password).focused($field, equals: .password).submitLabel(.go).onSubmit(submit)
                    }
                }

                if let error {
                    Label(error, systemImage: "exclamationmark.circle.fill").font(.callout).foregroundStyle(pal.red)
                }

                PillButton(title: busy ? "Signing in…" : "Sign In", height: 52, action: submit)
                    .disabled(busy || email.isEmpty || password.isEmpty)
                    .opacity(email.isEmpty || password.isEmpty ? 0.4 : 1)

                Text("No account yet? Create one in MailChat on your Mac:\nSettings → Accounts → MailChat account.")
                    .font(.system(size: 13)).foregroundStyle(pal.muted).multilineTextAlignment(.center).frame(maxWidth: .infinity)
            }
            .padding(26)
        }
        .scrollDismissesKeyboard(.interactively)
        .background(pal.paper.ignoresSafeArea())
    }

    private func box<C: View>(_ label: String, focused: Bool, @ViewBuilder _ content: () -> C) -> some View {
        VStack(alignment: .leading, spacing: 7) {
            Text(label).font(.system(size: 13, weight: .semibold)).foregroundStyle(pal.muted).padding(.leading, 4)
            content()
                .font(.system(size: 17)).foregroundStyle(pal.ink)
                .padding(.horizontal, 18).frame(height: 54)
                .background(pal.card, in: RoundedRectangle(cornerRadius: 18))
                .overlay(RoundedRectangle(cornerRadius: 18).stroke(focused ? pal.ink : .clear, lineWidth: 1.5))
                .cardShadow(pal)
        }
    }

    private func submit() {
        guard !busy, !email.isEmpty, !password.isEmpty else { return }
        busy = true
        error = nil
        Task {
            do { try await session.signIn(email: email, password: password) } catch { self.error = error.localizedDescription }
            busy = false
        }
    }
}
