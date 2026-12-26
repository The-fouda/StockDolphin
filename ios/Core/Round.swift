import Foundation

/// One of the 28 tiles, numbered like the engine: 6|6, 5|6 ... 0|6, 5|5, 4|5 ... 0|0.
struct Tile: Hashable, Codable, Identifiable {
    let id: Int
    static let all = (0..<28).map(Tile.init)
    private static let pips: [(hi: Int, lo: Int)] =
        stride(from: 6, through: 0, by: -1).flatMap { hi in stride(from: hi, through: 0, by: -1).map { (hi, $0) } }

    var hi: Int { Tile.pips[id].hi }
    var lo: Int { Tile.pips[id].lo }
    var isDouble: Bool { hi == lo }
    func has(_ pip: Int) -> Bool { hi == pip || lo == pip }
}

enum Player: Int, Codable {
    case me = 0, opponent = 1
    var other: Player { self == .me ? .opponent : .me }
}

/// Raw values are the engine's arm numbers.
enum Arm: Int, Codable { case left = 0, right = 2 }

enum Event: Codable, Equatable {
    case play(Tile, Arm)
    /// The tile is known only for our own draws.
    case draw(Tile?)
    case pass
}

/// A tile on the table as it lies: `a` is its left half.
struct Placed: Equatable {
    let a: Int, b: Int
    var mirrored: Placed { Placed(a: b, b: a) }
}

/// A round of two-player Draw as we see it. Every change goes through `apply`, which refuses illegal events.
struct Round: Equatable {
    let dealt: [Tile]
    let starter: Player
    private(set) var log: [(player: Player, event: Event)] = []
    private(set) var chain: [Placed] = []
    /// Index in `chain` of the tile that was played first.
    private(set) var origin = 0
    private(set) var hand: [Tile]
    /// Tiles in the opponent's hand or the yard.
    private(set) var unseen: Set<Tile>
    private(set) var opponentCount = 7
    private(set) var turn: Player

    init?(dealt: [Tile], starter: Player) {
        guard dealt.count == 7, Set(dealt).count == 7, dealt.allSatisfy({ (0..<28).contains($0.id) }) else { return nil }
        self.dealt = dealt
        self.starter = starter
        hand = dealt
        unseen = Set(Tile.all).subtracting(dealt)
        turn = starter
    }

    static func == (x: Round, y: Round) -> Bool {
        x.dealt == y.dealt && x.starter == y.starter && x.log.map(\.event) == y.log.map(\.event)
    }

    var yard: Int { unseen.count - opponentCount }
    var ends: (left: Int, right: Int)? { chain.isEmpty ? nil : (chain[0].a, chain[chain.count - 1].b) }

    func fits(_ tile: Tile) -> Bool {
        guard let ends else { return true }
        return tile.has(ends.left) || tile.has(ends.right)
    }
    /// The sides this tile can go to. A double on two equal ends is the same move twice.
    func arms(for tile: Tile) -> [Arm] {
        guard let ends else { return [.left] }
        var arms: [Arm] = []
        if tile.has(ends.left) { arms.append(.left) }
        if tile.has(ends.right), !(tile.isDouble && ends.left == ends.right) { arms.append(.right) }
        return arms
    }
    /// What the player to move may play, as far as we know.
    var playable: [Tile] { (turn == .me ? hand : Array(unseen)).filter(fits) }

    /// Neither player can ever play again.
    var isBlocked: Bool { !hand.contains(where: fits) && !unseen.contains(where: fits) }
    var isOver: Bool { hand.isEmpty || opponentCount == 0 || isBlocked }
    var mustDraw: Bool { !isOver && turn == .me && playable.isEmpty && yard > 0 }

    /// Records an event of the player to move, and the passes that follow from it: once the
    /// yard is empty we know both hands. Returns false and changes nothing if it is illegal.
    mutating func record(_ event: Event) -> Bool {
        guard apply(event) else { return false }
        while apply(.pass) {}
        return true
    }

