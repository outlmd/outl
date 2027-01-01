import OutlKit
import UIKit
import WebKit

/// Keyboard accessory toolbar shown above the iOS keyboard while a
/// block is being edited.
///
/// Bear-style: a single rounded-full pill that floats over the
/// keyboard, no dividers, no edge-to-edge bar. Buttons re-order by
/// usage — `OutlKit.ToolbarMFU` owns the ordering algorithm,
/// `OutlKit.ToolbarLock` owns the user's opt-out from it, and
/// `OutlKit.ToolbarResolver` owns what each context's row holds. This
/// file only does the UIKit rendering and the JS bridge.
///
/// **Usage never reorders the row mid-session, and a tap never does.**
/// `OutlSwizzle` keeps one instance for the whole app lifetime, so a
/// keyboard notification is what marks the start of an editing
/// session: counts, lock and layout are read then and held. Rebuilding
/// on tap (which is what this did) moved the button the user had just
/// hit out from under their finger before they could hit it again —
/// indent, indent, indent landed on three different buttons, issue
/// #269. While the keyboard is up only `window.__outlToolbarState` is
/// polled, and the row changes only when that changes what resolves
/// (the caret entered a code block or a table, or the command list
/// changed).
///
/// `keyboardWillShowNotification` is **not** one-per-session: iOS
/// re-posts it while the keyboard is on screen (input-mode switch,
/// emoji, the QuickType bar appearing — which this app keeps on).
/// Acting on every post would put the mid-session reshuffle straight
/// back. `keyboardVisible` reduces the stream to its rising edge, the
/// same guard `OutlSuggestOverlay` already keeps for the same reason.
///
/// **Tap counts live in the webview's `localStorage`, not
/// `UserDefaults`.** The bar is native but the settings sheet that
/// reads those counts is web, so a `UserDefaults` store would be
/// invisible to it: "Lock button order" would freeze a cold-start row
/// instead of the user's, and "Reset button order" would do nothing.
/// `window.__outlToolbar(action)` records the tap on the JS side, next
/// to the dispatch, which makes `dispatchToolbarAction` the single counter for
/// both bars.
///
/// Exposed to `main.mm` / `OutlSwizzle` via `@objc(OutlToolbarView)`;
/// the swizzle instantiates this and returns it as the
/// `inputAccessoryView` for the `WKContentView`.
@objc(OutlToolbarView)
public final class OutlToolbarView: UIView {

    // MARK: - Public API used by Obj-C / OutlSwizzle

    @objc public weak var webView: WKWebView?

    @objc(findWebViewIn:)
    public static func findWebView(in view: UIView?) -> WKWebView? {
        guard let view else { return nil }
        if let web = view as? WKWebView { return web }
        for sub in view.subviews {
            if let found = findWebView(in: sub) { return found }
        }
        return nil
    }

    // MARK: - Row state

    /// Counts, lock and layout as read when the keyboard appeared.
    /// Cached from the webview's `localStorage` because reading it is
    /// asynchronous and `renderRow` has to be able to run
    /// synchronously — at init there is no webview bound yet.
    private var snapshot = ToolbarStore.Snapshot()

    /// Last readable `window.__outlToolbarState`.
    private var webState = ToolbarWebState()

    /// The middle row on screen, to rebuild only on a real change.
    private var renderedItems: [ToolbarItem]?

    private var renderedContext: ToolbarContext?

    /// Whether the keyboard is currently on screen. Gates
    /// `keyboardWillShow` down to its rising edge — see the type's doc
    /// comment for why the raw notification is not a session boundary.
    private var keyboardVisible = false

    /// Bumped per editing session, so a read or poll left over from the
    /// previous one cannot touch the current row.
    private var session = 0

    // MARK: - Subviews

