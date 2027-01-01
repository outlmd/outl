import Foundation

/// One step of a toolbar icon, in the 24x24 box the web draws in.
public enum ToolbarPathSegment: Equatable, Sendable {
    case move(Double, Double)
    case line(Double, Double)
    case close
}

extension ToolbarAction {
    /// SVG path of the actions the native bar draws itself. The same
    /// strings as `PATHS` in the web `ToolbarGlyph.tsx`. `nil` keeps
    /// the SF Symbol in `style`.
    public var drawing: String? {
        switch self {
        case .codeIndent: return "M8 3L4 7l4 4M16 3l4 4-4 4M4 18h16M17 15l3 3-3 3"
        case .codeOutdent: return "M8 3L4 7l4 4M16 3l4 4-4 4M20 18H4M7 15l-3 3 3 3"
        case .exitFence: return "M9 16H4V3h16v13h-5M8 7h8M12 11v10M8.5 17.5L12 21l3.5-3.5"
        case .tableNextCell: return "M3 5h18v14H3zM12 5v3M12 16v3M7 12h10M14 9l3 3-3 3"
        case .tableNewRow: return "M3 3h18v10H3zM3 8h18M12 3v10M12 16v6M9 19h6"
        case .tableNewCol: return "M3 3h10v18H3zM3 12h10M8 3v18M16 12h6M19 9v6"
        default: return nil
        }
    }
}

/// The subset of SVG path syntax those drawings use: `M L l H h V v z`.
public enum ToolbarPath {
    /// `nil` on anything outside the subset.
    public static func parse(_ path: String) -> [ToolbarPathSegment]? {
        let chars = Array(path)
        var index = 0
        var segments: [ToolbarPathSegment] = []
        var x = 0.0
        var y = 0.0
        var start = (x: 0.0, y: 0.0)
        var command: Character?

        func skipSeparators() {
            while index < chars.count, chars[index] == " " || chars[index] == "," {
                index += 1
            }
        }

        func number() -> Double? {
            skipSeparators()
            var text = ""
            if index < chars.count, chars[index] == "-" {
                text.append("-")
                index += 1
            }
            while index < chars.count {
                let char = chars[index]
                let isDigit = char.isASCII && char.isNumber
                guard isDigit || (char == "." && !text.contains(".")) else { break }
                text.append(char)
                index += 1
            }
            return Double(text)
        }

        while true {
            skipSeparators()
            guard index < chars.count else { return segments }
            if chars[index].isLetter {
                command = chars[index]
                index += 1
                if command == "z" {
                    segments.append(.close)
                    (x, y) = start
                    command = nil
                    continue
                }
            }
            switch command {
            case "M", "L", "l":
                guard let first = number(), let second = number() else { return nil }
                if command == "l" {
                    x += first
                    y += second
                } else {
                    x = first
                    y = second
                }
                if command == "M" {
                    start = (x, y)
                    segments.append(.move(x, y))
                    // Further pairs after a move are lines.
                    command = "L"
                    continue
                }
            case "H", "h":
                guard let value = number() else { return nil }
                x = command == "h" ? x + value : value
            case "V", "v":
                guard let value = number() else { return nil }
                y = command == "v" ? y + value : value
            default:
                return nil
            }
            segments.append(.line(x, y))
        }
    }
}
