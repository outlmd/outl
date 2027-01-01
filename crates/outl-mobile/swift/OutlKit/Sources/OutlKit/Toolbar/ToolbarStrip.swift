import Foundation

/// Layout maths of the toolbar's scrolling strip. Mirrors
/// `toolbar-strip.ts` in `outl-mobile`, and both test suites read the
/// same `toolbar-strip-cases.json`.
public enum ToolbarStrip {
    public static let baseGap: Double = 4
    private static let maxGap: Double = 8
    /// Share of the cut button that stays inside the strip.
    private static let peekMin: Double = 0.55
    private static let peekMax: Double = 0.75
    public static let fadeWidth: Double = 32
    /// Mask alpha from the strip edge inwards, evenly spaced.
    public static let fadeAlphas: [Double] = [0, 0.4, 0.75, 0.94, 1]
    /// Share of a button that may sit outside the strip and still fire.
    private static let tapSlack: Double = 0.2

    public struct Layout: Equatable, Sendable {
        public let overflows: Bool
        /// Space between buttons, in points.
        public let gap: Double
        /// How much of the cut button shows at the start. 0 when none.
        public let peek: Double
    }

    /// On overflow the gap moves around the base one so the strip edge
    /// cuts through the next button and leaves most of it in view.
    public static func layout(widths: [Double], viewport: Double) -> Layout {
        let natural = widths.reduce(0, +) + baseGap * Double(max(0, widths.count - 1))
        if viewport <= 0 || natural <= viewport + 1 {
            return Layout(overflows: false, gap: baseGap, peek: 0)
        }
        var best = Layout(overflows: true, gap: baseGap, peek: 0)
        var distance = Double.infinity
        var buttons = 0.0
        // `count` whole buttons, then the one the edge cuts through.
        for count in widths.indices.dropFirst() {
            buttons += widths[count - 1]
            let next = widths[count]
            let low = (viewport - buttons - peekMax * next) / Double(count)
            let high = (viewport - buttons - peekMin * next) / Double(count)
            let gap = min(max(baseGap, low), high)
            // A tie goes to the layout with more whole buttons.
            guard gap >= 0, gap <= maxGap, abs(gap - baseGap) <= distance + 1e-9 else { continue }
            distance = abs(gap - baseGap)
            let peek = viewport - buttons - Double(count) * gap
            best = Layout(overflows: true, gap: gap, peek: peek)
        }
        return best
    }

    /// Which sides hide content, with 1pt of slack.
    public static func hiddenEdges(
        offset: Double,
        content: Double,
        viewport: Double
    ) -> (leading: Bool, trailing: Bool) {
        (offset > 1, content - viewport - offset > 1)
    }

    /// Where to scroll so a tapped button that is cut off clears the
    /// fade. `nil` when enough of it shows for the tap to fire.
    public static func revealOffset(
        start: Double,
        width: Double,
        offset: Double,
        viewport: Double,
        maxOffset: Double
    ) -> Double? {
        guard viewport > 0 else { return nil }
        let before = max(0, offset - start)
        let after = max(0, start + width - offset - viewport)
        guard before + after > width * tapSlack else { return nil }
        let target = before > 0 ? start - fadeWidth : start + width + fadeWidth - viewport
        return min(max(0, target), max(0, maxOffset))
    }
}
