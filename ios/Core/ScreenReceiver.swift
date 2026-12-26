import Foundation
import Network

/// The app's end of the screen sharing.
@MainActor
final class ScreenReceiver: ObservableObject {
    @Published private(set) var isReceiving = false
    @Published private(set) var frames = 0
    private(set) var latest: ScreenFrame?
    /// Called with every picture.
    var onFrame: (ScreenFrame) -> Void = { _ in }

    private var listener: NWListener?
    private var connection: NWConnection?

    /// Safe to call again: iOS may close the listener while the app is suspended.
    func start() {
        guard listener == nil else { return }
        let parameters = NWParameters.tcp
        parameters.requiredLocalEndpoint = .hostPort(host: "127.0.0.1", port: ScreenLink.port)
        parameters.allowLocalEndpointReuse = true
        guard let listener = try? NWListener(using: parameters) else { return }
        self.listener = listener
        listener.stateUpdateHandler = { [weak self, weak listener] state in
            MainActor.assumeIsolated {
                guard let self, let listener, listener === self.listener else { return }
                if case .failed = state { listener.cancel(); self.listener = nil }
            }
        }
        listener.newConnectionHandler = { [weak self] connection in
            MainActor.assumeIsolated { self?.accept(connection) }
        }
        listener.start(queue: .main)
    }

    func stop() {
        listener?.cancel()
        listener = nil
        end()
    }

    private func accept(_ connection: NWConnection) {
        end()
        self.connection = connection
        connection.start(queue: .main)
        frames = 0
        isReceiving = true
        readFrame(from: connection)
    }

    private func end() {
        connection?.cancel()
        connection = nil
        isReceiving = false
        latest = nil
    }

    private func readFrame(from connection: NWConnection) {
        read(ScreenLink.headerSize, from: connection) { [weak self] header in
            guard let self else { return }
            // Any app on the phone can connect here, so nothing but a sane size is accepted.
            guard let size = ScreenLink.size(fromHeader: header) else { return self.end() }
            self.read(size.width * size.height, from: connection) { [weak self] pixels in
                guard let self else { return }
                let frame = ScreenFrame(width: size.width, height: size.height, pixels: pixels)
                self.latest = frame
                self.frames += 1
                self.onFrame(frame)
                self.readFrame(from: connection)
            }
        }
    }

    private func read(_ count: Int, from connection: NWConnection, then next: @escaping @MainActor (Data) -> Void) {
        connection.receive(minimumIncompleteLength: count, maximumLength: count) { [weak self, weak connection] data, _, _, _ in
            MainActor.assumeIsolated {
                guard let self, let connection, connection === self.connection else { return }
                if let data, data.count == count { next(data) } else { self.end() }
            }
        }
    }
}
