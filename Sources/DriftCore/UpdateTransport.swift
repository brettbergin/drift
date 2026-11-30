import Foundation
import Security

/// The transport the app uses: `URLSession`, with nothing kept between
/// requests, and redirects followed only as `UpdateRedirect` allows.
public struct URLSessionUpdateTransport: UpdateTransport {
    private let session: URLSession

    public init() {
        let configuration = URLSessionConfiguration.ephemeral
        configuration.requestCachePolicy = .reloadIgnoringLocalCacheData
        configuration.timeoutIntervalForRequest = 30
        session = URLSession(configuration: configuration, delegate: RedirectGuard(), delegateQueue: nil)
    }

    public func fetch(_ request: UpdateRequest) async throws(UpdateError) -> Data {
        var urlRequest = URLRequest(url: request.url)
        for (name, value) in request.headers {
            urlRequest.setValue(value, forHTTPHeaderField: name)
        }
        let data: Data
        let response: URLResponse
        do {
            (data, response) = try await session.data(for: urlRequest)
        } catch {
            throw .unreachable(error.localizedDescription)
        }
        // A file (the update tests) has no status.
        if let http = response as? HTTPURLResponse, !(200..<300).contains(http.statusCode) {
            throw .status(http.statusCode)
        }
        return data
    }
}

private final class RedirectGuard: NSObject, URLSessionTaskDelegate {
    func urlSession(
        _: URLSession, task: URLSessionTask, willPerformHTTPRedirection _: HTTPURLResponse, newRequest request: URLRequest
    ) async -> URLRequest? {
        guard let original = task.originalRequest, let from = original.url, let to = request.url,
              let allowed = UpdateRedirect.follow(UpdateRequest(url: from, headers: original.allHTTPHeaderFields ?? [:]), to: to)
        else { return nil }
        var next = URLRequest(url: allowed.url)
        for (name, value) in allowed.headers {
            next.setValue(value, forHTTPHeaderField: name)
        }
        return next
    }
}

/// A GitHub token for a private repository's releases, which the owner
/// puts in the Keychain:
///
///     security add-generic-password -s com.brettbergin.drift.update-token -a github -w <token>
public enum UpdateToken {
    public static let service = "com.brettbergin.drift.update-token"

    /// Nil when there is none, which is the usual case.
    public static func read() -> String? {
        let query: [String: Any] = [
            kSecClass as String: kSecClassGenericPassword, kSecAttrService as String: service,
            kSecReturnData as String: true, kSecMatchLimit as String: kSecMatchLimitOne,
        ]
        var found: CFTypeRef?
        guard SecItemCopyMatching(query as CFDictionary, &found) == errSecSuccess, let data = found as? Data,
              let token = String(data: data, encoding: .utf8)?.trimmingCharacters(in: .whitespacesAndNewlines), !token.isEmpty
        else { return nil }
        return token
    }
}
