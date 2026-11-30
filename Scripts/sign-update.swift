// Ed25519 keys, signatures, and manifests for drift's releases.
//
// The release key lives in your login Keychain and never anywhere else:
//
//   swift Scripts/sign-update.swift keychain-keygen
//       Makes the release key, keeps it in the Keychain, and prints its
//       public half (base64). Refuses if there is one already.
//   swift Scripts/sign-update.swift keychain-public
//       Prints the public half of the release key.
//   swift Scripts/sign-update.swift keychain-sign <archive>
//       Prints the base64 signature of the archive's bytes.
//
// A key in a file, for the update tests, which make one and throw it away:
//
//   swift Scripts/sign-update.swift keygen <private-key-file>
//       Writes a new private key (base64, mode 0600) and prints the public
//       key (base64). Refuses to overwrite a file.
//   swift Scripts/sign-update.swift sign <private-key-file> <archive>
//       Prints the base64 signature of the archive's bytes.
//
// And the file a release is announced with:
//
//   swift Scripts/sign-update.swift manifest <version> <archive-url> <signature> [<notes-file>]
//       Prints the release manifest (drift.json).
//
// The private key signs every release. Keep it out of the repository.
import CryptoKit
import Foundation
import Security

func fail(_ message: String) -> Never {
    FileHandle.standardError.write(Data("sign-update: \(message)\n".utf8))
    exit(1)
}

/// Where the release key is kept: a generic password in the login
/// Keychain, holding the private key as base64.
let service = "com.brettbergin.drift.release-key"
let account = "drift"

func keychainKey() -> Curve25519.Signing.PrivateKey? {
    let query: [String: Any] = [
        kSecClass as String: kSecClassGenericPassword, kSecAttrService as String: service,
        kSecAttrAccount as String: account, kSecReturnData as String: true, kSecMatchLimit as String: kSecMatchLimitOne,
    ]
    var found: CFTypeRef?
    guard SecItemCopyMatching(query as CFDictionary, &found) == errSecSuccess, let data = found as? Data,
          let raw = Data(base64Encoded: data)
    else { return nil }
    return try? Curve25519.Signing.PrivateKey(rawRepresentation: raw)
}

func fileKey(_ path: String) -> Curve25519.Signing.PrivateKey {
    guard let text = try? String(contentsOfFile: path, encoding: .utf8),
          let raw = Data(base64Encoded: text.trimmingCharacters(in: .whitespacesAndNewlines)),
          let key = try? Curve25519.Signing.PrivateKey(rawRepresentation: raw)
    else { fail("\(path) is not a private key made by keygen") }
    return key
}

func sign(_ archivePath: String, with key: Curve25519.Signing.PrivateKey) {
    guard let archive = try? Data(contentsOf: URL(fileURLWithPath: archivePath)) else { fail("cannot read \(archivePath)") }
    guard let signature = try? key.signature(for: archive) else { fail("signing failed") }
    print(signature.base64EncodedString())
}

let arguments = Array(CommandLine.arguments.dropFirst())
switch arguments.first {
case "keychain-keygen" where arguments.count == 1:
    if let existing = keychainKey() {
        fail("there is a release key in the Keychain already; its public half is \(existing.publicKey.rawRepresentation.base64EncodedString())")
    }
    let key = Curve25519.Signing.PrivateKey()
    let item: [String: Any] = [
        kSecClass as String: kSecClassGenericPassword, kSecAttrService as String: service,
        kSecAttrAccount as String: account, kSecAttrLabel as String: "drift release key",
        kSecAttrComment as String: "Signs drift's releases. Without it no installed drift accepts an update.",
        kSecValueData as String: Data(key.rawRepresentation.base64EncodedString().utf8),
    ]
    let status = SecItemAdd(item as CFDictionary, nil)
    guard status == errSecSuccess else {
        fail("the Keychain refused the key (\(SecCopyErrorMessageString(status, nil) as String? ?? "status \(status)"))")
    }
    print(key.publicKey.rawRepresentation.base64EncodedString())

case "keychain-public" where arguments.count == 1:
    guard let key = keychainKey() else { fail("there is no release key in the Keychain; make one with make release-key") }
    print(key.publicKey.rawRepresentation.base64EncodedString())

case "keychain-sign" where arguments.count == 2:
    guard let key = keychainKey() else { fail("there is no release key in the Keychain; make one with make release-key") }
    sign(arguments[1], with: key)

case "keygen" where arguments.count == 2:
    let path = arguments[1]
    guard !FileManager.default.fileExists(atPath: path) else { fail("\(path) already exists") }
    let key = Curve25519.Signing.PrivateKey()
    let created = FileManager.default.createFile(
        atPath: path,
        contents: Data(key.rawRepresentation.base64EncodedString().utf8),
        attributes: [.posixPermissions: 0o600]
    )
    guard created else { fail("cannot write \(path)") }
    print(key.publicKey.rawRepresentation.base64EncodedString())

case "sign" where arguments.count == 3:
    sign(arguments[2], with: fileKey(arguments[1]))

case "manifest" where arguments.count == 4 || arguments.count == 5:
    var notes = ""
    if arguments.count == 5 {
        guard let text = try? String(contentsOfFile: arguments[4], encoding: .utf8) else { fail("cannot read \(arguments[4])") }
        notes = text.trimmingCharacters(in: .whitespacesAndNewlines)
    }
    let manifest = ["version": arguments[1], "archive": arguments[2], "signature": arguments[3], "notes": notes]
    guard let data = try? JSONSerialization.data(withJSONObject: manifest, options: [.prettyPrinted, .sortedKeys, .withoutEscapingSlashes]) else {
        fail("cannot write the manifest")
    }
    print(String(decoding: data, as: UTF8.self))

default:
    fail("""
    usage: sign-update.swift keychain-keygen | keychain-public | keychain-sign <archive>
           sign-update.swift keygen <private-key-file> | sign <private-key-file> <archive>
           sign-update.swift manifest <version> <archive-url> <signature> [<notes-file>]
    """)
}
