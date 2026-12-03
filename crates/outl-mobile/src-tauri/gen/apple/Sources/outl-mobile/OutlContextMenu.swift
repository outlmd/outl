import UIKit
import WebKit

/// The long-press menu is the system's context menu: the held row lifts
/// over a blurred page, and the rows come in sections with SF Symbols,
/// a Copy submenu and the destructive row last, in red.
///
/// **Who owns what:** the page owns the rows (`src/lib/native-menu.ts`),
/// their sections and glyphs (`@outl/shared/context-actions`). This class
/// recognises the hold, lifts the row, draws what the page answers and
/// reports the pick. No label, id or action is known here.
///
/// **Recognition is native, and so is the first answer to "is this a
/// target".** `configurationForMenuAtLocation` must answer synchronously,
/// before any message from this touch could arrive (a trackpad's
/// secondary click asks at mouse-down), so the page keeps this class told
/// where its targets are: `{ targets: [{ id, kind, x, y, width, height }] }`
/// in document CSS px, every visible row that is not disabled or covered,
/// re-sent after a layout change, a scroll or a mutation settles. A point
/// outside all of them returns `nil`, and WebKit keeps its own behaviour:
/// a row being edited is never listed, so its text field still selects
/// and offers Paste.
///
/// **The rows are asked for when the menu opens**, through a
/// `UIDeferredMenuElement`: `window.__outlContextMenuRows(id, x, y)` hit
/// tests the held point again (the list may be one layout old), opens the
/// menu the way the page's own hold would and returns
/// `{ token, sections: [{ section, items }] }`, an item being a row
/// `{ id, label, symbol, destructive }` or a submenu
/// `{ label, symbol, children }`. A pick answers
/// `window.__outlApplyContextMenu({ token, id })`, the menu ending without
/// one answers with `id: null`. The answer is evaluated script on
/// purpose: WKWebView runs it as a user gesture, and a row that ends in a
/// text field needs one for the keyboard to come up
/// (`lib/keyboard-keeper.ts`).
///
/// **The handshake:** the page posts `null` at boot and this class
/// answers `{ interaction: true }`. Until the page has heard it, the page
/// keeps its own hold and its own HTML sheet, so a slow mount costs the
/// native look, never the menu.
///
/// **Coordinates:** a document px times the zoom scale is a point in the
/// scroll view's content; `convert` takes it to the webview whatever the
/// scroll offset is.
///
/// **No haptic here, none in the page:** the interaction buzzes itself.
@objc(OutlContextMenu)
public final class OutlContextMenu: NSObject {

    private static let handlerName = "outlContextMenu"
    private static let shared = OutlContextMenu()

    fileprivate weak var registeredOn: WKWebView?
    private var retries = 0
    private lazy var bridge = OutlContextMenuBridge { [weak self] body in
        self?.receive(body)
    }
    private lazy var delegate = OutlContextMenuDelegate(owner: self)
    private var interaction: UIContextMenuInteraction?