    /// Visual capsule background — single rounded pill behind
    /// `leftPinned`, `scroll`, and `rightPinned` so the three areas
    /// read as one toolbar.
    private let capsule = UIView()
    /// Always-visible holder for `ToolbarAction.pinnedFirst` (`.newLine`).
    /// Lives on the left edge of the capsule, outside the scroll view,
    /// so the `+` button doesn't drift off-screen when the user scrolls
    /// the middle row.
    private let leftPinned = UIStackView()
    /// Always-visible holder for `ToolbarAction.pinnedLast` (`.done`).
    /// Mirrors `leftPinned` on the right edge — "Hide keyboard" stays
    /// reachable from the thumb's resting position regardless of how
    /// far the scroll moved.
    private let rightPinned = UIStackView()
    /// Horizontal scroll for the resolved middle range of buttons.
    /// Pinned actions are deliberately **outside** this view so they
    /// stay visible at the edges; only the middle scrolls.
    private let scroll = UIScrollView()
    /// Inner stack of the scroll — populated with the middle actions
    /// (everything that isn't `pinnedFirst` / `pinnedLast`).
    private let stack = UIStackView()

    // MARK: - Init

    public override init(frame: CGRect) {
        let resolved = frame == .zero
            ? CGRect(x: 0, y: 0, width: 0, height: 56)
            : frame
        super.init(frame: resolved)
        backgroundColor = .clear
        autoresizingMask = .flexibleWidth
        setupViews()
        addPinnedButtons()
        renderRow()
        // A new editing session starts when the keyboard appears.
        let nc = NotificationCenter.default
        nc.addObserver(
            self,
            selector: #selector(keyboardWillShow(_:)),
            name: UIResponder.keyboardWillShowNotification,
            object: nil
        )
        nc.addObserver(
            self,
            selector: #selector(keyboardWillHide(_:)),
            name: UIResponder.keyboardWillHideNotification,
            object: nil
        )
    }

    deinit {
        NotificationCenter.default.removeObserver(self)
    }

    required init?(coder: NSCoder) {
        fatalError("init(coder:) not supported")
    }

    public override var intrinsicContentSize: CGSize {
        CGSize(width: UIView.noIntrinsicMetric, height: 56)
    }

    // MARK: - Layout

    private func setupViews() {
        capsule.translatesAutoresizingMaskIntoConstraints = false
        capsule.layer.cornerRadius = 22
        // The capsule deliberately does NOT clip — `clipsToBounds`
        // and `masksToBounds` are the same flag, so enabling either
        // would also clip the drop shadow. The scrollable middle
        // already clips its own content (`scroll.clipsToBounds`); the
        // pinned containers live outside the scroll and have nothing
        // to overflow.
        capsule.backgroundColor = UIColor { trait in
            trait.userInterfaceStyle == .dark
                ? UIColor(white: 0.18, alpha: 0.98)
                : UIColor(white: 1.0, alpha: 0.98)
        }
        capsule.layer.shadowColor = UIColor.black.cgColor
        capsule.layer.shadowOffset = CGSize(width: 0, height: 2)
        capsule.layer.shadowRadius = 8
        capsule.layer.shadowOpacity = 0.12
        addSubview(capsule)

        // ── Pinned containers ──────────────────────────────────────
        // Both stacks hold exactly one button each (the pinned action),
        // but UIStackView gives us free centering + the same spacing
        // rules as the middle stack so the visual rhythm matches.
        for pinned in [leftPinned, rightPinned] {
            pinned.axis = .horizontal
            pinned.alignment = .center
            pinned.spacing = 0
            pinned.translatesAutoresizingMaskIntoConstraints = false
            capsule.addSubview(pinned)
        }

        // ── Scrollable middle ─────────────────────────────────────
        scroll.translatesAutoresizingMaskIntoConstraints = false
        scroll.showsHorizontalScrollIndicator = false
        scroll.showsVerticalScrollIndicator = false
        scroll.alwaysBounceHorizontal = false
        scroll.alwaysBounceVertical = false
        scroll.bounces = false
        scroll.scrollsToTop = false
        // No cornerRadius / clipsToBounds here: the scroll lives in the
        // middle of the capsule, never touches the rounded corners. The
        // capsule itself clips so middle-row content can't bleed under
        // the pinned buttons during a scroll-overshoot.
        scroll.clipsToBounds = true
        capsule.addSubview(scroll)

        stack.axis = .horizontal
        stack.alignment = .center
        stack.spacing = 4
        stack.translatesAutoresizingMaskIntoConstraints = false
        scroll.addSubview(stack)

        NSLayoutConstraint.activate([
            capsule.leadingAnchor.constraint(equalTo: leadingAnchor, constant: 12),
            capsule.trailingAnchor.constraint(equalTo: trailingAnchor, constant: -12),
            capsule.centerYAnchor.constraint(equalTo: centerYAnchor),
            capsule.heightAnchor.constraint(equalToConstant: 44),

            // Pinned left: flush against the capsule's left edge.
            leftPinned.leadingAnchor.constraint(equalTo: capsule.leadingAnchor, constant: 8),
            leftPinned.topAnchor.constraint(equalTo: capsule.topAnchor),
            leftPinned.bottomAnchor.constraint(equalTo: capsule.bottomAnchor),

            // Pinned right: flush against the capsule's right edge.
            rightPinned.trailingAnchor.constraint(equalTo: capsule.trailingAnchor, constant: -8),
            rightPinned.topAnchor.constraint(equalTo: capsule.topAnchor),
            rightPinned.bottomAnchor.constraint(equalTo: capsule.bottomAnchor),

            // Scroll sits between the two pinned stacks. The `4pt`
            // gap on each side keeps the first/last scrolled buttons
            // from kissing the pinned buttons during a scroll.
            scroll.leadingAnchor.constraint(equalTo: leftPinned.trailingAnchor, constant: 4),
            scroll.trailingAnchor.constraint(equalTo: rightPinned.leadingAnchor, constant: -4),
            scroll.topAnchor.constraint(equalTo: capsule.topAnchor),
            scroll.bottomAnchor.constraint(equalTo: capsule.bottomAnchor),

            stack.leadingAnchor.constraint(equalTo: scroll.leadingAnchor),
            stack.trailingAnchor.constraint(equalTo: scroll.trailingAnchor),
            stack.topAnchor.constraint(equalTo: scroll.topAnchor),
            stack.bottomAnchor.constraint(equalTo: scroll.bottomAnchor),
            stack.heightAnchor.constraint(equalTo: scroll.heightAnchor),
        ])
    }

