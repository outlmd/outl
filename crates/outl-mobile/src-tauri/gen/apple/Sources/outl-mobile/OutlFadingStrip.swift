import OutlKit
import UIKit

/// The toolbar's scrolling middle, with the same cue as the web
/// `FadingScrollRow`: on overflow the edge cuts through the next
/// button and fades it, and a tap on a cut button reveals it instead of
/// firing. `OutlKit.ToolbarStrip` owns the maths.
final class OutlFadingStrip: UIView, UIScrollViewDelegate, UIGestureRecognizerDelegate {
    /// Holds the mask. The scroll view's own layer moves with the
    /// offset, so a mask on it would scroll away.
    private let maskHost = UIView()
    private let scroll = UIScrollView()
    private let stack = UIStackView()
    private let fadeMask = CAGradientLayer()

    private var laidOutSize = CGSize.zero
    private var itemsChanged = false

    override init(frame: CGRect) {
        super.init(frame: frame)
        scroll.showsHorizontalScrollIndicator = false
        scroll.showsVerticalScrollIndicator = false
        scroll.alwaysBounceHorizontal = false
        scroll.alwaysBounceVertical = false
        scroll.bounces = false
        scroll.scrollsToTop = false
        scroll.clipsToBounds = true
        scroll.delegate = self
        addSubview(maskHost)
        maskHost.addSubview(scroll)

        stack.axis = .horizontal
        stack.alignment = .center
        stack.spacing = CGFloat(ToolbarStrip.baseGap)
        stack.translatesAutoresizingMaskIntoConstraints = false
        scroll.addSubview(stack)
        NSLayoutConstraint.activate([
            stack.leadingAnchor.constraint(equalTo: scroll.leadingAnchor),
            stack.trailingAnchor.constraint(equalTo: scroll.trailingAnchor),
            stack.topAnchor.constraint(equalTo: scroll.topAnchor),
            stack.bottomAnchor.constraint(equalTo: scroll.bottomAnchor),
            stack.heightAnchor.constraint(equalTo: scroll.heightAnchor),
        ])

        fadeMask.startPoint = CGPoint(x: 0, y: 0.5)
        fadeMask.endPoint = CGPoint(x: 1, y: 0.5)

        let tap = UITapGestureRecognizer(target: self, action: #selector(revealTapped))
        tap.cancelsTouchesInView = false
        tap.delegate = self
        scroll.addGestureRecognizer(tap)
    }

    required init?(coder: NSCoder) {
        fatalError("init(coder:) not supported")
    }

    func setItems(_ views: [UIView]) {
        for view in stack.arrangedSubviews {
            stack.removeArrangedSubview(view)
            view.removeFromSuperview()
        }
        views.forEach(stack.addArrangedSubview)
        itemsChanged = true
        setNeedsLayout()
    }

    func scrollToStart() {
        scroll.contentOffset = .zero
        setNeedsLayout()
    }

    override func layoutSubviews() {
        super.layoutSubviews()
        maskHost.frame = bounds
        scroll.frame = maskHost.bounds
        let widths = stack.arrangedSubviews.map {
            Double($0.systemLayoutSizeFitting(UIView.layoutFittingCompressedSize).width)
        }
        let layout = ToolbarStrip.layout(widths: widths, viewport: Double(bounds.width))
        stack.spacing = CGFloat(layout.gap)
        scroll.layoutIfNeeded()
        if itemsChanged || bounds.size != laidOutSize {
            itemsChanged = false
            laidOutSize = bounds.size
            scroll.contentOffset.x = min(max(0, scroll.contentOffset.x), maxOffset)
        }
        updateEdges()
    }

    func scrollViewDidScroll(_ scrollView: UIScrollView) {
        updateEdges()
    }

    /// A cut button hands its touches to the scroll view, so dragging
    /// still works and the button cannot fire. VoiceOver reads whole
    /// buttons, so it keeps them.
    override func hitTest(_ point: CGPoint, with event: UIEvent?) -> UIView? {
        let hit = super.hitTest(point, with: event)
        guard hit != nil, !UIAccessibility.isVoiceOverRunning,
              revealTarget(at: stack.convert(point, from: self)) != nil
        else { return hit }
        return scroll
    }

    func gestureRecognizer(
        _ gestureRecognizer: UIGestureRecognizer,
        shouldReceive touch: UITouch
    ) -> Bool {
        !UIAccessibility.isVoiceOverRunning && revealTarget(at: touch.location(in: stack)) != nil
    }

    @objc private func revealTapped(_ tap: UITapGestureRecognizer) {
        guard let target = revealTarget(at: tap.location(in: stack)) else { return }
        scroll.setContentOffset(
            CGPoint(x: target, y: 0),
            animated: !UIAccessibility.isReduceMotionEnabled
        )
    }

    private var maxOffset: CGFloat {
        max(0, scroll.contentSize.width - scroll.bounds.width)
    }

    /// Where to scroll for the button at `point` (stack coordinates), or
    /// `nil` when there is none or it may fire.
    private func revealTarget(at point: CGPoint) -> CGFloat? {
        guard let button = stack.arrangedSubviews.first(where: { $0.frame.contains(point) })
        else { return nil }
        let target = ToolbarStrip.revealOffset(
            start: Double(button.frame.minX),
            width: Double(button.frame.width),
            offset: Double(scroll.contentOffset.x),
            viewport: Double(scroll.bounds.width),
            maxOffset: Double(maxOffset)
        )
        return target.map { CGFloat($0) }
    }

    private func updateEdges() {
        let hidden = ToolbarStrip.hiddenEdges(
            offset: Double(scroll.contentOffset.x),
            content: Double(scroll.contentSize.width),
            viewport: Double(scroll.bounds.width)
        )

        CATransaction.begin()
        CATransaction.setDisableActions(true)
        defer { CATransaction.commit() }
        guard bounds.width > 0, hidden.leading || hidden.trailing else {
            maskHost.layer.mask = nil
            return
        }
        // A side with nothing hidden stays opaque. Only alpha matters, so
        // no dark variant.
        let ramp = min(ToolbarStrip.fadeWidth / Double(bounds.width), 0.5)
        let steps = Double(ToolbarStrip.fadeAlphas.count - 1)
        let positions = ToolbarStrip.fadeAlphas.indices.map { ramp * Double($0) / steps }
        func colors(_ faded: Bool) -> [CGColor] {
            ToolbarStrip.fadeAlphas.map {
                UIColor.black.withAlphaComponent(faded ? CGFloat($0) : 1).cgColor
            }
        }
        fadeMask.frame = maskHost.bounds
        fadeMask.colors = colors(hidden.leading) + Array(colors(hidden.trailing).reversed())
        let mirrored = positions.reversed().map { 1 - $0 }
        fadeMask.locations = (positions + mirrored).map { NSNumber(value: $0) }
        maskHost.layer.mask = fadeMask
    }
}
