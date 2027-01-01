import XCTest
@testable import OutlKit

final class ToolbarStripTests: XCTestCase {
    private struct Cases: Decodable {
        struct Fade: Decodable {
            let width: Double
            let alphas: [Double]
        }

        struct Layout: Decodable {
            let name: String
            let widths: [Double]
            let viewport: Double
            let overflows: Bool
            let gap: Double
            let peek: Double
        }

        struct Reveal: Decodable {
            let name: String
            let start: Double
            let width: Double
            let offset: Double
            let viewport: Double
            let maxOffset: Double
            let target: Double?
        }

        let fade: Fade
        let layouts: [Layout]
        let reveals: [Reveal]
    }

    /// The cases the web test reads.
    private func cases() throws -> Cases {
        var dir = URL(fileURLWithPath: #filePath)
        let relative = "src/lib/toolbar-strip-cases.json"
        while dir.path != "/" {
            dir.deleteLastPathComponent()
            let file = dir.appendingPathComponent(relative)
            if FileManager.default.fileExists(atPath: file.path) {
                return try JSONDecoder().decode(Cases.self, from: Data(contentsOf: file))
            }
        }
        throw XCTSkip("\(relative) not found")
    }

    func testLayoutMatchesTheSharedCases() throws {
        for item in try cases().layouts {
            let layout = ToolbarStrip.layout(widths: item.widths, viewport: item.viewport)
            XCTAssertEqual(layout.overflows, item.overflows, item.name)
            XCTAssertEqual(layout.gap, item.gap, accuracy: 1e-6, item.name)
            XCTAssertEqual(layout.peek, item.peek, accuracy: 1e-6, item.name)
        }
    }

    func testRevealMatchesTheSharedCases() throws {
        for item in try cases().reveals {
            let target = ToolbarStrip.revealOffset(
                start: item.start,
                width: item.width,
                offset: item.offset,
                viewport: item.viewport,
                maxOffset: item.maxOffset
            )
            XCTAssertEqual(target, item.target, item.name)
        }
    }

    func testFadeMatchesTheSharedRamp() throws {
        let fade = try cases().fade
        XCTAssertEqual(ToolbarStrip.fadeWidth, fade.width)
        XCTAssertEqual(ToolbarStrip.fadeAlphas, fade.alphas)
    }

    func testHiddenEdges() {
        func edges(_ offset: Double) -> [Bool] {
            let hidden = ToolbarStrip.hiddenEdges(offset: offset, content: 300, viewport: 200)
            return [hidden.leading, hidden.trailing]
        }
        XCTAssertEqual(edges(0), [false, true])
        XCTAssertEqual(edges(50), [true, true])
        XCTAssertEqual(edges(99.4), [true, false])
    }
}
