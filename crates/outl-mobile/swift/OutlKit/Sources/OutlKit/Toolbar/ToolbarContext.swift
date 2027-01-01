import Foundation

/// What the caret is inside of, which decides the row on screen. Raw
/// values match the TS `ToolbarContext` in `@outl/shared/toolbar`.
public enum ToolbarContext: String, CaseIterable, Sendable {
    case text
    case code
    case table

    /// The middle of the row this context starts with (pinned slots
    /// excluded). Mirrors `CONTEXT_DEFAULTS`.
    public var defaultActions: [ToolbarAction] {
        switch self {
        case .text:
            return ToolbarAction.middleOrder
        case .code:
            return [
                .codeIndent,
                .codeOutdent,
                .exitFence,
                .undo,
                .redo,
                .moveUp,
                .moveDown,
                .delete,
            ]
        case .table:
            return [
                .tableNextCell,
                .tableNewRow,
                .tableNewCol,
                .undo,
                .redo,
                .bold,
                .italic,
                .code,
                .delete,
            ]
        }
    }
}

/// A command the web app says is available right now.
public struct ToolbarCommand: Equatable, Sendable {
    /// `cmd:<action>` or `plugin:<pluginId>:<commandId>`.
    public let id: String
    public let label: String

    public init(id: String, label: String) {
        self.id = id
        self.label = label
    }
}

/// `window.__outlToolbarState`, published by the web app.
public struct ToolbarWebState: Equatable, Sendable {
    public let context: ToolbarContext
    /// `nil` when the web app has not published its command list.
    public let commands: [ToolbarCommand]?

    public init(context: ToolbarContext = .text, commands: [ToolbarCommand]? = nil) {
        self.context = context
        self.commands = commands
    }

    /// Parse `JSON.stringify(window.__outlToolbarState || null)`.
    ///
    /// `"null"` (nothing published) is the default state. Returns `nil`
    /// only for an unreadable payload, so the caller keeps what it had.
    public static func parse(_ raw: String?) -> ToolbarWebState? {
        guard let raw, let data = raw.data(using: .utf8) else { return nil }
        guard
            let parsed = try? JSONSerialization.jsonObject(
                with: data,
                options: [.fragmentsAllowed]
            )
        else { return nil }
        if parsed is NSNull { return ToolbarWebState() }
        guard let object = parsed as? [String: Any] else { return nil }
        let context = (object["context"] as? String)
            .flatMap { ToolbarContext(rawValue: $0) } ?? .text
        let commands = (object["commands"] as? [Any]).map { entries in
            entries.compactMap { entry -> ToolbarCommand? in
                guard
                    let command = entry as? [String: Any],
                    let id = command["id"] as? String,
                    let label = command["label"] as? String
                else { return nil }
                return ToolbarCommand(id: id, label: label)
            }
        }
        return ToolbarWebState(context: context, commands: commands)
    }
}
