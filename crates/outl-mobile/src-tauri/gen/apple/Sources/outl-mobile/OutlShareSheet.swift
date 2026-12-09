import Foundation
import OutlKit
import UIKit

/// Presents the system share sheet for one staged export file.
///
/// Rust (`ios_share.rs`) builds `outl-export-<stamp>.zip` in a scratch folder
/// and calls `outl_ios_share_file` with its path. The sheet is the only
/// consumer, so this file also owns the cleanup: once the sheet closes, by
/// sharing or by cancelling, the zip is removed. The removal goes through
/// `StagedExport.isDisposable` every time, so a path that is not the staged
/// zip (above all the exported Markdown folder next to it) is never touched.
enum OutlShareSheet {

    /// Must run on the main thread.
    static func present(path: String) {
        let url = URL(fileURLWithPath: path)

        guard let root = OutlWindows.key?.rootViewController else {
            NSLog("[outl] share sheet: no window to present from, dropping the export")
            dispose(url)
            return
        }

        // The sheet has to be presented by the view controller that is on top,
        // or UIKit refuses with "already presenting".
        var top = root
        while let presented = top.presentedViewController {
            top = presented
        }

        let sheet = UIActivityViewController(activityItems: [url], applicationActivities: nil)
        sheet.completionWithItemsHandler = { _, _, _, _ in
            dispose(url)
        }

        // iPad presents the sheet as a popover and crashes without an anchor.
        // A zero-size rect at the center with no arrow reads as a centered card.
        if let popover = sheet.popoverPresentationController {
            popover.sourceView = top.view
            popover.sourceRect = CGRect(x: top.view.bounds.midX, y: top.view.bounds.midY, width: 0, height: 0)
            popover.permittedArrowDirections = []
        }

        top.present(sheet, animated: true)
    }

    private static func dispose(_ url: URL) {
        guard StagedExport.isDisposable(url) else {
            NSLog("[outl] share sheet: refusing to delete a path that is not a staged export")
            return
        }
        try? FileManager.default.removeItem(at: url)
    }
}

// MARK: - C ABI consumed by `ios_share.rs`

@_cdecl("outl_ios_share_file")
public func outl_ios_share_file(_ path: UnsafePointer<CChar>?) {
    guard let path else { return }
    let file = String(cString: path)
    DispatchQueue.main.async {
        OutlShareSheet.present(path: file)
    }
}
