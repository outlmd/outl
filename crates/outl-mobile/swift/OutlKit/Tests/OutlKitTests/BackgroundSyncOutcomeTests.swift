import XCTest

@testable import OutlKit

final class BackgroundSyncOutcomeTests: XCTestCase {
    /// Every code Rust can return, in the order the contract lists them.
    private let table: [(code: Int32, outcome: BackgroundSyncOutcome)] = [
        (0, .synced),
        (1, .nothingPending),
        (2, .transportNotReady),
        (3, .noTransport),
        (4, .timedOut),
        (5, .expired),
        (6, .unreachable),
    ]

    func testEveryCodeMapsToItsCase() {
        for entry in table {
            XCTAssertEqual(BackgroundSyncOutcome(code: entry.code), entry.outcome, "code \(entry.code)")
            XCTAssertEqual(entry.outcome.rawValue, entry.code, "raw value of \(entry.outcome)")
        }
    }

    /// Nothing outside the table maps, in either direction, so a case added
    /// to the enum without a row here (or the reverse) fails this test.
    func testOnlyTheTabledCodesMap() {
        let known = Set(table.map { $0.code })
        for code in Int32(-10)...Int32(20) {
            XCTAssertEqual(
                BackgroundSyncOutcome(code: code) != nil,
                known.contains(code),
                "code \(code)"
            )
        }
    }

    func testUnknownCodesAreNilAndNeverReportSuccess() {
        for code: Int32 in [-1, -2, 7, 8, 100, Int32.max, Int32.min] {
            XCTAssertNil(BackgroundSyncOutcome(code: code), "code \(code)")
            XCTAssertFalse(BackgroundSyncOutcome.reportsSuccess(code: code), "code \(code)")
        }
    }

    func testOnlySyncedAndNothingPendingReportSuccess() {
        let succeeding: Set<Int32> = [0, 1]
        for entry in table {
            XCTAssertEqual(
                entry.outcome.reportsSuccess,
                succeeding.contains(entry.code),
                "\(entry.outcome)"
            )
        }
    }

    /// The raw-code helper is the one the app calls, so it must agree with
    /// the property for every code in the table.
    func testRawCodeHelperAgreesWithTheProperty() {
        for entry in table {
            XCTAssertEqual(
                BackgroundSyncOutcome.reportsSuccess(code: entry.code),
                entry.outcome.reportsSuccess,
                "code \(entry.code)"
            )
        }
    }

    /// A pass the transport was not ready for, that never started or never
    /// finished, or that reached no peer, did not sync anything, and iOS must
    /// not be told otherwise.
    func testNotReadyMissingTimedOutAndUnreachableAreFailures() {
        XCTAssertFalse(BackgroundSyncOutcome.reportsSuccess(code: 2))
        XCTAssertFalse(BackgroundSyncOutcome.reportsSuccess(code: 3))
        XCTAssertFalse(BackgroundSyncOutcome.reportsSuccess(code: 4))
        XCTAssertFalse(BackgroundSyncOutcome.reportsSuccess(code: 6))
    }

    func testWindowKindRawValues() {
        XCTAssertEqual(BackgroundWindowKind.refresh.rawValue, 0)
        XCTAssertEqual(BackgroundWindowKind.processing.rawValue, 1)
        XCTAssertEqual(BackgroundWindowKind.flush.rawValue, 2)
    }

    func testWindowKindRejectsAnUnknownValue() {
        XCTAssertNil(BackgroundWindowKind(rawValue: 3))
        XCTAssertNil(BackgroundWindowKind(rawValue: UInt8.max))
    }
}
