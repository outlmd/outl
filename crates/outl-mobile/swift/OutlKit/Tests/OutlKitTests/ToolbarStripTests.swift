import XCTest
@testable import OutlKit

final class ToolbarStripTests: XCTestCase {
    private struct Case: Decodable {
        let name: String
        let widths: [Double]
        let viewport: Double
        let overflows: Bool
        let gap: Double
        let cut: Double
    }

    /// The cases the web test reads.
    private func cases() throws -> [Case] {
        var dir = URL(fileURLWithPath: #filePath)
        let relative = "src/lib/toolbar-strip-cases.json"
        while dir.path != "/" {
            dir.deleteLastPathComponent()
            let file = dir.appendingPathComponent(relative)
            if FileManager.default.fileExists(atPath: file.path) {
                return try JSONDecoder().decode([Case].self, from: Data(contentsOf: file))
            }
        }
        throw XCTSkip("\(relative) not found")
    }

    func testLayoutMatchesTheSharedCases() throws {
        for item in try cases() {
            let layout = ToolbarStrip.layout(widths: item.widths, viewport: item.viewport)
            XCTAssertEqual(layout.overflows, item.overflows, item.name)
            XCTAssertEqual(layout.gap, item.gap, accuracy: 1e-6, item.name)
            XCTAssertEqual(layout.cut, item.cut, item.name)
        }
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

    func testRestsOnButtonStartsAndTheEnd() {
        let widths = [Double](repeating: 40, count: 10)
        func rest(_ offset: Double) -> Double {
            ToolbarStrip.nearestRest(offset: offset, widths: widths, gap: 4, maxOffset: 174)
        }
        XCTAssertEqual(rest(0), 0)
        XCTAssertEqual(rest(30), 44)
        XCTAssertEqual(rest(170), 174)
        XCTAssertEqual(rest(500), 174)
    }
}
