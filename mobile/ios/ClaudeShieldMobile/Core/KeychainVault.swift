import Foundation
import Security

/// Per-space upstream proxy credential stored strictly in iOS Keychain (never in UserDefaults or JSON).
public struct UpstreamCredential: Codable, Sendable, Equatable, CustomDebugStringConvertible {
    public let username: String
    public let secret: String

    public init(username: String, secret: String) {
        self.username = username
        self.secret = secret
    }

    public var debugDescription: String {
        "UpstreamCredential(username: ***, secret: ***)"
    }
}

public enum KeychainVaultError: LocalizedError, Equatable {
    case invalidAlias
    case encodingFailed
    case osStatus(OSStatus)

    public var errorDescription: String? {
        switch self {
        case .invalidAlias:
            return "凭据别名不能为空。"
        case .encodingFailed:
            return "无法编码代理凭据。"
        case .osStatus(let code):
            return "系统钥匙串操作失败（状态码 \(code)）。"
        }
    }
}

public protocol KeychainVaultProtocol: Sendable {
    func save(_ credential: UpstreamCredential, forAlias alias: String) throws
    func load(forAlias alias: String) throws -> UpstreamCredential?
    func delete(forAlias alias: String) throws
}

/// Hardware-backed iOS Keychain vault with `kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly`.
public final class KeychainVault: KeychainVaultProtocol, @unchecked Sendable {
    public static let shared = KeychainVault()

    private let service: String

    public init(service: String = "com.local.claude.shield.mobile.upstream") {
        self.service = service
    }

    public func save(_ credential: UpstreamCredential, forAlias alias: String) throws {
        let cleanAlias = alias.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !cleanAlias.isEmpty else { throw KeychainVaultError.invalidAlias }
        guard let data = try? JSONEncoder().encode(credential) else {
            throw KeychainVaultError.encodingFailed
        }

        let matchQuery: [CFString: Any] = [
            kSecClass: kSecClassGenericPassword,
            kSecAttrService: service,
            kSecAttrAccount: cleanAlias,
        ]
        let updateAttributes: [CFString: Any] = [
            kSecAttrAccessible: kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly,
            kSecValueData: data,
        ]
        let updateStatus = SecItemUpdate(matchQuery as CFDictionary, updateAttributes as CFDictionary)
        if updateStatus == errSecSuccess {
            return
        }
        guard updateStatus == errSecItemNotFound else {
            throw KeychainVaultError.osStatus(updateStatus)
        }

        let addQuery: [CFString: Any] = [
            kSecClass: kSecClassGenericPassword,
            kSecAttrService: service,
            kSecAttrAccount: cleanAlias,
            kSecAttrAccessible: kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly,
            kSecValueData: data,
        ]
        let addStatus = SecItemAdd(addQuery as CFDictionary, nil)
        guard addStatus == errSecSuccess else {
            throw KeychainVaultError.osStatus(addStatus)
        }
    }

    public func load(forAlias alias: String) throws -> UpstreamCredential? {
        let cleanAlias = alias.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !cleanAlias.isEmpty else { return nil }

        let query: [CFString: Any] = [
            kSecClass: kSecClassGenericPassword,
            kSecAttrService: service,
            kSecAttrAccount: cleanAlias,
            kSecReturnData: true,
            kSecMatchLimit: kSecMatchLimitOne,
        ]
        var result: AnyObject?
        let status = SecItemCopyMatching(query as CFDictionary, &result)
        if status == errSecItemNotFound {
            return nil
        }
        guard status == errSecSuccess, let data = result as? Data else {
            throw KeychainVaultError.osStatus(status)
        }
        return try JSONDecoder().decode(UpstreamCredential.self, from: data)
    }

    public func delete(forAlias alias: String) throws {
        let cleanAlias = alias.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !cleanAlias.isEmpty else { return }

        let query: [CFString: Any] = [
            kSecClass: kSecClassGenericPassword,
            kSecAttrService: service,
            kSecAttrAccount: cleanAlias,
        ]
        let status = SecItemDelete(query as CFDictionary)
        guard status == errSecSuccess || status == errSecItemNotFound else {
            throw KeychainVaultError.osStatus(status)
        }
    }
}
