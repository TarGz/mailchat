import SwiftUI
import WebKit

/// The mail's HTML, without its scripts, as tall as its content so the page scrolls as one.
/// `safe` (a mail in Spam): no picture or anything else from the web, and links do nothing.
struct HTMLView: View {
    let html: String
    var safe = false
    @State private var height: CGFloat = 200

    var body: some View {
        Web(html: html, safe: safe, height: $height).frame(height: height)
    }
}

private struct Web: UIViewRepresentable {
    let html: String
    let safe: Bool
    @Binding var height: CGFloat

    func makeCoordinator() -> Coordinator { Coordinator(height: $height) }

    func makeUIView(context: Context) -> WKWebView {
        let cfg = WKWebViewConfiguration()
        cfg.defaultWebpagePreferences.allowsContentJavaScript = false
        let v = WKWebView(frame: .zero, configuration: cfg)
        v.navigationDelegate = context.coordinator
        v.scrollView.isScrollEnabled = false
        v.isOpaque = false
        v.backgroundColor = .clear
        return v
    }

    func updateUIView(_ v: WKWebView, context: Context) {
        let key = (safe ? "safe:" : "") + html
        guard context.coordinator.loaded != key else { return }
        context.coordinator.loaded = key
        context.coordinator.safe = safe
        // Only pictures inside the mail itself; nothing is fetched from the web.
        let csp = safe ? "<meta http-equiv=\"Content-Security-Policy\" content=\"default-src 'none'; img-src data: cid:; style-src 'unsafe-inline'\">" : ""
        let page = """
        <html><head>\(csp)<meta name="viewport" content="width=device-width, initial-scale=1">
        <style>body{margin:0;font:-apple-system-body;word-wrap:break-word}img{max-width:100%;height:auto}
        @media (prefers-color-scheme: dark){body{background:#fff;border-radius:10px;padding:8px}}</style></head>
        <body>\(html)</body></html>
        """
        v.loadHTMLString(page, baseURL: nil)
    }

    @MainActor final class Coordinator: NSObject, WKNavigationDelegate {
        var loaded: String?
        var safe = false
        let height: Binding<CGFloat>
        init(height: Binding<CGFloat>) { self.height = height }

        func webView(_ v: WKWebView, didFinish _: WKNavigation!) {
            v.evaluateJavaScript("document.documentElement.scrollHeight") { h, _ in
                if let h = h as? CGFloat { self.height.wrappedValue = h }
            }
        }

        /// Links open in Safari, not inside the mail; in Spam they do nothing.
        func webView(_ v: WKWebView, decidePolicyFor a: WKNavigationAction) async -> WKNavigationActionPolicy {
            guard a.navigationType == .linkActivated, let url = a.request.url else { return .allow }
            if safe { return .cancel }
            await UIApplication.shared.open(url)
            return .cancel
        }
    }
}
