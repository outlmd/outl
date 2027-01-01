import OutlKit
import UIKit

/// The toolbar's scrolling middle, with the same cue as the web
/// `FadingScrollRow`: on overflow the edge cuts through the next
/// button, fades it and marks it with a chevron. `OutlKit.ToolbarStrip`
/// owns the maths.
final class OutlFadingStrip: UIView, UIScrollViewDelegate {
    /// Holds the mask. The scroll view's own layer moves with the
    /// offset, so a mask on it would scroll away.
    private let maskHost = UIView()
    private let scroll = UIScrollView()
    private let stack = UIStackView()
    private let fadeMask = CAGradientLayer()
    private let leadingChevron = OutlFadingStrip.chevron("chevron.left")
    private let trailingChevron = OutlFadingStrip.chevron("chevron.right")

    private var widths: [Double] = []
    private var layout = ToolbarStrip.layout(widths: [], viewport: 0)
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
        stack.spacing = CGFloat(ToolbarStrip.minGap)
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
        addSubview(leadingChevron)
        addSubview(trailingChevron)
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
        widths = stack.arrangedSubviews.map {
            Double($0.systemLayoutSizeFitting(UIView.layoutFittingCompressedSize).width)
        }
        layout = ToolbarStrip.layout(widths: widths, viewport: Double(bounds.width))
        stack.spacing = CGFloat(layout.gap)
        scroll.layoutIfNeeded()
        if itemsChanged || bounds.size != laidOutSize {
            itemsChanged = false
            laidOutSize = bounds.size
            scroll.contentOffset.x = rest(near: scroll.contentOffset.x)
        }
        updateEdges()
    }

    func scrollViewDidScroll(_ scrollView: UIScrollView) {
        updateEdges()
    }

    func scrollViewWillEndDragging(
        _ scrollView: UIScrollView,
        withVelocity velocity: CGPoint,
        targetContentOffset: UnsafeMutablePointer<CGPoint>
    ) {
        guard layout.overflows else { return }
        targetContentOffset.pointee.x = rest(near: targetContentOffset.pointee.x)
    }

    private func rest(near offset: CGFloat) -> CGFloat {
        CGFloat(ToolbarStrip.nearestRest(
            offset: Double(offset),
            widths: widths,
            gap: layout.gap,
            maxOffset: Double(scroll.contentSize.width - scroll.bounds.width)
        ))
    }

    private func updateEdges() {
        let hidden = ToolbarStrip.hiddenEdges(
            offset: Double(scroll.contentOffset.x),
            content: Double(scroll.contentSize.width),
            viewport: Double(scroll.bounds.width)
        )
        // Same fallback as the web when the cut is unknown.
        let cut = layout.cut > 0 ? CGFloat(layout.cut) : 20
        leadingChevron.isHidden = !hidden.leading
        trailingChevron.isHidden = !hidden.trailing
        leadingChevron.frame = CGRect(x: 0, y: 0, width: cut, height: bounds.height)
        trailingChevron.frame = CGRect(
            x: bounds.width - cut, y: 0, width: cut, height: bounds.height
        )

        CATransaction.begin()
        CATransaction.setDisableActions(true)
        defer { CATransaction.commit() }
        guard bounds.width > 0, hidden.leading || hidden.trailing else {
            maskHost.layer.mask = nil
            return
        }
        // Nothing up to the middle of the edge button, then a wide ramp
        // over its other half. Only alpha matters, so no dark variant.
        let solid = UIColor.black.cgColor
        let faint = UIColor.black.withAlphaComponent(0.45).cgColor
        let clear = UIColor.black.withAlphaComponent(0).cgColor
        let hard = min(cut / bounds.width, 0.5)
        let soft = min(cut * 2.5 / bounds.width, 0.5)
        let leading = hidden.leading ? [clear, clear, faint, solid] : [solid, solid, solid, solid]
        let trailing = hidden.trailing ? [solid, faint, clear, clear] : [solid, solid, solid, solid]
        fadeMask.frame = maskHost.bounds
        fadeMask.colors = leading + trailing
        fadeMask.locations = [0, hard, hard, soft, 1 - soft, 1 - hard, 1 - hard, 1]
            .map { NSNumber(value: Double($0)) }
        maskHost.layer.mask = fadeMask
    }

    /// Decorative: taps fall through to the button underneath, and
    /// VoiceOver skips it.
    private static func chevron(_ name: String) -> UIImageView {
        let config = UIImage.SymbolConfiguration(pointSize: 10, weight: .bold)
        let view = UIImageView(image: UIImage(systemName: name, withConfiguration: config))
        view.contentMode = .center
        view.tintColor = .secondaryLabel
        view.isUserInteractionEnabled = false
        view.isAccessibilityElement = false
        view.isHidden = true
        return view
    }
}
