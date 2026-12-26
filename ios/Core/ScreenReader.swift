import Combine
import Foundation

/// Reads the game from the shared screen and keeps the model's round up to date.
@MainActor
final class ScreenReader: ObservableObject {
    /// The game's table was readable within the last seconds.
    @Published private(set) var seesGame = false
    let receiver = ScreenReceiver()

    // The Rust reader has one global state, so it lives on one queue.
    private static let queue = DispatchQueue(label: "screen.reader", qos: .userInitiated)
    private let model: GameModel
    private var busy = false
    private var lastSeen = Date.distantPast
    private var updates: Set<AnyCancellable> = []

    init(model: GameModel) {
        self.model = model
        receiver.onFrame = { [weak self] in self?.read($0) }
        receiver.$isReceiving.removeDuplicates().sink { [weak self] on in
            self?.model.isFollowing = on
            self?.seesGame = false
            Self.queue.async { screen_reset() }
        }.store(in: &updates)
        receiver.objectWillChange.sink { [weak self] _ in self?.objectWillChange.send() }.store(in: &updates)
    }

    private func read(_ frame: ScreenFrame) {
        guard !busy else { return }
        busy = true
        Self.queue.async {
            let (result, round) = Self.look(at: frame)
            DispatchQueue.main.async { [weak self] in
                guard let self else { return }
                self.busy = false
                guard self.receiver.isReceiving else { return }
                if result >= 0 { self.lastSeen = Date() }
                let sees = Date().timeIntervalSince(self.lastSeen) < 6
                if sees != self.seesGame { self.seesGame = sees }
                if let round { self.model.follow(round) }
            }
        }
    }

    /// -1: no table, 0: nothing new, 1: the round changed.
    nonisolated private static func look(at frame: ScreenFrame) -> (Int32, Round?) {
        guard frame.pixels.count == frame.width * frame.height else { return (-1, nil) }
        let result = frame.pixels.withUnsafeBytes { screen_see($0.bindMemory(to: UInt8.self).baseAddress!, frame.width, frame.height) }
        guard result == 1 else { return (result, nil) }
        return (1, Round(screen: Array(UnsafeBufferPointer(start: screen_round(), count: 256))))
    }
}
