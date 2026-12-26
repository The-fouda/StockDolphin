import Foundation

struct Candidate: Equatable {
    let tile: Tile
    let arm: Arm
    /// Chance to win the round, 0...1.
    let win: Double
    var code: Int { tile.id * 4 + arm.rawValue }
}

struct Analysis: Equatable {
    /// Every legal move, best first.
    var moves: [Candidate]
    /// Every tile was known, so the result is certain.
    var exact: Bool
    var finished: Bool
}

enum EngineUpdate: Equatable {
    case analysis(Analysis)
    case rejected(code: Int)
}

/// Runs the Rust search in the background, one position at a time.
final class Engine {
    // The C interface has one global search, so all instances share one queue.
    private static let queue = DispatchQueue(label: "engine", qos: .userInitiated)
    private static let enoughSims = 4000.0, maxSims = 20_000.0 // measured: more hardly helps
    private let lock = NSLock()
    private var job = 0

    /// Drops the current search; no update of it arrives after this (call on the main thread).
    func stop() { _ = nextJob() }

    /// Searches `position` and sends updates on the main thread until it is settled.
    func start(_ position: [UInt8], update: @escaping (EngineUpdate) -> Void) {
        let id = nextJob()
        Self.queue.async { [weak self] in
            func send(_ x: EngineUpdate) { DispatchQueue.main.async { if self?.isCurrent(id) == true { update(x) } } }
            guard self?.isCurrent(id) == true else { return }
            guard position.count <= 1024 else { return send(.rejected(code: 1)) }
            engine_input().update(from: position, count: position.count)
            let code = engine_load(position.count, UInt32.random(in: 0...UInt32.max))
            guard code == 0 else { return send(.rejected(code: Int(code))) }
            let exact = engine_results()[1] > 0 // solved before any simulation
            var best: Int?, bestSince = 0.0
            var nextUpdate = Date()
            while self?.isCurrent(id) == true {
                if !exact { engine_think(50) }
                let (sims, moves) = Self.read()
                if moves.first?.code != best { bestSince = sims }
                best = moves.first?.code
                // Settled: the same move has led for the last half of the search.
                let finished = exact || sims >= Self.maxSims || (sims >= Self.enoughSims && bestSince * 2 <= sims)
                if finished || Date() >= nextUpdate {
                    send(.analysis(Analysis(moves: moves, exact: exact, finished: finished)))
                    nextUpdate = Date().addingTimeInterval(0.15)
                }
                if finished { return }
            }
        }
    }

    private static func read() -> (sims: Double, moves: [Candidate]) {
        let r = engine_results()
        let moves = (0..<Int(r[0])).compactMap { i -> Candidate? in
            let row = r + 5 + 5 * i
            let code = Int(row[0])
            guard let arm = Arm(rawValue: code & 3), row[1] > 0 else { return nil }
            return Candidate(tile: Tile(id: code >> 2), arm: arm, win: row[2] / row[1])
        }
        return (r[1], moves)
    }

    private func nextJob() -> Int { lock.lock(); defer { lock.unlock() }; job += 1; return job }
    private func isCurrent(_ id: Int) -> Bool { lock.lock(); defer { lock.unlock() }; return job == id }
}
