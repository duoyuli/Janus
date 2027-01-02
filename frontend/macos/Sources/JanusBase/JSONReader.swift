import Foundation

/// Reads JSON text straight into `JSON`. By way of JSONSerialization every value is made twice, as an object of Foundation's
/// and then as one of Swift's, which took four times as long; and every reply of the server and every event is read here.
/// It takes what the standard (RFC 8259) takes and nothing more.
struct JSONReader {
    /// Foundation's own, for the words the person may see.
    private static let wrong = CocoaError(.propertyListReadCorrupt)
    /// A page's worth of brackets must not run out of stack. The server reads nothing deeper than 128 itself (serde_json).
    private static let deepest = 200

    private let text: UnsafeBufferPointer<UInt8>
    private var at = 0
    private var depth = 0

    static func read(_ data: Data) throws -> JSON {
        try data.withUnsafeBytes { bytes in
            var reader = JSONReader(text: bytes.bindMemory(to: UInt8.self))
            if reader.text.starts(with: [0xEF, 0xBB, 0xBF]) { reader.at = 3 }
            let all = try reader.value()
            guard reader.next() == nil else { throw wrong }
            return all
        }
    }

    private init(text: UnsafeBufferPointer<UInt8>) { self.text = text }

    private var byte: UInt8? { at < text.count ? text[at] : nil }

    /// The next byte that is not a space, left where it is.
    private mutating func next() -> UInt8? {
        while let b = byte {
            guard b == 0x20 || b == 0x0A || b == 0x0D || b == 0x09 else { return b }
            at += 1
        }
        return nil
    }

    private mutating func value() throws -> JSON {
        switch next() {
        case UInt8(ascii: "\""): return .string(try string())
        case UInt8(ascii: "{"): return try object()
        case UInt8(ascii: "["): return try array()
        case UInt8(ascii: "t"): return try word("true", .bool(true))
        case UInt8(ascii: "f"): return try word("false", .bool(false))
        case UInt8(ascii: "n"): return try word("null", .null)
        default: return .number(try number())
        }
    }

    private mutating func word(_ word: StaticString, _ value: JSON) throws -> JSON {
        let n = word.utf8CodeUnitCount
        guard at + n <= text.count, memcmp(text.baseAddress! + at, word.utf8Start, n) == 0 else { throw Self.wrong }
        at += n
        return value
    }

    private mutating func object() throws -> JSON {
        var fields: [String: JSON] = [:]
        try items(until: UInt8(ascii: "}")) { reader in
            guard reader.next() == UInt8(ascii: "\"") else { throw Self.wrong }
            let key = try reader.string()
            guard reader.next() == UInt8(ascii: ":") else { throw Self.wrong }
            reader.at += 1
            fields[key] = try reader.value()
        }
        return .object(fields)
    }

    private mutating func array() throws -> JSON {
        var items: [JSON] = []
        try self.items(until: UInt8(ascii: "]")) { items.append(try $0.value()) }
        return .array(items)
    }

    /// What stands between the bracket it is at and `end`, with commas between.
    private mutating func items(until end: UInt8, _ item: (inout JSONReader) throws -> Void) throws {
        depth += 1
        defer { depth -= 1 }
        guard depth <= Self.deepest else { throw Self.wrong }
        at += 1
        if next() == end { at += 1; return }
        while true {
            try item(&self)
            let b = next()
            at += 1
            if b == end { return }
            guard b == UInt8(ascii: ",") else { throw Self.wrong }
        }
    }