    private func addPinnedButtons() {
        leftPinned.addArrangedSubview(makeButton(for: .builtin(ToolbarAction.pinnedFirst)))
        rightPinned.addArrangedSubview(makeButton(for: .builtin(ToolbarAction.pinnedLast)))
    }

    /// Resolve the middle row and rebuild it if it differs from what is
    /// on screen. The pinned buttons never change.
    private func renderRow() {
        let context = webState.context
        let items = ToolbarResolver.resolve(
            context: context,
            snapshot: snapshot,
            commands: webState.commands
        )
        if context != renderedContext {
            renderedContext = context
            scroll.contentOffset = .zero
        }
        guard items != renderedItems else { return }
        renderedItems = items
        for view in stack.arrangedSubviews {
            stack.removeArrangedSubview(view)
            view.removeFromSuperview()
        }
        for item in items {
            stack.addArrangedSubview(makeButton(for: item))
        }
    }

    private func makeButton(for item: ToolbarItem) -> UIButton {
        let btn = UIButton(type: .system)
        switch item {
        case .builtin(let action):
            switch action.style {
            case .symbol(let name):
                setSymbol(name, on: btn)
                btn.tintColor = action.isDestructive ? .systemRed : .label
            case .text(let title):
                btn.setTitle(title, for: .normal)
                btn.setTitleColor(.label, for: .normal)
                btn.titleLabel?.font = .monospacedSystemFont(ofSize: 16, weight: .medium)
            }
        case .command:
            setSymbol("command", on: btn)
            btn.tintColor = .label
        }
        btn.accessibilityLabel = item.label
        btn.translatesAutoresizingMaskIntoConstraints = false
        NSLayoutConstraint.activate([
            btn.widthAnchor.constraint(equalToConstant: 40),
            btn.heightAnchor.constraint(equalToConstant: 38),
        ])
        let id = item.id
        btn.addAction(
            UIAction { [weak self] _ in self?.invoke(id) },
            for: .touchUpInside
        )
        return btn
    }

