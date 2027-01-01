import Foundation

/// Per-device toolbar layout: which buttons each context shows, in
/// which order. Read-only on this side; Settings (web) writes it. Mirrors
/// `config.ts` in `@outl/shared/toolbar`.
public struct ToolbarConfig: Equatable, Sendable {

    public struct Entry: Equatable, Sendable {
        public let order: [String]
        public let hidden: [String]

        public init(order: [String], hidden: [String]) {
            self.order = order
            self.hidden = hidden
        }
    }

    /// `localStorage` key, the same string as the TS
    /// `CONFIG_STORAGE_KEY`.
    public static let storageKey = "outl.toolbar.config.v1"

    public let contexts: [ToolbarContext: Entry]

    public init(contexts: [ToolbarContext: Entry] = [:]) {
        self.contexts = contexts
    }

    /// Never fails: anything unreadable yields the empty config, and a
    /// malformed context is dropped on its own.
    public static func parse(_ raw: String?) -> ToolbarConfig {
        guard
            let raw,
            let data = raw.data(using: .utf8),
            let parsed = try? JSONSerialization.jsonObject(with: data),
            let root = parsed as? [String: Any],
            let version = root["version"] as? NSNumber,
            // `true` bridges to `NSNumber` 1; see `ToolbarStore`.
            CFGetTypeID(version) != CFBooleanGetTypeID(),
            version.doubleValue == 1,
            let stored = root["contexts"] as? [String: Any]
        else { return ToolbarConfig() }

        var contexts: [ToolbarContext: Entry] = [:]
        for context in ToolbarContext.allCases {
            guard
                let entry = stored[context.rawValue] as? [String: Any],
                let order = entry["order"] as? [Any],
                let hidden = entry["hidden"] as? [Any]
            else { continue }
            contexts[context] = Entry(order: ids(order), hidden: ids(hidden))
        }
        return ToolbarConfig(contexts: contexts)
    }

    /// The strings in `values`, first appearance only.
    private static func ids(_ values: [Any]) -> [String] {
        var seen = Set<String>()
        return values
            .compactMap { $0 as? String }
            .filter { seen.insert($0).inserted }
    }
}

/// One button of the middle row.
public enum ToolbarItem: Equatable, Sendable {
    case builtin(ToolbarAction)
    case command(id: String, label: String)

    /// The string handed to `window.__outlToolbar`.
    public var id: String {
        switch self {
        case .builtin(let action): return action.rawValue
        case .command(let id, _): return id
        }
    }

    public var label: String {
        switch self {
        case .builtin(let action): return action.label
        case .command(_, let label): return label
        }
    }
}

/// What each context's row holds. Pinned slots are never part of it:
/// the bar renders them around the result. Mirrors
/// `resolveContextItems` in `items.ts`.
public enum ToolbarResolver {

    /// The middle of the row to render for `context`.
    ///
    /// `commands == nil` means the web app has not published its list:
    /// configured `cmd:` items still show, plugin items are skipped
    /// because nothing says their plugin is installed.
    public static func resolve(
        context: ToolbarContext,
        snapshot: ToolbarStore.Snapshot,
        commands: [ToolbarCommand]?
    ) -> [ToolbarItem] {
        let hidden = Set(snapshot.config.contexts[context]?.hidden ?? [])
        let labels = commands.map { list in
            Dictionary(list.map { ($0.id, $0.label) }, uniquingKeysWith: { _, last in last })
        }
        return orderedIds(context: context, snapshot: snapshot)
            .compactMap { id -> ToolbarItem? in
                guard !hidden.contains(id) else { return nil }
                if let action = ToolbarAction(rawValue: id) { return .builtin(action) }
                return commandItem(id: id, labels: labels)
            }
    }

    private static func orderedIds(
        context: ToolbarContext,
        snapshot: ToolbarStore.Snapshot
    ) -> [String] {
        let defaults = context.defaultActions.map(\.rawValue)
        // The lock, else usage. Only the text row follows either.
        let textOrder = ToolbarLock.resolveMiddleActions(
            counts: snapshot.counts,
            locked: snapshot.locked
        ).map(\.rawValue)
        guard let entry = snapshot.config.contexts[context] else {
            return context == .text ? textOrder : defaults
        }
        let pinned = [ToolbarAction.pinnedFirst.rawValue, ToolbarAction.pinnedLast.rawValue]
        let stored = entry.order.filter { !pinned.contains($0) }
        let order = stored + defaults.filter { !stored.contains($0) }
        guard context == .text, snapshot.locked == nil else { return order }
        // Unlocked text: usage still orders the built-ins.
        let middle = Set(ToolbarAction.middleOrder.map(\.rawValue))
        return textOrder + order.filter { !middle.contains($0) }
    }

    /// `nil` for an id this build cannot read or nothing provides.
    /// Neither plugin nor command ids may contain a colon, so the first
    /// two split a plugin id.
    private static func commandItem(id: String, labels: [String: String]?) -> ToolbarItem? {
        let parts = id.split(separator: ":", omittingEmptySubsequences: false).map(String.init)
        guard parts.count >= 2, !parts[1].isEmpty else { return nil }
        let isCommand = parts[0] == "cmd" && parts.count == 2
        let isPlugin = parts[0] == "plugin"
            && !parts.dropFirst(2).joined(separator: ":").isEmpty
        guard isCommand || isPlugin else { return nil }
        if let labels {
            return labels[id].map { ToolbarItem.command(id: id, label: $0) }
        }
        return isCommand ? .command(id: id, label: parts[1]) : nil
    }
}
