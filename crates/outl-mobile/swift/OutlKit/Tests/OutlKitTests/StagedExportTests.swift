import XCTest
@testable import OutlKit

final class StagedExportTests: XCTestCase {

    func testAcceptsTheStagedZip() {
        let url = URL(fileURLWithPath: "/tmp/outl-share/outl-export-2026-12-07-101500.zip")
        XCTAssertTrue(StagedExport.isDisposable(url))
    }

    func testRejectsTheExportFolder() {
        // The Markdown folder the zip was built from: same stamp, no extension.
        // This is the one the guard exists to protect.
        let url = URL(fileURLWithPath: "/tmp/x/outl-export-2026-12-07-101500")
        XCTAssertFalse(StagedExport.isDisposable(url))
    }

    func testRejectsMarkdownFile() {
        let url = URL(fileURLWithPath: "/tmp/x/outl-export-2026-12-07-101500.md")
        XCTAssertFalse(StagedExport.isDisposable(url))
    }

    func testRejectsZipWithoutThePrefix() {
        let url = URL(fileURLWithPath: "/tmp/x/notes-2026-12-07.zip")
        XCTAssertFalse(StagedExport.isDisposable(url))
    }

    func testRejectsDirectoryURL() {
        let url = URL(
            fileURLWithPath: "/tmp/x/outl-export-2026-12-07-101500.zip",
            isDirectory: true
        )
        XCTAssertFalse(StagedExport.isDisposable(url))
    }

    func testRejectsTrailingSlash() {
        let url = URL(fileURLWithPath: "/tmp/x/outl-export-x.zip/")
        XCTAssertFalse(StagedExport.isDisposable(url))
    }

    func testRejectsNonFileURL() throws {
        let url = try XCTUnwrap(URL(string: "https://example.com/outl-export-x.zip"))
        XCTAssertFalse(StagedExport.isDisposable(url))
    }
}
