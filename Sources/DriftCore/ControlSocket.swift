import Foundation

// The control channel's two ends, as bytes: a Unix socket that lines of
// JSON go down, one to a line. What the lines mean is Control's and
// ControlServer's business; here they are only carried.
//
// The socket is a file in a folder of the user's own, made so that
// nobody else can open it, and a connection from anybody else is
// closed unread. Whoever can connect can do what the user can do in
// drift, so it is the user's alone.

/// What can go wrong with the socket.
public enum ControlSocketError: Error, Equatable, CustomStringConvertible {
    /// The path is too long to be a socket's.
    case pathTooLong(String)
    /// Another drift is listening there.
    case inUse(String)
    /// Nothing is listening there.
    case nobodyListening(String)
    /// The system refused: what was being done, and its reason.
    case system(String, String)
    /// The other end went away.
    case closed
    /// Nothing came in the time allowed.
    case timedOut

    public var description: String {
        switch self {
        case let .pathTooLong(path): "\(path) is too long a path for a socket"
        case let .inUse(path): "another drift is listening at \(path)"
        case let .nobodyListening(path): "no drift is listening at \(path)"
        case let .system(doing, why): "could not \(doing): \(why)"
        case .closed: "the other end closed the connection"
        case .timedOut: "nothing came in the time allowed"
        }
    }
}

/// A Unix socket's address for `path`, if the path fits in one.
private func address(of path: String) throws(ControlSocketError) -> sockaddr_un {
    var address = sockaddr_un()
    address.sun_family = sa_family_t(AF_UNIX)
    let bytes = Array(path.utf8)
    let room = MemoryLayout.size(ofValue: address.sun_path)
    guard bytes.count < room else { throw .pathTooLong(path) }
    withUnsafeMutableBytes(of: &address.sun_path) { raw in
        raw.copyBytes(from: bytes)
    }
    return address
}

private func reason() -> String {
    String(cString: strerror(errno))
}

/// Connects a new socket to `path`. The descriptor, open.
private func connected(to path: String) throws(ControlSocketError) -> Int32 {
    var address = try address(of: path)
    let descriptor = socket(AF_UNIX, SOCK_STREAM, 0)
    guard descriptor >= 0 else { throw .system("make a socket", reason()) }
    let size = socklen_t(MemoryLayout<sockaddr_un>.size)
    let result = withUnsafePointer(to: &address) { pointer in
        pointer.withMemoryRebound(to: sockaddr.self, capacity: 1) { connect(descriptor, $0, size) }
    }
    guard result == 0 else {
        close(descriptor)
        throw .nobodyListening(path)
    }
    // A write to an end that has gone is an error to read, not a
    // signal that ends the program.
    var on: Int32 = 1
    setsockopt(descriptor, SOL_SOCKET, SO_NOSIGPIPE, &on, socklen_t(MemoryLayout<Int32>.size))
    return descriptor
}

/// Writes all of `bytes` to `descriptor`. Whether it could.
private func writeAll(_ bytes: Data, to descriptor: Int32) -> Bool {
    var sent = 0
    while sent < bytes.count {
        let wrote = bytes.withUnsafeBytes { raw in
            write(descriptor, raw.baseAddress.map { $0 + sent }, bytes.count - sent)
        }
        if wrote < 0, errno == EINTR { continue }
        guard wrote > 0 else { return false }
        sent += wrote
    }
    return true
}

/// The lines that have come down a connection: bytes go in as they are
/// read, and whole lines come out.
struct ControlLines {
    /// The longest line that is taken. One longer is not a request: it
    /// is a mistake, or mischief.
    static let longest = 16 * 1024 * 1024

    private var pending = Data()

    /// Takes in `bytes` and gives the lines they complete, without
    /// their line feeds. Nil if a line has grown longer than any may.
    mutating func take(_ bytes: Data) -> [Data]? {
        pending.append(bytes)
        var lines: [Data] = []
        while let end = pending.firstIndex(of: 0x0A) {
            lines.append(pending.subdata(in: pending.startIndex..<end))
            pending.removeSubrange(pending.startIndex...end)
        }
        return pending.count > Self.longest ? nil : lines
    }
}

/// The listening end: drift's. It takes connections, hands over each
/// line that comes down one, and sends lines back.
///
/// Lines and closings are handed over through `deliver`, which says
/// where they are to be dealt with: the main thread, in the app.
public final class ControlSocket: @unchecked Sendable {
    /// What a connection is known by, for as long as it lasts.
    public typealias Connection = Int

    // A descriptor is a number, and a number that has been closed is
    // soon given to the next socket this program opens: another
    // drift's, in a test, or another connection's. So nothing here is
    // done to a descriptor by its number unless it is known to be open
    // still. A connection's is in `descriptors` for exactly as long as
    // it is open, taken out with the lock held before the thread that
    // reads it closes it, and shut down from elsewhere (a send that
    // failed, the socket stopping) only with the lock held. The
    // listener's is closed by the one thread that waits
    // on it, when that thread has stopped waiting.

