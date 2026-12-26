import XCTest
@testable import StockDolphin

private func tile(_ a: Int, _ b: Int) -> Tile { Tile.all.first { $0.hi == max(a, b) && $0.lo == min(a, b) }! }

final class CoreTests: XCTestCase {
    private let hand = [tile(6, 6), tile(6, 5), tile(4, 3), tile(3, 3), tile(2, 1), tile(1, 0), tile(0, 0)]

    func testTileNumbersMatchTheEngine() {
        XCTAssertEqual([0, 1, 2, 6, 7, 26, 27].map { [Tile(id: $0).hi, Tile(id: $0).lo] }, [[6, 6], [6, 5], [6, 4], [6, 0], [5, 5], [1, 0], [0, 0]])
    }

    func testRulesAndUndo() throws {
        XCTAssertNil(Round(dealt: [Tile](repeating: tile(1, 1), count: 7), starter: .me))
        XCTAssertNil(Round(dealt: Array(hand.dropLast()), starter: .me))
        var round = try XCTUnwrap(Round(dealt: hand, starter: .me))
        XCTAssertFalse(round.record(.draw(tile(5, 5)))) // we can play
        XCTAssertFalse(round.record(.play(tile(5, 5), .left))) // not ours
        XCTAssertTrue(round.record(.play(tile(6, 5), .left)))
        XCTAssertFalse(round.record(.play(tile(6, 6), .left))) // our tile, their turn
        XCTAssertFalse(round.record(.play(tile(4, 1), .left))) // does not fit
        XCTAssertFalse(round.record(.pass)) // the yard is not empty
        XCTAssertTrue(round.record(.draw(nil)))
        XCTAssertEqual([round.opponentCount, round.yard], [8, 13])
        XCTAssertEqual(round.arms(for: tile(6, 5)), [.left, .right])
        XCTAssertTrue(round.record(.play(tile(5, 2), .right)))
        XCTAssertEqual(round.chain, [Placed(a: 6, b: 5), Placed(a: 5, b: 2)])
        XCTAssertEqual(Set(round.playable), [tile(6, 6), tile(2, 1)])
        let saved = try JSONEncoder().encode(round)
        XCTAssertEqual(try JSONDecoder().decode(Round.self, from: saved), round)
        round.undo()
        XCTAssertEqual([round.opponentCount, round.yard, round.chain.count], [8, 13, 1])
        XCTAssertEqual(round.turn, .opponent)
        round.undo()
        round.undo()
        XCTAssertEqual(round, Round(dealt: hand, starter: .me))
    }

    /// Random rounds to the end: the real engine must accept every position and list exactly the legal moves.
    func testEngineAgreesWithTheRules() throws {
        let engine = Engine()
        var searched = 0, passes = 0
        for _ in 0..<12 {
            let deck = Tile.all.shuffled()
            var theirs = Set(deck[7..<14]), yard = Array(deck[14...])
            var round = try XCTUnwrap(Round(dealt: Array(deck[..<7]), starter: Bool.random() ? .me : .opponent))
            while !round.isOver {
                let options = round.turn == .me ? round.playable : theirs.filter(round.fits)
                if round.turn == .me, !options.isEmpty {
                    let done = expectation(description: "first answer")
                    var answer: EngineUpdate?
                    engine.start(round.engineInput) { update in
                        guard answer == nil, case let .analysis(a) = update else { if case .rejected = update { answer = update; done.fulfill() }; return }
                        if a.finished { answer = update; done.fulfill() }
                    }
                    wait(for: [done], timeout: 20)
                    guard case let .analysis(a) = answer else { return XCTFail("rejected: \(String(describing: answer))") }
                    XCTAssertEqual(Set(a.moves.map(\.tile)), Set(options))
                    XCTAssertTrue(a.moves.allSatisfy { (0...1).contains($0.win) && round.arms(for: $0.tile).contains($0.arm) })
                    searched += 1
                }
                if let next = options.randomElement() {
                    if round.turn == .opponent { theirs.remove(next) }
                    XCTAssertTrue(round.record(.play(next, round.arms(for: next).randomElement()!)))
                } else {
                    let drawn = yard.removeLast()
                    let ours = round.turn == .me
                    if !ours { theirs.insert(drawn) }
                    XCTAssertTrue(round.record(.draw(ours ? drawn : nil)))
                }
                XCTAssertEqual([round.yard, round.opponentCount], [yard.count, theirs.count])
                XCTAssertTrue(theirs.isSubset(of: round.unseen))
            }
            passes += round.log.filter { $0.event == .pass }.count
        }
        XCTAssertGreaterThan(searched, 30)
        print("searched \(searched), passes \(passes)")
    }