    /// Takes back the last play or draw, with the passes that followed it.
    mutating func undo() {
        var events = log.map(\.event)
        while events.last == .pass { events.removeLast() }
        guard !events.isEmpty, var round = Round(dealt: dealt, starter: starter) else { return }
        for event in events.dropLast() { _ = round.apply(event) }
        self = round
    }

    fileprivate mutating func apply(_ event: Event) -> Bool {
        guard !isOver else { return false }
        let player = turn
        switch event {
        case let .play(tile, arm):
            guard player == .me ? hand.contains(tile) : unseen.contains(tile) else { return false }
            if let ends {
                let end = arm == .left ? ends.left : ends.right
                guard tile.has(end) else { return false }
                let out = tile.lo == end ? tile.hi : tile.lo
                if arm == .left { chain.insert(Placed(a: out, b: end), at: 0); origin += 1 } else { chain.append(Placed(a: end, b: out)) }
            } else {
                guard arm == .left else { return false }
                chain = [Placed(a: tile.hi, b: tile.lo)]
            }
            if player == .me { hand.removeAll { $0 == tile } } else { unseen.remove(tile); opponentCount -= 1 }
            turn = player.other
        case let .draw(tile):
            guard yard > 0, !chain.isEmpty else { return false }
            if player == .me {
                guard let tile, unseen.contains(tile), playable.isEmpty else { return false }
                unseen.remove(tile)
                hand.append(tile)
            } else {
                guard tile == nil else { return false }
                opponentCount += 1
            }
        case .pass:
            guard yard == 0, playable.isEmpty else { return false }
            turn = player.other
        }
        log.append((player, event))
        return true
    }
}

extension Round: Codable {
    private enum Key: CodingKey { case dealt, starter, events }
    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: Key.self)
        let bad = DecodingError.dataCorrupted(.init(codingPath: decoder.codingPath, debugDescription: "illegal round"))
        guard var round = Round(dealt: try c.decode([Tile].self, forKey: .dealt), starter: try c.decode(Player.self, forKey: .starter)) else { throw bad }
        for event in try c.decode([Event].self, forKey: .events) { guard round.apply(event) else { throw bad } }
        self = round
    }
    func encode(to encoder: Encoder) throws {
        var c = encoder.container(keyedBy: Key.self)
        try c.encode(dealt, forKey: .dealt)
        try c.encode(starter, forKey: .starter)
        try c.encode(log.map(\.event), forKey: .events)
    }
}

extension Round {
    /// The position in the engine's binary format (ABI v2, engine/src/wasm.rs).
    var engineInput: [UInt8] {
        func bits(_ tiles: some Sequence<Tile>) -> [UInt8] {
            let mask = tiles.reduce(UInt32(0)) { $0 | 1 << UInt32($1.id) }
            return (0..<4).map { UInt8(truncatingIfNeeded: mask >> (8 * $0)) }
        }
        // version, seats, turn, can draw, score multiple, events, limit (2), teams (4)
        var bytes: [UInt8] = [2, 2, UInt8(turn.rawValue), 8, 5, UInt8(log.count), 100, 0, 0, 1, 0, 0]
        bytes += [UInt8](repeating: 0, count: 16) // match score
        bytes += bits(hand) + bits(unseen)
        bytes += [UInt8](repeating: 255, count: 5) + [UInt8](repeating: 0, count: 8) // empty board
        bytes += [7, 0, 0] + [UInt8](repeating: 0, count: 7) // the opponent's dealt tiles
        for (player, event) in log {
            let seat = UInt8(player.rawValue)
            switch event {
            case let .play(tile, arm): bytes += [seat, UInt8(tile.id * 4 + arm.rawValue)]
            case let .draw(tile): bytes += [4 + seat, UInt8(tile?.id ?? 0)]
            case .pass: bytes += [8 + seat, 0]
            }
        }
        return bytes
    }
}
