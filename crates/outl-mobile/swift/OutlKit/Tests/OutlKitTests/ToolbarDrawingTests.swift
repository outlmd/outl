import XCTest
@testable import OutlKit

final class ToolbarDrawingTests: XCTestCase {
    private let drawn: [ToolbarAction: String] = [
        .codeIndent: "Indent code",
        .codeOutdent: "Outdent code",
        .exitFence: "Exit code block",
        .tableNextCell: "Next cell",
        .tableNewRow: "Add row",
        .tableNewCol: "Add column",
    ]

    func testOnlyTheContextActionsAreDrawn() {
        for action in ToolbarAction.allCases {
            XCTAssertEqual(action.drawing != nil, drawn[action] != nil, action.rawValue)
        }
    }

    func testEveryActionHasALabel() {
        for action in ToolbarAction.allCases {
            XCTAssertFalse(action.label.isEmpty, action.rawValue)
        }
        for (action, label) in drawn {
            XCTAssertEqual(action.label, label)
        }
    }

    func testEveryDrawingParsesInsideTheBox() throws {
        for action in drawn.keys {
            let segments = try XCTUnwrap(ToolbarPath.parse(try XCTUnwrap(action.drawing)))
            XCTAssertFalse(segments.isEmpty)
            for segment in segments {
                switch segment {
                case let .move(x, y), let .line(x, y):
                    XCTAssertTrue((0...24).contains(x) && (0...24).contains(y), action.rawValue)
                case .close:
                    break
                }
            }
        }
    }

    func testParsesRelativeAndImplicitCommands() {
        XCTAssertEqual(
            ToolbarPath.parse("M3 5h18v14H3zM8.5 3l4 4-4 4V2"),
            [
                .move(3, 5), .line(21, 5), .line(21, 19), .line(3, 19), .close,
                .move(8.5, 3), .line(12.5, 7), .line(8.5, 11), .line(8.5, 2),
            ]
        )
    }

    func testRejectsWhatItCannotDraw() {
        XCTAssertNil(ToolbarPath.parse("M0 0C1 1 2 2 3 3"))
        XCTAssertNil(ToolbarPath.parse("M0"))
        XCTAssertNil(ToolbarPath.parse("M0 0z 1 1"))
    }
}
