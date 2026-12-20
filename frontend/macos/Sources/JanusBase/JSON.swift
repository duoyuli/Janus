import Foundation

/// A JSON value. Event data and some API replies are open-ended (each event type has its own
/// `data`, an agent's fields come from the agent catalog), so the app keeps them as
/// values and reads fields by name. Setup objects with a fixed shape are read into `Models.swift`.
package enum JSON: Hashable {
    case null
    case bool(Bool)
    case number(Double)
    case string(String)
    case array([JSON])
    case object([String: JSON])

    // MARK: Parsing and encoding

    /// Parses with JSONSerialization: event logs are large and this is much faster than Codable.
    package static func parse(_ data: Data) throws -> JSON {
        if data.isEmpty { return .object([:]) }
        return JSON(any: try JSONSerialization.jsonObject(with: data, options: [.fragmentsAllowed]))
    }

    package init(any value: Any?) {
        switch value {
        case nil, is NSNull: self = .null
        case let n as NSNumber:
            self = CFGetTypeID(n) == CFBooleanGetTypeID() ? .bool(n.boolValue) : .number(n.doubleValue)
        case let s as String: self = .string(Self.native(s))
        case let a as [Any]: self = .array(a.map { JSON(any: $0) })
        case let o as [String: Any]:
            var d = [String: JSON](minimumCapacity: o.count)
            for (k, v) in o { d[Self.native(k)] = JSON(any: v) }
            self = .object(d)
        default: self = .null
        }
    }

    /// JSONSerialization hands back NSStrings bridged lazily, and every Swift operation on one
    /// (splitting lines, comparing, hashing it as a key) goes through Foundation: ten times
    /// slower. Events are read again on every derive and draw, so each string and key is copied
    /// into native UTF-8 once, here, while parsing off the main thread.
    private static func native(_ s: String) -> String {
        var s = s
        s.makeContiguousUTF8()
        return s
    }

    var any: Any {
        switch self {
        case .null: return NSNull()
        case .bool(let b): return b
        case .number(let n): return n.rounded() == n && abs(n) < 9e15 ? Int64(n) as Any : n
        case .string(let s): return s
        case .array(let a): return a.map(\.any)
        case .object(let o): return o.mapValues(\.any)
        }
    }

    package func data(pretty: Bool = false) -> Data {
        let opts: JSONSerialization.WritingOptions = pretty ? [.prettyPrinted, .sortedKeys, .withoutEscapingSlashes, .fragmentsAllowed] : [.fragmentsAllowed, .withoutEscapingSlashes]
        return (try? JSONSerialization.data(withJSONObject: any, options: opts)) ?? Data("null".utf8)
    }

    package func pretty() -> String { String(decoding: data(pretty: true), as: UTF8.self) }

    // MARK: Access

    package subscript(key: String) -> JSON {
        get { if case .object(let o) = self { return o[key] ?? .null }; return .null }
        set {
            var o: [String: JSON]
            if case .object(let cur) = self { o = cur } else { o = [:] }
            o[key] = newValue
            self = .object(o)
        }
    }

    package subscript(index: Int) -> JSON {
        if case .array(let a) = self, a.indices.contains(index) { return a[index] }
        return .null
    }

    package var string: String? { if case .string(let s) = self { return s }; return nil }
    /// The value as display text, "" for null (strings as they are, numbers without ".0").
    package var str: String {
        switch self {
        case .string(let s): return s
        case .number(let n): return n.rounded() == n && abs(n) < 9e15 ? String(Int64(n)) : String(n)
        case .bool(let b): return b ? "true" : "false"
        case .null: return ""
        default: return String(decoding: data(), as: UTF8.self)
        }
    }
    package var double: Double? { if case .number(let n) = self { return n }; return nil }
    package var int: Int? { double.map { Int($0) } }
    package var bool: Bool? { if case .bool(let b) = self { return b }; return nil }
    package var array: [JSON] { if case .array(let a) = self { return a }; return [] }
    package var object: [String: JSON] { if case .object(let o) = self { return o }; return [:] }
    package var strings: [String] { array.map(\.str) }
    package var isNull: Bool { self == .null }
    package var exists: Bool { self != .null }

    /// JavaScript-style truthiness: a field counts when it is present and not empty, zero or false.
    package var truthy: Bool {
        switch self {
        case .null: return false
        case .bool(let b): return b
        case .number(let n): return n != 0 && !n.isNaN
        case .string(let s): return !s.isEmpty
        default: return true
        }
    }

    /// `self || other` in JavaScript terms.
    package func or(_ other: JSON) -> JSON { truthy ? self : other }
}

extension JSON: ExpressibleByStringLiteral, ExpressibleByIntegerLiteral, ExpressibleByBooleanLiteral, ExpressibleByArrayLiteral, ExpressibleByDictionaryLiteral, ExpressibleByNilLiteral, ExpressibleByFloatLiteral {
    package init(stringLiteral v: String) { self = .string(v) }
    package init(integerLiteral v: Int) { self = .number(Double(v)) }
    package init(floatLiteral v: Double) { self = .number(v) }
    package init(booleanLiteral v: Bool) { self = .bool(v) }
    package init(arrayLiteral v: JSON...) { self = .array(v) }
    package init(dictionaryLiteral v: (String, JSON)...) { self = .object(Dictionary(v, uniquingKeysWith: { $1 })) }
    package init(nilLiteral: ()) { self = .null }
}

extension JSON {
    package init(_ s: String?) { self = s.map { .string($0) } ?? .null }
    package init(_ n: Int) { self = .number(Double(n)) }
    package init(_ b: Bool) { self = .bool(b) }
    package init(_ xs: [String]) { self = .array(xs.map { .string($0) }) }
}