    /// Where the page's menu targets are, in document CSS px.
    fileprivate struct Target {
        let id: Int
        let rect: CGRect
    }
    fileprivate var targets: [Target] = []
    /// The interaction the delegate configured last, so rows that come
    /// back after its menu ended are answered "dismissed", not shown.
    fileprivate var menuSeq = 0
    fileprivate var liveMenu: Int?
    /// The menu on screen, once its rows arrived.
    fileprivate var shownToken: Int?
    /// The token a row was picked for, so the menu ending does not also
    /// answer "dismissed" for it.
    fileprivate var pickedToken: Int?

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
            if retries >= 50 {
                NSLog("[outl] context menu: window/webview never mounted")
                return
            }
            retries += 1
            DispatchQueue.main.asyncAfter(deadline: .now() + 0.1) {
                self.attach()
            }
            return
        }
        guard registeredOn !== web else { return }
        if let old = registeredOn {
            old.configuration.userContentController
                .removeScriptMessageHandler(forName: Self.handlerName)
            if let interaction { old.removeInteraction(interaction) }
        }
        web.configuration.userContentController.add(bridge, name: Self.handlerName)
        let next = UIContextMenuInteraction(delegate: delegate)
        web.addInteraction(next)
        interaction = next
        registeredOn = web
        targets = []
        announce()
    }

    private func receive(_ body: Any) {
        guard let request = body as? [String: Any] else {
            // `null`: the page's boot handshake.
            announce()
            return
        }
        guard let raw = request["targets"] as? [[String: Any]] else { return }
        targets = raw.compactMap { t in
            guard let id = (t["id"] as? NSNumber)?.intValue,
                  let x = (t["x"] as? NSNumber)?.doubleValue,
                  let y = (t["y"] as? NSNumber)?.doubleValue,
                  let w = (t["width"] as? NSNumber)?.doubleValue,
                  let h = (t["height"] as? NSNumber)?.doubleValue
            else { return nil }
            return Target(id: id, rect: CGRect(x: x, y: y, width: w, height: h))
        }
    }

    /// The target under `location` (webview coordinates), last listed wins.
    fileprivate func target(at location: CGPoint, in web: WKWebView) -> Target? {
        targets.last { rectInWeb($0.rect, web).contains(location) }
    }

    /// A webview point in document CSS px, the inverse of `rectInWeb`.
    fileprivate func documentPoint(_ location: CGPoint, _ web: WKWebView) -> CGPoint {
        let zoom = max(web.scrollView.zoomScale, 0.01)
        let content = web.convert(location, to: web.scrollView)
        return CGPoint(x: content.x / zoom, y: content.y / zoom)
    }

    private func announce() {
        registeredOn?.evaluateJavaScript(
            "window.__outlContextMenu={interaction:true};"
                + "window.__outlApplyContextMenu&&window.__outlApplyContextMenu(window.__outlContextMenu);",
            completionHandler: nil
        )
    }

    /// A rect in document CSS px, in the webview's coordinates.
    fileprivate func rectInWeb(_ doc: CGRect, _ web: WKWebView) -> CGRect {
        let zoom = web.scrollView.zoomScale
        let content = CGRect(
            x: doc.minX * zoom, y: doc.minY * zoom,
            width: doc.width * zoom, height: doc.height * zoom
        )
        return web.scrollView.convert(content, to: web)
    }

    /// Asks the page for the rows of target `id`, held at `point` (document
    /// px), and builds the menu of interaction `seq`.
    fileprivate func rows(
        for id: Int, at point: CGPoint, seq: Int,
        _ completion: @escaping ([UIMenuElement]) -> Void
    ) {
        guard let web = registeredOn else {
            completion([])
            return
        }
        web.evaluateJavaScript(
            "window.__outlContextMenuRows?window.__outlContextMenuRows(\(id),\(point.x),\(point.y)):null"
        ) { [weak self] result, _ in
            guard let self,
                  let json = result as? String,
                  let data = json.data(using: .utf8),
                  let reply = try? JSONSerialization.jsonObject(with: data) as? [String: Any],
                  let token = (reply["token"] as? NSNumber)?.intValue,
                  let sections = reply["sections"] as? [[String: Any]],
                  !sections.isEmpty
            else {
                // Nothing there opens a menu (gone, covered, refused).
                completion([])
                DispatchQueue.main.async {
                    guard let self, self.liveMenu == seq else { return }
                    self.interaction?.dismissMenu()
                }
                return
            }
            guard self.liveMenu == seq else {
                // The menu ended while the page was answering: the page
                // already opened its side, so close it.
                completion([])
                self.reply(token: token, id: nil)
                return
            }
            self.shownToken = token
            self.pickedToken = nil
            completion(sections.map { self.section($0, token: token) })
        }
    }

    private func section(_ raw: [String: Any], token: Int) -> UIMenuElement {
        let items = (raw["items"] as? [[String: Any]] ?? []).compactMap { item($0, token: token) }
        return UIMenu(title: "", options: .displayInline, children: items)
    }

    private func item(_ raw: [String: Any], token: Int) -> UIMenuElement? {
        guard let label = raw["label"] as? String else { return nil }
        let image = (raw["symbol"] as? String).flatMap { UIImage(systemName: $0) }
        if let children = raw["children"] as? [[String: Any]] {
            return UIMenu(
                title: label,
                image: image,
                children: children.compactMap { item($0, token: token) }
            )
        }
        guard let id = raw["id"] as? String else { return nil }
        let destructive = raw["destructive"] as? Bool ?? false
        return UIAction(
            title: label,
            image: image,
            attributes: destructive ? .destructive : []
        ) { [weak self] _ in
            self?.pickedToken = token
            self?.reply(token: token, id: id)
        }
    }

    /// The menu went away. Answers "dismissed" unless a row was picked;
    /// the page still runs a pick that UIKit reports after this.
    fileprivate func menuEnded() {
        guard let token = shownToken else { return }
        shownToken = nil
        if pickedToken != token { reply(token: token, id: nil) }
    }

    /// The held row, cut out of the page, so it lifts.
    fileprivate func preview(for configuration: UIContextMenuConfiguration) -> UITargetedPreview? {
        guard let web = registeredOn,
              let id = (configuration.identifier as? NSNumber)?.intValue,
              let held = targets.first(where: { $0.id == id })
        else { return nil }
        let rect = rectInWeb(held.rect, web).intersection(web.bounds)
        guard !rect.isNull, !rect.isEmpty,
              let snapshot = web.resizableSnapshotView(
                  from: rect, afterScreenUpdates: false, withCapInsets: .zero
              )
        else { return nil }
        let parameters = UIPreviewParameters()
        parameters.visiblePath = UIBezierPath(roundedRect: snapshot.bounds, cornerRadius: 12)
        parameters.backgroundColor = .clear
        let target = UIPreviewTarget(container: web, center: CGPoint(x: rect.midX, y: rect.midY))
        return UITargetedPreview(view: snapshot, parameters: parameters, target: target)
    }

    private func reply(token: Int, id: String?) {
        guard let web = registeredOn else { return }
        let payload: [String: Any] = ["token": token, "id": id ?? NSNull()]
        guard let data = try? JSONSerialization.data(withJSONObject: payload),
              let json = String(data: data, encoding: .utf8)
        else { return }
        web.evaluateJavaScript(
            "window.__outlApplyContextMenu&&window.__outlApplyContextMenu(\(json));",
            completionHandler: nil
        )
    }
}

