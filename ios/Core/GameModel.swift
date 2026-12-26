import Foundation

/// The app's state, without any screen: the round, the choice of tiles before it, and the engine's advice.
@MainActor
final class GameModel: ObservableObject {
    /// nil while the seven tiles are being chosen.
    @Published private(set) var round: Round?
    @Published private(set) var picked: Set<Tile> = []
    @Published private(set) var advice: EngineUpdate?
    /// Shows the table mirrored, to match the game on the other screen.
    @Published var flipped = false { didSet { store.set(flipped, forKey: "flipped") } }

    private let engine = Engine()
    private let store: UserDefaults

    init(store: UserDefaults = .standard) {
        self.store = store
        flipped = store.bool(forKey: "flipped")
        if let data = store.data(forKey: "round"), let saved = try? JSONDecoder().decode(Round.self, from: data) { change(to: saved) }
    }

    func pick(_ tile: Tile) {
        if picked.remove(tile) == nil, picked.count < 7 { picked.insert(tile) }
    }

    func start(_ starter: Player) {
        if let round = Round(dealt: picked.sorted { $0.id < $1.id }, starter: starter) { change(to: round) }
    }

    @discardableResult
    func record(_ event: Event) -> Bool {
        guard var next = round, next.record(event) else { return false }
        change(to: next)
        return true
    }

    /// Before the first move this goes back to choosing the tiles.
    func undo() {
        guard var previous = round else { return }
        if previous.log.isEmpty { change(to: nil) } else { previous.undo(); change(to: previous) }
    }

    func newRound() {
        picked = []
        change(to: nil)
    }

    func isLeft(_ arm: Arm) -> Bool { (arm == .left) != flipped }

    private func change(to next: Round?) {
        round = next
        if let next { picked = Set(next.dealt) }
        store.set(next.flatMap { try? JSONEncoder().encode($0) }, forKey: "round")
        engine.stop()
        advice = nil
        guard let next, next.turn == .me, !next.isOver, !next.playable.isEmpty else { return }
        engine.start(next.engineInput) { [weak self] update in
            MainActor.assumeIsolated { self?.advice = update }
        }
    }
}
