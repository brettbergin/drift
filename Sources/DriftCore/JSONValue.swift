import Foundation

/// JSON kept as it came: for what the shell is given by a language
/// server and hands back without reading, where every key has to stay
/// as the server wrote it.
///
/// An object is a dictionary, and is coded as one, because that is the
/// one thing Foundation's JSON coders leave the keys of alone when they
/// are told to turn `someKey` into `some_key` and back.
public enum JSONValue: Codable, Equatable, Sendable {
    case null
    case bool(Bool)
    case number(Double)
    case string(String)
    case array([JSONValue])
    case object([String: JSONValue])

    public init(from decoder: any Decoder) throws {
        let value = try decoder.singleValueContainer()
        if value.decodeNil() {
            self = .null
        } else if let bool = try? value.decode(Bool.self) {
            self = .bool(bool)
        } else if let number = try? value.decode(Double.self) {
            self = .number(number)
        } else if let string = try? value.decode(String.self) {
            self = .string(string)
        } else if let array = try? value.decode([JSONValue].self) {
            self = .array(array)
        } else {
            self = .object(try value.decode([String: JSONValue].self))
        }
    }

    public func encode(to encoder: any Encoder) throws {
        var value = encoder.singleValueContainer()
        switch self {
        case .null: try value.encodeNil()
        case let .bool(bool): try value.encode(bool)
        // A whole number is written as one by the coder: 7, not 7.0.
        case let .number(number): try value.encode(number)
        case let .string(string): try value.encode(string)
        case let .array(array): try value.encode(array)
        case let .object(object): try value.encode(object)
        }
    }

    /// The value under `key`, if this is an object that has one.
    public subscript(key: String) -> JSONValue? {
        if case let .object(object) = self { object[key] } else { nil }
    }

    public var string: String? {
        if case let .string(string) = self { string } else { nil }
    }

    public var number: Double? {
        if case let .number(number) = self { number } else { nil }
    }

    /// The value as a count or an id: a whole number that is not
    /// negative.
    public var unsigned: UInt64? {
        number.flatMap { UInt64(exactly: $0) }
    }

    public var bool: Bool? {
        if case let .bool(bool) = self { bool } else { nil }
    }

    public var array: [JSONValue]? {
        if case let .array(array) = self { array } else { nil }
    }

    public var isNull: Bool { self == .null }

    /// Reads the value as a `T`, whose properties are named for the
    /// value's keys with `some_key` as `someKey`, as the engine's
    /// answers are read.
    public func read<T: Decodable>(as _: T.Type = T.self) throws -> T {
        let decoder = JSONDecoder()
        decoder.keyDecodingStrategy = .convertFromSnakeCase
        return try decoder.decode(T.self, from: JSONEncoder().encode(self))
    }
}
