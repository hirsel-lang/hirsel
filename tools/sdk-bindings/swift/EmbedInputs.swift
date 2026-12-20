import Darwin
import Foundation

public struct EmbedSecret: Sendable {
    public let material: Data
    public let uses: String

    public init(material: Data, uses: String) {
        self.material = material
        self.uses = uses
    }
}

public enum EmbedDirectoryAccess: UInt32, Sendable {
    case readOnly = 1
    case readWrite = 2
}

public struct EmbedDirectory: Sendable {
    public let fd: Int32
    public let access: EmbedDirectoryAccess

    public init(fd: Int32, access: EmbedDirectoryAccess) {
        self.fd = fd
        self.access = access
    }
}

// Data can store small values inline. Pin independent storage for the C views,
// and clear every temporary copy of secret material before deallocation.
private final class InputStorage {
    private var buffers: [(UnsafeMutableBufferPointer<UInt8>, Bool)] = []

    func bytes(_ data: Data, secret: Bool = false) -> hirsel_bytes {
        guard !data.isEmpty else { return hirsel_bytes() }
        let buffer = UnsafeMutableBufferPointer<UInt8>.allocate(capacity: data.count)
        data.copyBytes(to: buffer)
        buffers.append((buffer, secret))
        return hirsel_bytes(ptr: UnsafePointer(buffer.baseAddress), len: buffer.count)
    }

    deinit {
        for (buffer, secret) in buffers {
            if secret, let address = buffer.baseAddress {
                _ = memset_s(address, buffer.count, 0, buffer.count)
            }
            buffer.deallocate()
        }
    }
}

func withEmbedInputs<T>(arguments: [String], environment: [String: Data]?,
                        secrets: [String: EmbedSecret], directories: [String: EmbedDirectory],
                        store: (parameter: String, fd: Int32)?,
                        _ body: (UnsafePointer<hirsel_embed_inputs>) -> T) -> T {
    let storage = InputStorage()
    defer { withExtendedLifetime(storage) {} }
    func name(_ text: String) -> hirsel_bytes { storage.bytes(Data(text.utf8)) }
    let argv = arguments.map(name)
    var env = (environment ?? [:]).map {
        hirsel_env_value(name: name($0.key), value: storage.bytes($0.value))
    }
    let envCount = env.count
    // A non-null pointer with zero rows grants an explicitly empty Env.
    if env.isEmpty { env.append(hirsel_env_value()) }
    let secretRows = secrets.map {
        hirsel_secret_value(parameter: name($0.key), material: storage.bytes($0.value.material, secret: true),
                            uses: name($0.value.uses))
    }
    var dirRows = directories.map {
        hirsel_dir_handle(parameter: name($0.key), fd: $0.value.fd, access: $0.value.access.rawValue)
    }
    if let store {
        dirRows.append(hirsel_dir_handle(parameter: name(store.parameter), fd: store.fd,
                                         access: EmbedDirectoryAccess.readWrite.rawValue))
    }
    return argv.withUnsafeBufferPointer { a in
        env.withUnsafeBufferPointer { e in
            secretRows.withUnsafeBufferPointer { s in
                dirRows.withUnsafeBufferPointer { d in
                    var inputs = hirsel_embed_inputs(size: UInt32(MemoryLayout<hirsel_embed_inputs>.size),
                        abi: UInt32(HIRSEL_EMBED_ABI), argv: a.baseAddress, argc: a.count,
                        env: environment == nil ? nil : e.baseAddress, envc: envCount,
                        secrets: s.baseAddress, secretc: s.count, dirs: d.baseAddress, dirc: d.count)
                    return withUnsafePointer(to: &inputs, body)
                }
            }
        }
    }
}
