import XCTest

@testable import OutlKit

final class SyncResumeTriggerTests: XCTestCase {
    func testTheFirstPathUpdateIsTheBaseline() {
        var online = SyncResumeTrigger()
        XCTAssertFalse(online.pathChanged(to: .satisfied(.wifi)))

        var offline = SyncResumeTrigger()
        XCTAssertFalse(offline.pathChanged(to: .unsatisfied))
    }

    func testRegainingTheNetworkSignals() {
        var trigger = SyncResumeTrigger()
        _ = trigger.pathChanged(to: .unsatisfied)
        XCTAssertTrue(trigger.pathChanged(to: .satisfied(.wifi)))
    }

    func testChangingTheInterfaceTypeSignals() {
        var trigger = SyncResumeTrigger()
        _ = trigger.pathChanged(to: .satisfied(.wifi))
        XCTAssertTrue(trigger.pathChanged(to: .satisfied(.cellular)))
        XCTAssertTrue(trigger.pathChanged(to: .satisfied(.wifi)))
    }

    func testARepeatedPathDoesNotSignal() {
        var trigger = SyncResumeTrigger()
        _ = trigger.pathChanged(to: .satisfied(.wifi))
        XCTAssertFalse(trigger.pathChanged(to: .satisfied(.wifi)))
    }

    func testLosingTheNetworkDoesNotSignal() {
        var trigger = SyncResumeTrigger()
        _ = trigger.pathChanged(to: .satisfied(.wifi))
        XCTAssertFalse(trigger.pathChanged(to: .unsatisfied))
        XCTAssertFalse(trigger.pathChanged(to: .unsatisfied))
    }

    func testBackgroundChangesAreRecordedButDoNotSignal() {
        var trigger = SyncResumeTrigger()
        _ = trigger.pathChanged(to: .satisfied(.wifi))
        trigger.enteredBackground()
        XCTAssertFalse(trigger.pathChanged(to: .unsatisfied))
        XCTAssertFalse(trigger.pathChanged(to: .satisfied(.cellular)))

        // Recorded: back in front, the same path is a repeat.
        _ = trigger.enteredForeground()
        XCTAssertFalse(trigger.pathChanged(to: .satisfied(.cellular)))

        var launchedInBackground = SyncResumeTrigger(inBackground: true)
        _ = launchedInBackground.pathChanged(to: .unsatisfied)
        XCTAssertFalse(launchedInBackground.pathChanged(to: .satisfied(.wifi)))
    }

    func testReturningToTheForegroundAlwaysSignals() {
        var trigger = SyncResumeTrigger()
        XCTAssertTrue(trigger.enteredForeground(), "before any path update")

        _ = trigger.pathChanged(to: .satisfied(.wifi))
        trigger.enteredBackground()
        XCTAssertTrue(trigger.enteredForeground(), "with an unchanged path")

        trigger.enteredBackground()
        _ = trigger.pathChanged(to: .unsatisfied)
        XCTAssertTrue(trigger.enteredForeground(), "with no network")
    }
}