    public let path: String
    private let listener: Int32
    /// A pipe that wakes the accepting thread: it waits on the near
    /// end as well as the listener, and closing the far end tells it
    /// to stop.
    private let wake: (near: Int32, far: Int32)
    /// How long a program is waited on to take what it is sent.
    private let patience: TimeInterval
    private let lock = NSLock()
    private var descriptors: [Connection: Int32] = [:]
    private var next: Connection = 1
    private var closed = false
    private let deliver: @Sendable (@escaping @Sendable () -> Void) -> Void
    private let onLine: @Sendable (Connection, Data) -> Void
    private let onClose: @Sendable (Connection) -> Void

    /// Listens at `path`. A socket file left there by a drift that has
    /// gone is taken over; one a running drift holds is not.
    ///
    /// A program that takes nothing of what it is sent for `patience`
    /// seconds is let go: what is sent is sent from the thread drift's
    /// windows are on, and a program that has stopped listening must
    /// not stop them.
    public init(
        path: String, patience: TimeInterval = 2,
        deliver: @escaping @Sendable (@escaping @Sendable () -> Void) -> Void = { DispatchQueue.main.async(execute: $0) },
        onLine: @escaping @Sendable (Connection, Data) -> Void,
        onClose: @escaping @Sendable (Connection) -> Void = { _ in }
    ) throws(ControlSocketError) {
        self.path = path
        self.patience = patience
        self.deliver = deliver
        self.onLine = onLine
        self.onClose = onClose
        var address = try address(of: path)
        // Is anybody there already? If a connection is taken, yes, and
        // the socket is theirs. If not, the file is what a drift that
        // has gone left behind.
        if let other = try? connected(to: path) {
            Darwin.close(other)
            throw .inUse(path)
        }
        unlink(path)
        try? FileManager.default.createDirectory(
            atPath: (path as NSString).deletingLastPathComponent, withIntermediateDirectories: true,
            attributes: [.posixPermissions: 0o700]
        )
        let listener = socket(AF_UNIX, SOCK_STREAM, 0)
        guard listener >= 0 else { throw .system("make a socket", reason()) }
        let size = socklen_t(MemoryLayout<sockaddr_un>.size)
        let bound = withUnsafePointer(to: &address) { pointer in
            pointer.withMemoryRebound(to: sockaddr.self, capacity: 1) { bind(listener, $0, size) }
        }
        guard bound == 0 else {
            let why = reason()
            Darwin.close(listener)
            throw .system("listen at \(path)", why)
        }
        // The user's alone. Not by the process's mask, which is every
        // thread's: a file made on another thread meanwhile would be
        // made with it. In the moment before this, a connection from
        // anybody else is still closed unread (see `accept`).
        chmod(path, 0o600)
        guard listen(listener, 16) == 0 else {
            let why = reason()
            Darwin.close(listener)
            unlink(path)
            throw .system("listen at \(path)", why)
        }
        var ends: [Int32] = [-1, -1]
        guard pipe(&ends) == 0 else {
            let why = reason()
            Darwin.close(listener)
            unlink(path)
            throw .system("listen at \(path)", why)
        }
        self.listener = listener
        wake = (ends[0], ends[1])
        let near = ends[0]
        let accepting = Thread { [weak self] in
            guard let self else {
                // Gone before it was waited on: nobody else closes these.
                Darwin.close(listener)
                Darwin.close(near)
                return
            }
            accept()
        }
        accepting.name = "drift-control"
        accepting.start()
    }

    deinit {
        close()
    }

    private var isClosed: Bool {
        lock.lock()
        defer { lock.unlock() }
        return closed
    }

    /// Takes connections until the socket is closed, and then closes
    /// the listener: this thread alone waits on it, so this thread
    /// alone knows when its number is nobody's to wait on.
    private func accept() {
        defer {
            Darwin.close(listener)
            Darwin.close(wake.near)
        }
        while true {
            var waited = [
                pollfd(fd: listener, events: Int16(POLLIN), revents: 0),
                pollfd(fd: wake.near, events: Int16(POLLIN), revents: 0),
            ]
            if Darwin.poll(&waited, 2, -1) < 0 {
                if errno == EINTR { continue }
                return
            }
            // Told to stop.
            if waited[1].revents != 0 || isClosed { return }
            guard waited[0].revents & Int16(POLLIN) != 0 else {
                // Something is wrong with the listener itself.
                if waited[0].revents != 0 { return }
                continue
            }
            let descriptor = Darwin.accept(listener, nil, nil)
            if descriptor < 0 {
                // One that went away before it was taken is no reason
                // to stop taking others.
                if errno == EINTR || errno == ECONNABORTED { continue }
                return
            }
            // Only the user who runs drift.
            var (user, group) = (uid_t(0), gid_t(0))
            guard getpeereid(descriptor, &user, &group) == 0, user == getuid() else {
                Darwin.close(descriptor)
                continue
            }
            var on: Int32 = 1
            setsockopt(descriptor, SOL_SOCKET, SO_NOSIGPIPE, &on, socklen_t(MemoryLayout<Int32>.size))
            // A write that gets nowhere for this long fails, and `send`
            // lets the connection go.
            var limit = timeval(tv_sec: Int(patience), tv_usec: Int32((patience - patience.rounded(.down)) * 1_000_000))
            setsockopt(descriptor, SOL_SOCKET, SO_SNDTIMEO, &limit, socklen_t(MemoryLayout<timeval>.size))
            lock.lock()
            guard !closed else {
                lock.unlock()
                Darwin.close(descriptor)
                return
            }
            let connection = next
            next += 1
            descriptors[connection] = descriptor
            lock.unlock()
            let reading = Thread { [weak self] in
                guard let self else {
                    Darwin.close(descriptor)
                    return
                }
                read(connection, descriptor)
            }
            reading.name = "drift-control-\(connection)"
            reading.start()
        }
    }