    func testEngineRejectsBadInputAndStops() {
        let engine = Engine()
        let rejected = expectation(description: "rejected")
        engine.start([1, 2, 3]) { XCTAssertEqual($0, .rejected(code: 1)); rejected.fulfill() }
        wait(for: [rejected], timeout: 5)

        let late = expectation(description: "no answer after stop")
        late.isInverted = true
        engine.start(Round(dealt: hand, starter: .me)!.engineInput) { _ in late.fulfill() }
        engine.stop()
        wait(for: [late], timeout: 1)
    }

    func testTilesOnTheTableNeverOverlap() {
        for _ in 0..<300 {
            let chain = (0..<28).map { _ in Bool.random() ? Placed(a: 1, b: 2) : Placed(a: 3, b: 3) }
            let layout = BoardLayout(chain: chain, origin: Int.random(in: 0..<28))
            let rects = layout.items.map { $0.rect.insetBy(dx: 0.01, dy: 0.01) }
            for i in rects.indices {
                XCTAssertLessThanOrEqual(max(-rects[i].minX, rects[i].maxX), BoardLayout.halfWidth)
                for j in rects.indices where j > i { XCTAssertFalse(rects[i].intersects(rects[j]), "\(i) \(j)") }
                if i > 0 { XCTAssertTrue(layout.items[i].rect.insetBy(dx: -0.01, dy: -0.01).intersects(layout.items[i - 1].rect), "gap at \(i)") }
            }
        }
    }

    /// The floating window cannot open in the simulator, so look at the picture it would show.
    @MainActor func testFloatingPicture() throws {
        let store = try XCTUnwrap(UserDefaults(suiteName: "floating"))
        store.removePersistentDomain(forName: "floating")
        let model = GameModel(store: store)
        hand.forEach(model.pick)
        model.start(.opponent)
        model.record(.play(tile(6, 4), .left))
        let ready = XCTNSPredicateExpectation(predicate: NSPredicate { _, _ in if case let .analysis(a) = model.advice { return a.finished } else { return false } }, object: nil)
        wait(for: [ready], timeout: 20)
        let picture = XCTAttachment(image: UIImage(cgImage: try XCTUnwrap(FloatingWindow.image(of: model))))
        picture.name = "5-floating"
        picture.lifetime = .keepAlways
        add(picture)
        model.playBest()
        XCTAssertEqual(model.round?.turn, .opponent)
        XCTAssertEqual(model.round?.chain.count, 2)
    }

    /// The way of a screen picture from the extension's sender to the app.
    @MainActor func testScreenFramesArrive() throws {
        XCTAssertNil(ScreenLink.size(fromHeader: Data(count: 12)))
        XCTAssertNil(ScreenLink.size(fromHeader: ScreenLink.header(width: 5000, height: 10)))
        let plane: [UInt8] = [10, 20, 100, 100, 0, 30, 40, 200, 200, 0]
        let frame = ScreenLink.halved(plane, width: 4, height: 2, stride: 5)
        XCTAssertEqual(frame, ScreenFrame(width: 2, height: 1, pixels: Data([25, 150])))

        let receiver = ScreenReceiver()
        receiver.start()
        let sender = ScreenSender()
        let big = ScreenFrame(width: 590, height: 1278, pixels: Data((0..<590 * 1278).map { UInt8(truncatingIfNeeded: $0 * 7) }))
        let arrived = XCTNSPredicateExpectation(predicate: NSPredicate { _, _ in
            if sender.isIdle { sender.send(big) }
            return receiver.frames >= 2
        }, object: nil)
        wait(for: [arrived], timeout: 20)
        XCTAssertEqual(receiver.latest, big)
        sender.close()
        let ended = XCTNSPredicateExpectation(predicate: NSPredicate { _, _ in !receiver.isReceiving }, object: nil)
        wait(for: [ended], timeout: 10)
        receiver.stop()
    }

