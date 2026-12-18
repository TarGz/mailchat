import SwiftUI

@main
struct MailChatApp: App {
    @UIApplicationDelegateAdaptor(AppDelegate.self) private var delegate
    @State private var session = Session()
    @State private var store = Store()
    @State private var router = Router()
    @State private var look = Appearance()

    var body: some Scene {
        WindowGroup {
            Root()
                .environment(session)
                .environment(store)
                .environment(router)
                .environment(look)
                .preferredColorScheme(look.scheme)
        }
    }
}

/// Sign-in or the app, in the chosen look, with the toast on top.
struct Root: View {
    @Environment(Session.self) private var session
    @Environment(Store.self) private var store
    @Environment(Router.self) private var router
    @Environment(Appearance.self) private var look
    @Environment(\.colorScheme) private var scheme
    @Environment(\.scenePhase) private var phase
    /// Regular width (an iPad): compose in a centred sheet over the list, not full screen.
    @Environment(\.horizontalSizeClass) private var size

    var body: some View {
        @Bindable var router = router
        let pal = look.palette(scheme)
        ZStack(alignment: .bottom) {
            if session.token != nil { InboxView() } else { SignInView() }
            if let t = store.toast {
                ToastView(toast: t) { withAnimation { store.toast = nil } }
                    .padding(.bottom, 92)
                    .transition(.move(edge: .bottom).combined(with: .opacity))
                    .id(t.id)
                    .task(id: t.id) {
                        try? await Task.sleep(for: .seconds(2.8))
                        if store.toast?.id == t.id { withAnimation { store.toast = nil } }
                    }
            }
        }
        .animation(.snappy, value: store.toast?.id)
        .environment(\.pal, pal)
        .tint(pal.ink)
        .fullScreenCover(item: size == .regular ? .constant(nil) : $router.draft) { d in
            ComposeView(draft: d).environment(\.pal, pal)
        }
        .sheet(item: size == .regular ? $router.draft : .constant(nil)) { d in
            ComposeView(draft: d).environment(\.pal, pal)
        }
        .onChange(of: session.token) { _, t in if t == nil { router.path = NavigationPath() } }
        .task(id: session.token) {
            if let t = session.token, UserDefaults.standard.object(forKey: "notify") as? Bool ?? true { await Push.enable(session: t) }
        }
        // A tapped notification, whether the app was open or not.
        .onReceive(NotificationCenter.default.publisher(for: .openMail)) { _ in openFromNotification() }
        .task(id: session.token) { openFromNotification() }
        // Each time the app comes back: register again, in case the server missed it.
        .onChange(of: phase) { _, p in
            if p == .active, let t = session.token, UserDefaults.standard.object(forKey: "notify") as? Bool ?? true {
                Task { await Push.enable(session: t) }
            }
            // Back in front: the list as the server has it now (read on the Mac, archived on the
            // iPad), and what this device still has to send.
            if p == .active, let t = session.token { Task { try? await store.load(token: t) } }
        }
    }

    /// The mail of a tapped notification is usually newer than the list: fetch it, then open it.
    private func openFromNotification() {
        guard let id = Push.opening, let t = session.token else { return }
        Push.opening = nil
        Task {
            if store.mail(id) == nil { try? await store.load(token: t) }
            guard let m = store.mail(id) else {
                store.toast = Toast(text: "This mail isn't here anymore")
                return
            }
            router.path = NavigationPath()
            router.open(m, in: [m], store: store, token: t)
        }
    }
}