/// The interaction's delegate. Private for the same reason as the
/// bridge: a public delegate puts the protocol in `outl-Swift.h`.
private final class OutlContextMenuDelegate: NSObject, UIContextMenuInteractionDelegate {
    private weak var owner: OutlContextMenu?

    init(owner: OutlContextMenu) {
        self.owner = owner
        super.init()
    }

    func contextMenuInteraction(
        _ interaction: UIContextMenuInteraction,
        configurationForMenuAtLocation location: CGPoint
    ) -> UIContextMenuConfiguration? {
        guard let owner, let web = owner.registeredOn,
              let target = owner.target(at: location, in: web)
        else { return nil }
        let id = target.id
        let point = owner.documentPoint(location, web)
        owner.menuSeq += 1
        let seq = owner.menuSeq
        owner.liveMenu = seq
        let config = UIContextMenuConfiguration(
            identifier: NSNumber(value: id),
            previewProvider: nil
        ) { [weak owner] _ in
            UIMenu(children: [
                UIDeferredMenuElement.uncached { completion in
                    guard let owner else {
                        completion([])
                        return
                    }
                    owner.rows(for: id, at: point, seq: seq, completion)
                },
            ])
        }
        // The page's order is the order drawn: Toggle TODO first, Delete
        // last, even when the menu opens above the lifted row.
        config.preferredMenuElementOrder = .fixed
        return config
    }

    func contextMenuInteraction(
        _ interaction: UIContextMenuInteraction,
        configuration: UIContextMenuConfiguration,
        highlightPreviewForItemWithIdentifier identifier: any NSCopying
    ) -> UITargetedPreview? {
        owner?.preview(for: configuration)
    }

    func contextMenuInteraction(
        _ interaction: UIContextMenuInteraction,
        configuration: UIContextMenuConfiguration,
        dismissalPreviewForItemWithIdentifier identifier: any NSCopying
    ) -> UITargetedPreview? {
        owner?.preview(for: configuration)
    }

    func contextMenuInteraction(
        _ interaction: UIContextMenuInteraction,
        willEndFor configuration: UIContextMenuConfiguration,
        animator: (any UIContextMenuInteractionAnimating)?
    ) {
        // At once, not in the completion: rows landing during the fade
        // belong to a menu that is already going.
        owner?.liveMenu = nil
        guard let animator else {
            owner?.menuEnded()
            return
        }
        animator.addCompletion { [weak owner] in owner?.menuEnded() }
    }
}

/// Receives the page's messages. Private for the same reason as
/// `OutlTextScaleBridge`: a public `WKScriptMessageHandler` puts the
/// protocol in the generated `outl-Swift.h`.
private final class OutlContextMenuBridge: NSObject, WKScriptMessageHandler {
    private let onMessage: (Any) -> Void

    init(onMessage: @escaping (Any) -> Void) {
        self.onMessage = onMessage
        super.init()
    }

    func userContentController(
        _ userContentController: WKUserContentController,
        didReceive message: WKScriptMessage
    ) {
        onMessage(message.body)
    }
}
