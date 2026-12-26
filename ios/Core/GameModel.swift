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

    /// The round comes from the screen, not from taps.
    @Published var isFollowing = false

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

    /// A round read from the screen.
    func follow(_ next: Round) {
        if next != round { change(to: next) }
    }

    func newRound() {
        picked = []
        change(to: nil)
    }

    var best: Candidate? {
        if case let .analysis(analysis) = advice { return analysis.moves.first }
        return nil
    }
    /// Records the advised move, once the search is done with it.
    func playBest() {
        if case let .analysis(analysis) = advice, analysis.finished, let best { record(.play(best.tile, best.arm)) }
    }

    /// The engine lists a move once when both ends are the same.
    func eitherSide(_ move: Candidate) -> Bool { round?.ends.map { $0.left == $0.right } ?? true }
    func sideName(_ move: Candidate) -> String {
        guard let ends = round?.ends else { return "أول قطعة" }
        // The game bends the line as it likes, so there only the number tells the end.
        if isFollowing { return "على الـ \(move.arm == .left ? ends.left : ends.right)" }
        if eitherSide(move) { return "على الـ \(ends.left)، أي ناحية" }
        return "\((move.arm == .left) != flipped ? "شمال" : "يمين")، على الـ \(move.arm == .left ? ends.left : ends.right)"
    }

    private func change(to next: Round?) {
        round = next
        if let next { picked = Set(next.start.hand.prefix(7)) }
        store.set(next.flatMap { try? JSONEncoder().encode($0) }, forKey: "round")
        engine.stop()
        advice = nil
        guard let next, next.turn == .me, !next.isOver, !next.playable.isEmpty else { return }
        engine.start(next.engineInput) { [weak self] update in
            MainActor.assumeIsolated {
                guard case var .analysis(analysis) = update else { self?.advice = update; return }
                // The engine does not know about a forced opening tile of ours.
                analysis.moves.removeAll { !next.playable.contains($0.tile) }
                self?.advice = .analysis(analysis)
            }
        }
    }
}
