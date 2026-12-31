import CommonCrypto
import CryptoKit
import Foundation

struct SecretError: LocalizedError {
    let errorDescription: String?
    init(_ message: String) { errorDescription = message }
}

/// The key of an unlocked note. `secret.blood` in the Mac app describes the format.
struct Secret {
    private let key: SymmetricKey
    private let salt: Data

    /// A key for a note that is encrypted for the first time.
    init(password: String) throws {
        try self.init(password: password, salt: SymmetricKey(size: .bits128).withUnsafeBytes { Data($0) })
    }

    private init(password: String, salt: Data) throws {
        let typed = Array(password.precomposedStringWithCanonicalMapping.utf8)
        var bytes = [UInt8](repeating: 0, count: 32)
        let status = typed.withUnsafeBytes { typed in
            salt.withUnsafeBytes { salt in
                CCKeyDerivationPBKDF(CCPBKDFAlgorithm(kCCPBKDF2),
                                     typed.bindMemory(to: CChar.self).baseAddress, typed.count,
                                     salt.bindMemory(to: UInt8.self).baseAddress, salt.count,
                                     CCPseudoRandomAlgorithm(kCCPRFHmacAlgSHA256), 600_000, &bytes, bytes.count)
            }
        }
        guard !typed.isEmpty, status == kCCSuccess else { throw SecretError("Couldn’t use this password.") }
        key = SymmetricKey(data: bytes)
        self.salt = salt
    }

    /// Decrypts a file. Returns its text and what is needed to save it again.
    static func open(_ file: String, password: String) throws -> (Secret, String) {
        guard let code = secretPayload(text: file), let all = Data(base64Encoded: code), all.count >= 44 else {
            throw SecretError("The encrypted text is damaged.")
        }
        let secret = try Secret(password: password, salt: Data(all.prefix(16)))
        guard let body = try? AES.GCM.open(AES.GCM.SealedBox(combined: Data(all.dropFirst(16))), using: secret.key) else {
            throw SecretError("Wrong password.")
        }
        return (secret, replaceBody(text: file, body: String(decoding: body, as: UTF8.self)))
    }

    /// The note as it goes into the file: readable properties and an encrypted body.
    func seal(_ text: String) throws -> String {
        guard let box = try AES.GCM.seal(Data(noteBody(text: text).utf8), using: key).combined else {
            throw SecretError("Couldn’t encrypt this note.")
        }
        return sealNote(text: text, payload: (salt + box).base64EncodedString())
    }
}
