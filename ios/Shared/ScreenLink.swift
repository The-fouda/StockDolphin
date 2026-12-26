import Foundation
import Network

/// A grey picture of the screen, one byte per pixel.
struct ScreenFrame: Equatable {
    let width: Int, height: Int
    let pixels: Data
}

/// How the broadcast extension hands frames to the app: a connection inside the phone (loopback).
/// A shared app group would need an entitlement that a free Apple ID may not get.
enum ScreenLink {
    static let port: NWEndpoint.Port = 47_628
    /// Magic number, width, height: UInt32, little endian.
    static let headerSize = 12
    static let magic: UInt32 = 0x4B434F44
    static let maxSide = 4096

    static func header(width: Int, height: Int) -> Data {
        var data = Data()
        for x in [magic, UInt32(width), UInt32(height)] { withUnsafeBytes(of: x.littleEndian) { data.append(contentsOf: $0) } }
        return data
    }
    static func size(fromHeader data: Data) -> (width: Int, height: Int)? {
        let bytes = [UInt8](data)
        guard bytes.count == headerSize else { return nil }
        let x: [UInt32] = [0, 4, 8].map { at in bytes[at..<at + 4].reversed().reduce(0) { $0 << 8 | UInt32($1) } }
        guard x[0] == magic, (1...UInt32(maxSide)).contains(x[1]), (1...UInt32(maxSide)).contains(x[2]) else { return nil }
        return (Int(x[1]), Int(x[2]))
    }

    /// Halves a grey plane in both directions, averaging 2x2 pixels.
    static func halved(_ plane: UnsafePointer<UInt8>, width: Int, height: Int, stride: Int, videoRange: Bool = false) -> ScreenFrame {
        // Video range stores black as 16 and white as 235.
        let level = (0...255).map { UInt8(videoRange ? min(max(($0 - 16) * 255 / 219, 0), 255) : $0) }
        let w = width / 2, h = height / 2
        var out = Data(count: w * h)
        out.withUnsafeMutableBytes { (raw: UnsafeMutableRawBufferPointer) in
            let to = raw.bindMemory(to: UInt8.self)
            for y in 0..<h {
                let top = plane + 2 * y * stride, bottom = top + stride
                for x in 0..<w {
                    let above = Int(top[2 * x]) + Int(top[2 * x + 1])
                    let below = Int(bottom[2 * x]) + Int(bottom[2 * x + 1])
                    to[y * w + x] = level[(above + below) / 4]
                }
            }
        }
        return ScreenFrame(width: w, height: h, pixels: out)
    }
}

/// The extension's end. Frames are dropped while an earlier one is still on its way.
final class ScreenSender {
    private let queue = DispatchQueue(label: "screen.sender")
    private var connection: NWConnection?
    private var ready = false
    private var busy = false
    /// Last time the app was there to listen.
    private var lastSeen = Date()

    init() { queue.async { self.connect() } }

    var isIdle: Bool { queue.sync { ready && !busy } }
    var secondsAlone: TimeInterval { queue.sync { ready ? 0 : Date().timeIntervalSince(lastSeen) } }

    func send(_ frame: ScreenFrame) {
        queue.async { [self] in
            guard ready, !busy, let connection else { return }
            busy = true
            connection.send(content: ScreenLink.header(width: frame.width, height: frame.height) + frame.pixels, completion: .contentProcessed { [weak self] _ in
                self?.busy = false
            })
        }
    }

    func close() { queue.async { let old = self.connection; self.connection = nil; self.ready = false; old?.cancel() } }

    private func connect() {
        let connection = NWConnection(host: "127.0.0.1", port: ScreenLink.port, using: .tcp)
        self.connection = connection
        connection.stateUpdateHandler = { [weak self, weak connection] state in
            guard let self, let connection, connection === self.connection else { return }
            switch state {
            case .ready: self.ready = true
            case .waiting, .failed: self.lost(connection)
            default: break
            }
        }
        // The app never sends anything, so a completed read means that it has gone.
        connection.receive(minimumIncompleteLength: 1, maximumLength: 1) { [weak self, weak connection] _, _, _, _ in
            if let self, let connection { self.lost(connection) }
        }
        connection.start(queue: queue)
    }

    private func lost(_ connection: NWConnection) {
        guard connection === self.connection else { return }
        if ready { lastSeen = Date() }
        ready = false
        busy = false
        self.connection = nil
        connection.cancel()
        queue.asyncAfter(deadline: .now() + 1) { [weak self] in self?.connect() }
    }
}
