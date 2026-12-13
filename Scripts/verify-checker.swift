// swift Scripts/verify-checker.swift Resources/update-key.txt ARCHIVE.zip
import CryptoKit
import Foundation

func readBase64(_ path: String) throws -> Data {
    let text = try String(contentsOfFile: path, encoding: .utf8)
    guard let value = Data(base64Encoded: text.trimmingCharacters(in: .whitespacesAndNewlines)) else {
        throw CocoaError(.fileReadCorruptFile)
    }
    return value
}

guard CommandLine.arguments.count == 3 else {
    print("Usage: swift verify-checker.swift PUBLIC_KEY ARCHIVE.zip")
    exit(2)
}
do {
    let key = try Curve25519.Signing.PublicKey(rawRepresentation: readBase64(CommandLine.arguments[1]))
    let path = CommandLine.arguments[2]
    let data = try Data(contentsOf: URL(fileURLWithPath: path))
    guard try key.isValidSignature(readBase64(path + ".sig"), for: data) else {
        throw CocoaError(.fileReadCorruptFile)
    }
    print("Verified checker archive signature")
} catch {
    FileHandle.standardError.write(Data("Checker archive verification failed\n".utf8))
    exit(1)
}