    private mutating func number() throws -> Double {
        let start = at
        if byte == UInt8(ascii: "-") { at += 1 }
        let first = at, whole = try digits()
        guard at == first + 1 || text[first] != UInt8(ascii: "0") else { throw Self.wrong }
        // Up to fifteen digits add up without rounding.
        var exact = at - first <= 15
        if byte == UInt8(ascii: ".") {
            exact = false
            at += 1
            _ = try digits()
        }
        if let b = byte, b | 0x20 == UInt8(ascii: "e") {
            exact = false
            at += 1
            if byte == UInt8(ascii: "+") || byte == UInt8(ascii: "-") { at += 1 }
            _ = try digits()
        }
        if exact { return first > start ? -whole : whole }
        guard let n = Double(String(decoding: text[start..<at], as: UTF8.self)), n.isFinite else { throw Self.wrong }
        return n
    }

    /// One digit at least, added up.
    private mutating func digits() throws -> Double {
        let start = at
        var sum = 0.0
        while let b = byte, b >= UInt8(ascii: "0"), b <= UInt8(ascii: "9") {
            sum = sum * 10 + Double(b - UInt8(ascii: "0"))
            at += 1
        }
        guard at > start else { throw Self.wrong }
        return sum
    }

    /// What is between the quotes it is at.
    private mutating func string() throws -> String {
        at += 1
        let start = at
        while let b = byte, b != UInt8(ascii: "\""), b != UInt8(ascii: "\\"), b >= 0x20 { at += 1 }
        if byte == UInt8(ascii: "\"") {
            defer { at += 1 }
            return try made(UnsafeBufferPointer(rebasing: text[start..<at]))
        }
        var bytes = Array(text[start..<at])
        while let b = byte, b >= 0x20 {
            at += 1
            if b == UInt8(ascii: "\"") { return try bytes.withUnsafeBufferPointer(made) }
            if b == UInt8(ascii: "\\") { try escaped(into: &bytes) } else { bytes.append(b) }
        }
        throw Self.wrong
    }

    private func made(_ bytes: UnsafeBufferPointer<UInt8>) throws -> String {
        guard let s = String(validating: bytes, as: UTF8.self) else { throw Self.wrong }
        return s
    }

    /// What a backslash, just read, stands for.
    private mutating func escaped(into bytes: inout [UInt8]) throws {
        guard let b = byte else { throw Self.wrong }
        at += 1
        switch b {
        case UInt8(ascii: "\""), UInt8(ascii: "\\"), UInt8(ascii: "/"): bytes.append(b)
        case UInt8(ascii: "n"): bytes.append(0x0A)
        case UInt8(ascii: "t"): bytes.append(0x09)
        case UInt8(ascii: "r"): bytes.append(0x0D)
        case UInt8(ascii: "b"): bytes.append(0x08)
        case UInt8(ascii: "f"): bytes.append(0x0C)
        case UInt8(ascii: "u"):
            var code = try unit()
            // One past U+FFFF is written as two halves.
            if code & 0xFC00 == 0xD800 {
                guard byte == UInt8(ascii: "\\"), at + 1 < text.count, text[at + 1] == UInt8(ascii: "u") else { throw Self.wrong }
                at += 2
                let low = try unit()
                guard low & 0xFC00 == 0xDC00 else { throw Self.wrong }
                code = 0x10000 + (code & 0x3FF) << 10 + low & 0x3FF
            }
            guard let character = Unicode.Scalar(code) else { throw Self.wrong }
            bytes.append(contentsOf: String(character).utf8)
        default: throw Self.wrong
        }
    }

    private mutating func unit() throws -> UInt32 {
        guard at + 4 <= text.count else { throw Self.wrong }
        var code: UInt32 = 0
        for _ in 0..<4 {
            let b = text[at]
            switch b {
            case UInt8(ascii: "0")...UInt8(ascii: "9"): code = code << 4 | UInt32(b - UInt8(ascii: "0"))
            case UInt8(ascii: "a")...UInt8(ascii: "f"): code = code << 4 | UInt32(b - UInt8(ascii: "a") + 10)
            case UInt8(ascii: "A")...UInt8(ascii: "F"): code = code << 4 | UInt32(b - UInt8(ascii: "A") + 10)
            default: throw Self.wrong
            }
            at += 1
        }
        return code
    }
}