    /// Rounds as the screen reader describes them, also joined in the middle, and what the engine says to them.
    @MainActor func testRoundsFromTheScreen() throws {
        func mask(_ tiles: [Tile]) -> [UInt8] {
            let m = tiles.reduce(UInt32(0)) { $0 | 1 << UInt32($1.id) }
            return (0..<4).map { UInt8(truncatingIfNeeded: m >> (8 * $0)) }
        }
        let play = { (seat: UInt8, t: Tile, arm: Arm) in [seat, UInt8(t.id * 4 + arm.rawValue)] }
        let store = try XCTUnwrap(UserDefaults(suiteName: "screen"))
        store.removePersistentDomain(forName: "screen")
        let model = GameModel(store: store)
        func advice() throws -> [Candidate] {
            let ready = XCTNSPredicateExpectation(predicate: NSPredicate { _, _ in model.advice != nil }, object: nil)
            wait(for: [ready], timeout: 20)
            guard case let .analysis(a) = model.advice else { XCTFail("\(String(describing: model.advice))"); return [] }
            return a.moves
        }
        // The deal: only our highest tile may open.
        let deal: [UInt8] = [0, 7, 0] + mask(hand) + [0]
        model.follow(try XCTUnwrap(Round(screen: deal)))
        XCTAssertEqual(try advice().map(\.tile), [tile(6, 6)])
        // They open, draw nothing, and it is our turn.
        let opened: [UInt8] = [1, 7, 0] + mask(hand) + [1] + play(1, tile(6, 4), .left)
        model.follow(try XCTUnwrap(Round(screen: opened)))
        XCTAssertEqual(Set(try advice().map(\.tile)), [tile(6, 6), tile(6, 5), tile(4, 3)])
        // Joined later: 1|5 5|6 lie on the table; they drew one and played 6|2.
        let joined: [UInt8] = [1, 5, 2] + mask([tile(2, 1), tile(3, 3)]) + [1, 5, 5, 6] + [2, 5, 0] + play(1, tile(6, 2), .right)
        let round = try XCTUnwrap(Round(screen: joined + [0, 0, 0]))
        XCTAssertEqual([round.opponentCount, round.chain.count, round.turn.rawValue], [5, 3, 0])
        XCTAssertEqual(try JSONDecoder().decode(Round.self, from: JSONEncoder().encode(round)), round)
        model.follow(round)
        XCTAssertEqual(Set(try advice().map(\.arm)), [.left, .right])
        // Nonsense is refused.
        XCTAssertNil(Round(screen: []))
        XCTAssertNil(Round(screen: [UInt8](repeating: 255, count: 256)))
        XCTAssertNil(Round(screen: opened.dropLast(2) + play(1, tile(6, 6), .left)))
    }

    @MainActor func testModelKeepsTheRound() throws {
        let store = try XCTUnwrap(UserDefaults(suiteName: "test"))
        store.removePersistentDomain(forName: "test")
        let model = GameModel(store: store)
        hand.forEach(model.pick)
        model.pick(tile(5, 5)) // an eighth tile is ignored
        model.start(.opponent)
        XCTAssertTrue(model.record(.play(tile(6, 4), .left)))
        XCTAssertEqual(GameModel(store: store).round, model.round)
        model.undo()
        model.undo()
        XCTAssertNil(model.round)
        XCTAssertEqual(model.picked, Set(hand))
        XCTAssertNil(GameModel(store: store).round)
    }
}