    /// Reads a connection until it ends, handing over its lines, and
    /// then closes it and says it has ended.
    private func read(_ connection: Connection, _ descriptor: Int32) {
        var lines = ControlLines()
        var buffer = [UInt8](repeating: 0, count: 64 * 1024)
        while true {
            let count = Darwin.read(descriptor, &buffer, buffer.count)
            if count < 0, errno == EINTR { continue }
            guard count > 0, let whole = lines.take(Data(buffer[0..<count])) else { break }
            for line in whole where !line.isEmpty {
                deliver { [onLine] in onLine(connection, line) }
            }
        }
        // Out of the list first, with the lock held, and only then
        // closed: from here on nobody can do anything to it by number.
        lock.lock()
        descriptors.removeValue(forKey: connection)
        lock.unlock()
        Darwin.close(descriptor)
        deliver { [onClose] in onClose(connection) }
    }

    /// Sends `line`, and a line feed after it, down `connection`. A
    /// connection that has gone is not there to send to, and one whose
    /// program takes none of it for longer than is waited is let go.
    public func send(_ line: Data, to connection: Connection) {
        lock.lock()
        defer { lock.unlock() }
        guard let descriptor = descriptors[connection] else { return }
        if !writeAll(line + Data([0x0A]), to: descriptor) {
            // Its reader finds out it has gone, and lets go of it.
            shutdown(descriptor, SHUT_RDWR)
        }
    }

    /// How many connections are open.
    public var connections: Int {
        lock.lock()
        defer { lock.unlock() }
        return descriptors.count
    }

    /// Stops listening, closes every connection, and takes the socket's
    /// file away.
    public func close() {
        lock.lock()
        guard !closed else {
            lock.unlock()
            return
        }
        closed = true
        // Each reader, woken by this, closes its connection. With the
        // lock held: what is in the list is open.
        for descriptor in descriptors.values { shutdown(descriptor, SHUT_RDWR) }
        lock.unlock()
        // Nobody can connect from here on, and the accepting thread is
        // told to stop: it closes the listener.
        unlink(path)
        Darwin.close(wake.far)
    }
}

/// The other end: a program that talks to a running drift.
public final class ControlClient {
    private let descriptor: Int32
    private var lines = ControlLines()
    private var waiting: [Data] = []

    /// Connects to the drift listening at `path`.
    public init(path: String) throws(ControlSocketError) {
        descriptor = try connected(to: path)
    }

    deinit {
        Darwin.close(descriptor)
    }

    /// Sends `line`, and a line feed after it.
    public func send(_ line: Data) throws(ControlSocketError) {
        guard writeAll(line + Data([0x0A]), to: descriptor) else { throw .closed }
    }

    /// The next line that comes, waiting up to `timeout` seconds.
    public func receive(timeout: TimeInterval = 10) throws(ControlSocketError) -> Data {
        let deadline = Date().addingTimeInterval(timeout)
        var buffer = [UInt8](repeating: 0, count: 64 * 1024)
        while waiting.isEmpty {
            let left = deadline.timeIntervalSinceNow
            guard left > 0 else { throw .timedOut }
            var poll = pollfd(fd: descriptor, events: Int16(POLLIN), revents: 0)
            let ready = Darwin.poll(&poll, 1, Int32(min(left * 1000, 60000)))
            if ready < 0, errno == EINTR { continue }
            guard ready > 0 else { continue }
            let count = Darwin.read(descriptor, &buffer, buffer.count)
            if count < 0, errno == EINTR { continue }
            guard count > 0, let whole = lines.take(Data(buffer[0..<count])) else { throw .closed }
            waiting.append(contentsOf: whole.filter { !$0.isEmpty })
        }
        return waiting.removeFirst()
    }

    /// Closes this end.
    public func close() {
        shutdown(descriptor, SHUT_RDWR)
    }
}