    private func setSymbol(_ name: String, on button: UIButton) {
        let cfg = UIImage.SymbolConfiguration(pointSize: 18, weight: .regular)
        let img = UIImage(systemName: name, withConfiguration: cfg)?
            .withRenderingMode(.alwaysTemplate)
        button.setImage(img, for: .normal)
    }

    // MARK: - Tap handling

    /// No count is written here and the row is not re-rendered — see
    /// the type's doc comment. JS records the tap into the same
    /// `localStorage` the settings sheet reads; a new order shows at
    /// the next keyboard appearance.
    private func invoke(_ id: String) {
        guard let web = resolveWebView() else { return }
        let escaped = JSStringEscape.singleQuoted(id)
        let js = "window.__outlToolbar && window.__outlToolbar('\(escaped)')"
        web.evaluateJavaScript(js, completionHandler: nil)
    }

    // MARK: - Session boundary

    /// Start of an editing session: read the stored state, lay the row
    /// out, then follow the web app's toolbar state.
    ///
    /// Guarded on the rising edge: iOS re-posts this while the keyboard
    /// is already up, and re-reading usage then is the mid-session
    /// reshuffle issue #269 was about.
    @objc private func keyboardWillShow(_ note: Notification) {
        guard !keyboardVisible else { return }
        keyboardVisible = true
        session += 1
        let current = session
        readSession(current) { [weak self] in
            self?.renderRow()
            self?.pollState(current)
        }
    }

    @objc private func keyboardWillHide(_ note: Notification) {
        keyboardVisible = false
    }

    private func isCurrent(_ id: Int) -> Bool {
        keyboardVisible && id == session
    }

    /// Pull counts, lock, layout and web state in one
    /// `evaluateJavaScript`, so they can't come from different moments
    /// (`OutlKit.ToolbarLock` explains why the bar keeps no
    /// `UserDefaults` copy).
    ///
    /// A failure (JS not ready, storage disabled) leaves the previous
    /// values in place rather than silently unlocking a bar the user
    /// locked.
    ///
    /// Resolves the webview through `resolveWebView()`, not the stored
    /// property: `OutlSwizzle.bindWebView` gives up after ~4s, and
    /// reading the property left a late-bound webview ignoring the
    /// user's lock with no error anywhere.
    private func readSession(_ id: Int, completion: @escaping () -> Void) {
        guard let web = resolveWebView() else {
            completion()
            return
        }
        let js = """
        JSON.stringify([
          localStorage.getItem('\(ToolbarMFU.storageKey)'),
          localStorage.getItem('\(ToolbarLock.storageKey)'),
          localStorage.getItem('\(ToolbarConfig.storageKey)'),
          JSON.stringify(window.__outlToolbarState || null)
        ])
        """
        web.evaluateJavaScript(js) { [weak self] result, error in
            guard let self, self.isCurrent(id) else { return }
            if error == nil, let read = ToolbarStore.parseSnapshot(result as? String) {
                self.snapshot = read.snapshot
                if let state = read.state {
                    self.webState = state
                }
            }
            completion()
        }
    }

    /// Poll `window.__outlToolbarState` every 150ms while the keyboard
    /// of session `id` is up. Never touches the session snapshot.
    private func pollState(_ id: Int) {
        guard isCurrent(id) else { return }
        guard let web = resolveWebView() else {
            schedulePoll(id)
            return
        }
        let js = "JSON.stringify(window.__outlToolbarState || null)"
        web.evaluateJavaScript(js) { [weak self] result, _ in
            guard let self, self.isCurrent(id) else { return }
            if let state = ToolbarWebState.parse(result as? String), state != self.webState {
                self.webState = state
                self.renderRow()
            }
            self.schedulePoll(id)
        }
    }

    private func schedulePoll(_ id: Int) {
        DispatchQueue.main.asyncAfter(deadline: .now() + 0.15) { [weak self] in
            self?.pollState(id)
        }
    }

    private func resolveWebView() -> WKWebView? {
        if let w = webView { return w }
        let web = Self.findWebView(in: OutlWindows.key)
        webView = web
        return web
    }
}
