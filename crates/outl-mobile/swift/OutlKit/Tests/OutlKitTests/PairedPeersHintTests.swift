import XCTest

@testable import OutlKit

final class PairedPeersHintTests: XCTestCase {
    private var suiteName: String!
    private var defaults: UserDefaults!
    private var hint: PairedPeersHint!

    override func setUpWithError() throws {
        suiteName = "outl-paired-peers-hint-\(UUID().uuidString)"
        defaults = try XCTUnwrap(UserDefaults(suiteName: suiteName))
        hint = PairedPeersHint(defaults: defaults)
    }

    override func tearDownWithError() throws {
        defaults.removePersistentDomain(forName: suiteName)
    }

    /// The key as the hint stores it, read back without going through the hint.
    private var stored: Bool? {
        defaults.object(forKey: PairedPeersHint.defaultsKey) as? Bool
    }

    // MARK: - Unknown live count (a cold background launch)

    func testUnknownWithNoHintSkips() {
        XCTAssertNil(stored)
        XCTAssertEqual(hint.decision(liveCount: -1), .skip)
    }

    func testUnknownAfterARecordedPositiveSchedules() {
        hint.record(liveCount: 2)
        XCTAssertEqual(hint.decision(liveCount: -1), .schedule)
    }

    /// The confirmed zero already cancelled the request; asking again on
    /// every cold launch would be a cancel with nothing to cancel.
    func testUnknownAfterARecordedZeroSkipsWithoutCancelling() {
        hint.record(liveCount: 0)
        XCTAssertEqual(hint.decision(liveCount: -1), .skip)
    }

    /// A device that never saw a peer has nothing to arm for, so an unknown
    /// count with no stored hint skips. Once any live count has been recorded
    /// as positive, the same unknown count schedules.
    func testUnknownSkipsUntilAPositiveCountIsRecorded() {
        XCTAssertNil(stored)
        XCTAssertEqual(hint.decision(liveCount: -1), .skip)

        hint.record(liveCount: 1)
        XCTAssertEqual(hint.decision(liveCount: -1), .schedule)
    }

    // MARK: - Known live count

    func testLiveZeroCancelsAndRecordsFalse() {
        hint.record(liveCount: 3)
        XCTAssertEqual(hint.decision(liveCount: 0), .cancelConfirmedZero)
        hint.record(liveCount: 0)
        XCTAssertEqual(stored, false)
        XCTAssertEqual(hint.decision(liveCount: -1), .skip)
    }

    /// Deciding does not write: the caller records the count it read, and the
    /// two are separate calls.
    func testDecidingDoesNotWriteTheHint() {
        _ = hint.decision(liveCount: 4)
        _ = hint.decision(liveCount: 0)
        XCTAssertNil(stored)
    }

    func testLivePositiveSchedulesAndRecordsTrue() {
        XCTAssertEqual(hint.decision(liveCount: 1), .schedule)
        hint.record(liveCount: 1)
        XCTAssertEqual(stored, true)
        XCTAssertEqual(hint.decision(liveCount: 7), .schedule)
        hint.record(liveCount: 7)
        XCTAssertEqual(stored, true)
    }

    /// The live count wins over a stale hint in both directions.
    func testLiveCountOverridesTheHint() {
        hint.record(liveCount: 0)
        XCTAssertEqual(hint.decision(liveCount: 2), .schedule)

        hint.record(liveCount: 2)
        XCTAssertEqual(hint.decision(liveCount: 0), .cancelConfirmedZero)
    }

    // MARK: - Unknown never overwrites

    func testUnknownNeverOverwritesAPositive() {
        hint.record(liveCount: 1)
        hint.record(liveCount: -1)
        XCTAssertEqual(stored, true)
    }

    func testUnknownNeverOverwritesAZero() {
        hint.record(liveCount: 0)
        hint.record(liveCount: -1)
        XCTAssertEqual(stored, false)
    }

    func testUnknownNeverCreatesAHint() {
        hint.record(liveCount: -1)
        XCTAssertNil(stored)
    }

    // MARK: - Isolation

    /// Two hints on different keys do not see each other, which is what the
    /// injected key is for.
    func testADifferentKeyIsADifferentHint() {
        let other = PairedPeersHint(defaults: defaults, key: "outl.tests.other-key")
        hint.record(liveCount: 1)
        XCTAssertEqual(other.decision(liveCount: -1), .skip)
    }
}
