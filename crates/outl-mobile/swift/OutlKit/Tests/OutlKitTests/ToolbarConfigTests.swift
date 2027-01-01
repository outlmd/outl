import XCTest
@testable import OutlKit

/// Same cases as `config.test.ts` and `items.test.ts`. Edits are
/// written by Settings (web), so each case starts from the state those
/// edits leave in `localStorage`.
final class ToolbarConfigTests: XCTestCase {

    private let plugin = "plugin:dates:insert"
    private var commands: [ToolbarCommand] {
        [ToolbarCommand(id: plugin, label: "Insert date")]
    }
    private var middle: [String] { ToolbarAction.middleOrder.map(\.rawValue) }

    private func defaults(_ context: ToolbarContext) -> [String] {
        context.defaultActions.map(\.rawValue)
    }

    private func snapshot(
        _ context: ToolbarContext? = nil,
        order: [String] = [],
        hidden: [String] = [],
        counts: [String: Int] = [:],
        locked: [ToolbarAction]? = nil
    ) -> ToolbarStore.Snapshot {
        var contexts: [ToolbarContext: ToolbarConfig.Entry] = [:]
        if let context {
            contexts[context] = ToolbarConfig.Entry(order: order, hidden: hidden)
        }
        return ToolbarStore.Snapshot(
            counts: counts,
            locked: locked,
            config: ToolbarConfig(contexts: contexts)
        )
    }

    private func row(
        _ context: ToolbarContext,
        _ snapshot: ToolbarStore.Snapshot,
        _ available: [ToolbarCommand]?
    ) -> [String] {
        ToolbarResolver
            .resolve(context: context, snapshot: snapshot, commands: available)
            .map(\.id)
    }

    // MARK: - parse

    func testUnreadableBlobsYieldTheEmptyConfig() {
        let raws: [String?] = [
            nil, "", "{", "[]", "null",
            "{\"version\":2,\"contexts\":{}}",
            "{\"version\":true,\"contexts\":{}}",
            "{\"version\":1}",
        ]
        for raw in raws {
            XCTAssertEqual(ToolbarConfig.parse(raw), ToolbarConfig(), raw ?? "nil")
        }
    }

    func testDropsAMalformedContextAndNonStringOrRepeatedIds() {
        let raw = """
        {"version":1,"contexts":{
          "text":{"order":"bold","hidden":[]},
          "code":{"order":["undo",3,"undo","later:thing"],"hidden":[null,"redo"]},
          "other":{"order":[],"hidden":[]}
        }}
        """
        XCTAssertEqual(
            ToolbarConfig.parse(raw).contexts,
            [.code: ToolbarConfig.Entry(order: ["undo", "later:thing"], hidden: ["redo"])]
        )
    }

    // MARK: - defaults, usage and lock

    func testEachContextHasItsOwnRow() {
        for context in ToolbarContext.allCases {
            XCTAssertEqual(row(context, snapshot(), []), defaults(context))
        }
    }

    func testUnconfiguredTextFollowsUsage() {
        let used = snapshot(counts: ["redo": 1])
        XCTAssertEqual(row(.text, used, []).first, "redo")
        XCTAssertEqual(row(.code, used, []), defaults(.code))
    }

    func testLockWinsOverUsage() {
        let locked = snapshot(counts: ["redo": 1], locked: ToolbarAction.middleOrder)
        XCTAssertEqual(row(.text, locked, []), middle)
    }

    func testKeepsFollowingUsageAfterAHideOrAnAdd() {
        let edited = snapshot(
            .text,
            order: middle + [plugin],
            hidden: ["bold"],
            counts: ["redo": 1]
        )
        let ids = row(.text, edited, commands)
        XCTAssertEqual(ids.first, "redo")
        XCTAssertFalse(ids.contains("bold"))
        XCTAssertEqual(ids.last, plugin)
    }

    func testLockedTextKeepsTheConfiguredOrder() {
        let order = Array(middle.reversed())
        let reordered = snapshot(
            .text,
            order: order,
            counts: ["indent": 1],
            locked: Array(ToolbarAction.middleOrder.reversed())
        )
        XCTAssertEqual(row(.text, reordered, []), order)
    }

    func testAnotherContextReorderIsItsOwn() {
        let order = Array(defaults(.code).reversed())
        XCTAssertEqual(row(.code, snapshot(.code, order: order), []), order)
    }

    func testMissingDefaultsAreAppended() {
        let ids = row(.code, snapshot(.code, order: ["delete"]), [])
        XCTAssertEqual(ids, ["delete"] + defaults(.code).filter { $0 != "delete" })
    }

    // MARK: - hidden and pinned

    func testCanHideEveryMiddleButton() {
        let all = defaults(.code)
        let hidden = snapshot(.code, order: all, hidden: all + ["done"])
        XCTAssertEqual(row(.code, hidden, []), [])
    }

    func testNeverListsPinnedButtons() {
        let ids = row(.table, snapshot(.table, order: ["done", "bold", "newLine"]), [])
        XCTAssertFalse(ids.contains("done"))
        XCTAssertFalse(ids.contains("newLine"))
    }

    // MARK: - custom commands

    func testPluginCommandDisappearsWithItsPluginAndReturnsInPlace() {
        let added = snapshot(.code, order: [plugin] + defaults(.code))
        XCTAssertEqual(row(.code, added, []), defaults(.code))
        XCTAssertEqual(row(.code, added, commands).first, plugin)
        XCTAssertEqual(
            ToolbarResolver.resolve(context: .code, snapshot: added, commands: commands).first,
            ToolbarItem.command(id: plugin, label: "Insert date")
        )
    }

    func testUnpublishedCommandsShowCmdItemsAndSkipPluginItems() {
        let added = snapshot(.code, order: ["cmd:openSearch", plugin])
        XCTAssertEqual(row(.code, added, nil), ["cmd:openSearch"] + defaults(.code))
        XCTAssertEqual(row(.code, added, []), defaults(.code))
    }

    func testSkipsIdsThisBuildCannotRead() {
        let added = snapshot(
            .code,
            order: ["cmd:", "cmd:a:b", "plugin:x", "plugin::y", "constructor", "later:thing"]
        )
        XCTAssertEqual(row(.code, added, nil), defaults(.code))
    }

    // MARK: - web state

    func testWebStateParses() {
        XCTAssertEqual(ToolbarWebState.parse("null"), ToolbarWebState())
        XCTAssertNil(ToolbarWebState.parse(nil))
        XCTAssertNil(ToolbarWebState.parse("not json"))
        XCTAssertEqual(
            ToolbarWebState.parse("{\"context\":\"table\",\"commands\":null}"),
            ToolbarWebState(context: .table)
        )
        XCTAssertEqual(
            ToolbarWebState.parse(
                "{\"context\":\"code\",\"commands\":[{\"id\":\"cmd:a\",\"label\":\"A\"},{}]}"
            ),
            ToolbarWebState(context: .code, commands: [ToolbarCommand(id: "cmd:a", label: "A")])
        )
    }

    // MARK: - cross-language contract

    func testStorageKeyAndContextNamesMatchTheTypeScriptContract() {
        XCTAssertEqual(ToolbarConfig.storageKey, "outl.toolbar.config.v1")
        XCTAssertEqual(ToolbarContext.allCases.map(\.rawValue), ["text", "code", "table"])
    }
}
