import Foundation

/// Action identifiers exposed by the keyboard toolbar.
///
/// The `rawValue` is what the iOS side ships to JS via
/// `window.__outlToolbar(action)`. The Solid frontend (`Journal.tsx`)
/// switches on these exact strings, so **renaming a case here breaks
/// the runtime bridge** — keep the raw values in sync with the JS
/// handler (or change them on both sides in the same commit).
public enum ToolbarAction: String, CaseIterable, Sendable {
    case newLine
    case indent
    case outdent
    case insertRef
    case toggleTodo = "todo"
    case bold
    case italic
    case moveUp
    case moveDown
    case undo
    case redo
    case insertHash
    case insertBlock
    case code
    case delete
    case done
    // Context-only actions: offered in the code and table rows, so they
    // stay out of `defaultOrder` and out of the MFU / lock domain.
    case codeIndent
    case codeOutdent
    case exitFence
    case tableNextCell
    case tableNewRow
    case tableNewCol

    /// How a button paints: an SF Symbol or a literal glyph. A
    /// `drawing`, when there is one, wins over the symbol.
    public enum Style: Equatable, Sendable {
        case symbol(String)
        case text(String)
    }

    /// Accessibility label. Mirrors `TOOLBAR_META` in
    /// `@outl/shared/toolbar`.
    public var label: String {
        switch self {
        case .newLine: return "New line"
        case .indent: return "Indent"
        case .outdent: return "Outdent"
        case .insertRef: return "Insert reference"
        case .toggleTodo: return "Toggle TODO"
        case .bold: return "Bold"
        case .italic: return "Italic"
        case .moveUp: return "Move up"
        case .moveDown: return "Move down"
        case .undo: return "Undo"
        case .redo: return "Redo"
        case .insertHash: return "Insert hashtag"
        case .insertBlock: return "Insert block ref"
        case .code: return "Code"
        case .delete: return "Delete block"
        case .done: return "Hide keyboard"
        case .codeIndent: return "Indent code"
        case .codeOutdent: return "Outdent code"
        case .exitFence: return "Exit code block"
        case .tableNextCell: return "Next cell"
        case .tableNewRow: return "Add row"
        case .tableNewCol: return "Add column"
        }
    }

    public var style: Style {
        switch self {
        case .newLine: return .symbol("plus")
        case .indent: return .symbol("increase.indent")
        case .outdent: return .symbol("decrease.indent")
        case .insertRef: return .text("[[")
        case .toggleTodo: return .symbol("checkmark.circle")
        case .bold: return .symbol("bold")
        case .italic: return .symbol("italic")
        case .moveUp: return .symbol("arrow.up")
        case .moveDown: return .symbol("arrow.down")
        case .undo: return .symbol("arrow.uturn.left")
        case .redo: return .symbol("arrow.uturn.right")
        case .insertHash: return .text("#")
        case .insertBlock: return .text("((")
        case .code: return .symbol("chevron.left.forwardslash.chevron.right")
        case .delete: return .symbol("trash")
        case .done: return .symbol("keyboard.chevron.compact.down")
        case .codeIndent: return .symbol("arrow.right.to.line")
        case .codeOutdent: return .symbol("arrow.left.to.line")
        case .exitFence: return .symbol("rectangle.portrait.and.arrow.right")
        case .tableNextCell: return .symbol("arrow.right.square")
        case .tableNewRow: return .symbol("rectangle.split.1x2")
        case .tableNewCol: return .symbol("rectangle.split.2x1")
        }
    }

    public var isDestructive: Bool { self == .delete }

    /// Cold-start order. Used until the user has tapped enough times
    /// for MFU to take over, and as the deterministic tiebreak for
    /// actions with equal counts.
    public static let defaultOrder: [ToolbarAction] = [
        .newLine,
        .indent,
        .outdent,
        .insertRef,
        .toggleTodo,
        .bold,
        .italic,
        .moveUp,
        .moveDown,
        .undo,
        .redo,
        .insertHash,
        .insertBlock,
        .code,
        .delete,
        .done,
    ]

    /// Always sits at index 0 in the rendered row — creating a new
    /// block is the outliner's primary act, worth one tap from the
    /// thumb's resting position regardless of MFU stats.
    public static let pinnedFirst: ToolbarAction = .newLine

    /// Always sits at the last index — "hide keyboard" lives where iOS
    /// muscle memory expects "Done".
    public static let pinnedLast: ToolbarAction = .done

    /// The scrollable middle of the row: the catalog minus the two
    /// pinned slots, in cold-start order. Everything that reorders the
    /// toolbar (`ToolbarMFU`, `ToolbarLock`) permutes exactly this
    /// set, so it is defined once — a second copy of the filter is a
    /// second answer to "which buttons are allowed to move". Mirrors
    /// `MIDDLE_ORDER` in `@outl/shared/toolbar`.
    public static let middleOrder: [ToolbarAction] = defaultOrder.filter {
        $0 != pinnedFirst && $0 != pinnedLast
    }
}
