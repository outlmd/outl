import Foundation

/// The guard behind "the share sheet may delete what it staged, and nothing else".
///
/// Exporting hands the share sheet a single `outl-export-<stamp>.zip` that was
/// built in a scratch folder only for that hand-off, so the app removes it
/// once the sheet closes, whether the user shared or cancelled.
/// The Markdown folder the zip was built from sits next to it under a nearly
/// identical name (`outl-export-<stamp>`, no extension), and deleting that one
/// would destroy the user's export. So the delete asks this first, and the
/// answer is deliberately narrow: a regular file path, the staging prefix, the
/// `.zip` suffix.
public enum StagedExport {

    static let prefix = "outl-export-"
    static let suffix = ".zip"

    /// True only for a file URL naming `outl-export-*.zip` that is not a
    /// directory path.
    ///
    /// Anything else, including a URL that came from somewhere else entirely,
    /// is refused so the caller leaves it alone.
    public static func isDisposable(_ url: URL) -> Bool {
        guard url.isFileURL,
              !url.hasDirectoryPath,
              !url.absoluteString.hasSuffix("/")
        else { return false }
        let name = url.lastPathComponent
        return name.hasPrefix(prefix) && name.hasSuffix(suffix)
    }
}
