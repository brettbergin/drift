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
        try await fetch(request) { _ in }
    }

    public func fetch(_ request: UpdateRequest, progress: @escaping @Sendable (UpdateProgress) -> Void) async throws(UpdateError) -> Data {
        var urlRequest = URLRequest(url: request.url)
        for (name, value) in request.headers {
            urlRequest.setValue(value, forHTTPHeaderField: name)
        }
        let session = session
        let watch = Watch()
        let answer: Result<(Data, URLResponse), UpdateError> = await withTaskCancellationHandler {
            await withCheckedContinuation { continuation in
                let task = session.dataTask(with: urlRequest) { data, response, error in
                    watch.stop()
                    if let data, let response, error == nil {
                        continuation.resume(returning: .success((data, response)))
                    } else {
                        continuation.resume(returning: .failure(.unreachable(error?.localizedDescription ?? "no answer")))
                    }
                }
                // The task counts what has come; a length it was not
                // told is -1, which `UpdateProgress` reads as unknown.
                watch.start(task, observing: task.observe(\.countOfBytesReceived) { task, _ in
                    progress(UpdateProgress(received: task.countOfBytesReceived, expected: task.countOfBytesExpectedToReceive))
                })
                task.resume()
            }
        } onCancel: {
            watch.cancel()
        }
        let (data, response) = try answer.get()
        // A file (the update tests) has no status.
        if let http = response as? HTTPURLResponse, !(200..<300).contains(http.statusCode) {
            throw .status(http.statusCode)
        }
        // The count is not always looked at after the last of it came.
        progress(UpdateProgress(received: Int64(data.count), expected: Int64(data.count)))
        return data
    }
}

/// One request under way and the watch kept on how much of it has
/// come, so that both can be let go when it ends.
private final class Watch: @unchecked Sendable {
    private let lock = NSLock()
    private var task: URLSessionTask?
    private var observation: NSKeyValueObservation?
    private var cancelled = false

    func start(_ task: URLSessionTask, observing observation: NSKeyValueObservation) {
        let cancelled = lock.withLock {
            self.task = task
            self.observation = observation
            return self.cancelled
        }
        if cancelled { task.cancel() }
    }

    func stop() {
        let observation = lock.withLock { () -> NSKeyValueObservation? in
            defer {
                self.observation = nil
                self.task = nil
            }
            return self.observation
        }
        observation?.invalidate()
    }

    func cancel() {
        let task = lock.withLock { () -> URLSessionTask? in
            cancelled = true
            return self.task
        }
        task?.cancel()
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
