// Ed25519 keys and signatures for drift's update archives.
//
//   swift Scripts/sign-update.swift keygen <private-key-file>
//       Writes a new private key (base64, mode 0600) and prints the public
//       key (base64). Refuses to overwrite a file.
//   swift Scripts/sign-update.swift sign <private-key-file> <archive>
//       Prints the base64 signature of the archive's bytes.
//
// The private key signs every release. Keep it out of the repository.
import CryptoKit
import Foundation

func fail(_ message: String) -> Never {
    FileHandle.standardError.write(Data("sign-update: \(message)\n".utf8))
    exit(1)
}

let arguments = Array(CommandLine.arguments.dropFirst())
switch arguments.first {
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
    guard let text = try? String(contentsOfFile: arguments[1], encoding: .utf8),
          let raw = Data(base64Encoded: text.trimmingCharacters(in: .whitespacesAndNewlines)),
          let key = try? Curve25519.Signing.PrivateKey(rawRepresentation: raw)
    else { fail("\(arguments[1]) is not a private key made by keygen") }
    guard let archive = try? Data(contentsOf: URL(fileURLWithPath: arguments[2])) else {
        fail("cannot read \(arguments[2])")
    }
    guard let signature = try? key.signature(for: archive) else { fail("signing failed") }
    print(signature.base64EncodedString())

default:
    fail("usage: sign-update.swift keygen <private-key-file> | sign <private-key-file> <archive>")
}
