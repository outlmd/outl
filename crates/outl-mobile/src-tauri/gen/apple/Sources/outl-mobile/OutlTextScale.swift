import UIKit
import WebKit

/// Publishes the system text size (Dynamic Type) to the web layer.
///
/// **Why this exists:** a `WKWebView` renders the page at its own pixel
/// sizes whatever the user picked in Settings → Display & Brightness →
/// Text Size (or Accessibility → Larger Text). We measure the ratio UIKit
/// would apply to body text, `UIFontMetrics(.body).scaledValue(for: 17)
/// / 17`, and the page multiplies every type token by it
/// (`src/lib/text-scale.ts`, which clamps the content to 0.82...2.0 and
/// the chrome to 1.3).
///
/// **How it follows changes:** `UIContentSizeCategory.didChangeNotification`
/// fires when the user changes the size while outl runs, including from
/// Control Center.
///
/// **How it survives load order:** the same two directions as
/// `OutlSafeArea`. We push when the webview is found and on every change,
/// and the page can pull by posting to the `outlTextScale` message
/// handler, which answers with a push.
@objc(OutlTextScale)
public final class OutlTextScale: NSObject {

    private static let handlerName = "outlTextScale"
    private static let shared = OutlTextScale()
    /// UIKit's body size at the default (Large) category.
    private static let bodyPoints: CGFloat = 17

    private weak var registeredOn: WKWebView?
    private var retries = 0
    private var observing = false
    private lazy var bridge = OutlTextScaleBridge { [weak self] in self?.push() }

    /// Single entry point called by `OutlBootstrap.+load` in `main.mm`.
    @objc public static func install() {
        DispatchQueue.main.async {
            shared.attach()
        }
    }

    private func attach() {
        guard let win = OutlWindows.key,
              let web = OutlToolbarView.findWebView(in: win)
        else {
            // Window or webview not mounted yet; same bounded polling
            // as `OutlSafeArea`.
            if retries >= 50 {
                NSLog("[outl] text scale: window/webview never mounted")
                return
            }
            retries += 1
            DispatchQueue.main.asyncAfter(deadline: .now() + 0.1) {
                self.attach()
            }
            return
        }

        if !observing {
            NotificationCenter.default.addObserver(
                self,
                selector: #selector(contentSizeChanged),
                name: UIContentSizeCategory.didChangeNotification,
                object: nil
            )
            observing = true
        }

        if registeredOn !== web {
            registeredOn?.configuration.userContentController
                .removeScriptMessageHandler(forName: Self.handlerName)
            web.configuration.userContentController.add(bridge, name: Self.handlerName)
            registeredOn = web
        }

        push()
    }

    @objc private func contentSizeChanged() {
        push()
    }

    /// The body-text ratio for the current category: 1.0 at Large,
    /// about 0.82 at xSmall, about 3.1 at AX5 (the page clamps).
    private static func currentScale() -> Double {
        let traits = UITraitCollection(
            preferredContentSizeCategory: UIApplication.shared.preferredContentSizeCategory
        )
        let scaled = UIFontMetrics(forTextStyle: .body)
            .scaledValue(for: bodyPoints, compatibleWith: traits)
        return Double(scaled / bodyPoints)
    }

    private func push() {
        guard let web = registeredOn else { return }
        let json = String(format: "{\"scale\":%.4f}", Self.currentScale())
        web.evaluateJavaScript(
            "window.__outlTextScale=\(json);"
                + "window.__outlApplyTextScale&&window.__outlApplyTextScale(window.__outlTextScale);",
            completionHandler: nil
        )
    }
}

/// Receives the page asking for the scale (it booted after our last push).
///
/// Kept out of `OutlTextScale`'s public surface for the same reason as
/// `OutlSafeAreaBridge`: a `public` class conforming to
/// `WKScriptMessageHandler` puts the protocol in the generated
/// `outl-Swift.h`, which only forward-declares WebKit classes.
private final class OutlTextScaleBridge: NSObject, WKScriptMessageHandler {
    private let onPull: () -> Void

    init(onPull: @escaping () -> Void) {
        self.onPull = onPull
        super.init()
    }

    func userContentController(
        _ userContentController: WKUserContentController,
        didReceive message: WKScriptMessage
    ) {
        onPull()
    }
}
