import SwiftUI

/// Sign in with a MailChat account, or create one with the invitation code.
struct SignInView: View {
    @Environment(Session.self) private var session
    @Environment(\.pal) private var pal
    @State private var email = ""
    @State private var password = ""
    @State private var invite = ""
    @State private var creating = false
    @State private var busy = false
    @State private var error: String?
    @FocusState private var field: Field?

    private enum Field { case email, password, invite }

    private var ready: Bool { !email.isEmpty && !password.isEmpty && (!creating || !invite.isEmpty) }

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 26) {
                VStack(alignment: .leading, spacing: 0) {
                    Image(systemName: "ellipsis.bubble.fill").font(.system(size: 32)).foregroundStyle(.white)
                        .frame(width: 72, height: 72)
                        .background(LinearGradient(colors: [Color(hex: 0xFFD96A), Color(hex: 0xDF9612)], startPoint: .top, endPoint: .bottom), in: RoundedRectangle(cornerRadius: 22))
                        .shadow(color: Color(hex: 0xDF9612).opacity(0.3), radius: 12, y: 10)
                    Text("MailChat").font(.system(size: 34, weight: .bold)).foregroundStyle(pal.ink).padding(.top, 20)
                    Text(creating ? "One account for all your mailboxes. You need an invitation code." : "Sign in with your MailChat account. Your mailboxes come with it.").font(.system(size: 16.5)).foregroundStyle(pal.muted).padding(.top, 8)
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
                        SecureField(creating ? "10 characters or more" : "Your MailChat password", text: $password)
                            .textContentType(creating ? .newPassword : .password).focused($field, equals: .password)
                            .submitLabel(creating ? .next : .go).onSubmit { if creating { field = .invite } else { submit() } }
                    }
                    if creating {
                        box("Invitation code", focused: field == .invite) {
                            TextField("The code you were given", text: $invite)
                                .textInputAutocapitalization(.never).autocorrectionDisabled()
                                .focused($field, equals: .invite).submitLabel(.go).onSubmit(submit)
                        }
                    }
                }

                if let error {
                    Label(error, systemImage: "exclamationmark.circle.fill").font(.callout).foregroundStyle(pal.red)
                }

                PillButton(title: busy ? (creating ? "Creating…" : "Signing in…") : (creating ? "Create Account" : "Sign In"), height: 52, action: submit)
                    .disabled(busy || !ready)
                    .opacity(ready ? 1 : 0.4)

                Button {
                    withAnimation(.snappy) { creating.toggle(); error = nil }
                } label: {
                    (Text(creating ? "Already have an account? " : "No account yet? ").foregroundStyle(pal.muted)
                        + Text(creating ? "Sign In" : "Create One").fontWeight(.semibold).foregroundStyle(pal.ink))
                        .font(.system(size: 15))
                        .frame(maxWidth: .infinity, minHeight: 44)
                }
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
        guard !busy, ready else { return }
        busy = true
        error = nil
        Task {
            do {
                if creating {
                    try await session.signUp(email: email, password: password, invite: invite)
                } else {
                    try await session.signIn(email: email, password: password)
                }
            } catch {
                self.error = error.localizedDescription
            }
            busy = false
        }
    }
}
