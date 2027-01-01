import Foundation

/// Layout maths of the toolbar's scrolling strip. Mirrors
/// `toolbar-strip.ts` in `outl-mobile`, and both test suites read the
/// same `toolbar-strip-cases.json`.
public enum ToolbarStrip {
    public static let minGap: Double = 4

    public struct Layout: Equatable, Sendable {
        public let overflows: Bool
        /// Space between buttons, in points.
        public let gap: Double
        /// How much of the edge button the mask hides. 0 when unknown.
        public let cut: Double
    }

    /// On overflow the gap widens until a whole number of buttons fills
    /// the strip, so hiding half of the edge button leaves half a glyph.
    public static func layout(widths: [Double], viewport: Double) -> Layout {
        let natural = widths.reduce(0, +) + minGap * Double(max(0, widths.count - 1))
        if viewport <= 0 || natural <= viewport + 1 {
            return Layout(overflows: false, gap: minGap, cut: 0)
        }
        var count = 0
        var buttons = 0.0
        for width in widths {
            if buttons + width + minGap * Double(count) > viewport { break }
            buttons += width
            count += 1
        }
        guard count >= 2 else { return Layout(overflows: true, gap: minGap, cut: 0) }
        return Layout(
            overflows: true,
            gap: (viewport - buttons) / Double(count - 1),
            cut: widths[count - 1] / 2
        )
    }

    /// Which sides hide content, with 1pt of slack.
    public static func hiddenEdges(
        offset: Double,
        content: Double,
        viewport: Double
    ) -> (leading: Bool, trailing: Bool) {
        (offset > 1, content - viewport - offset > 1)
    }

    /// The button start closest to `offset`, never past `maxOffset`.
    public static func nearestRest(
        offset: Double,
        widths: [Double],
        gap: Double,
        maxOffset: Double
    ) -> Double {
        var best = 0.0
        var start = 0.0
        for width in widths {
            let rest = min(start, max(0, maxOffset))
            if abs(rest - offset) < abs(best - offset) { best = rest }
            start += width + gap
        }
        return best
    }
}
