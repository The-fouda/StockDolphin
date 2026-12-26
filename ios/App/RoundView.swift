import SwiftUI

struct RoundView: View {
    @EnvironmentObject private var model: GameModel
    let round: Round
    /// A tile that fits both ends, waiting for its side.
    @State private var undecided: Tile?
    @State private var askNewRound = false

    var body: some View {
        VStack(spacing: 0) {
            toolbar
            ScrollView {
                VStack(spacing: 14) {
                    BoardView(round: round, flipped: model.flipped)
                    if round.isOver { result } else if round.turn == .opponent { opponentTurn } else if round.mustDraw { ourDraw } else { ourMove }
                    if !round.isOver { ourHand }
                }
                .padding()
            }
        }
        .confirmationDialog(Text(verbatim: "تتحط على أنهي ناحية؟"), isPresented: Binding(get: { undecided != nil }, set: { if !$0 { undecided = nil } }), titleVisibility: .visible, presenting: undecided) { tile in
            ForEach(round.arms(for: tile), id: \.self) { arm in
                Button { model.record(.play(tile, arm)) } label: { Text(verbatim: sideName(arm)) }
            }
            Button(role: .cancel) {} label: { Text(verbatim: "إلغاء") }
        }
    }

    // MARK: Parts

    private var toolbar: some View {
        HStack {
            Button { model.undo() } label: { Label { Text(verbatim: "رجوع") } icon: { Image(systemName: "arrow.uturn.backward") } }
                .accessibilityIdentifier("undo")
            Spacer()
            Button { model.flipped.toggle() } label: { Label { Text(verbatim: "اعكس") } icon: { Image(systemName: "arrow.left.arrow.right") } }
            Spacer()
            Button { if round.isOver { model.newRound() } else { askNewRound = true } } label: { Label { Text(verbatim: "جولة جديدة") } icon: { Image(systemName: "plus") } }
                .accessibilityIdentifier("new-round")
                .confirmationDialog(Text(verbatim: "تمسح الجولة دي وتبدأ جديدة؟"), isPresented: $askNewRound, titleVisibility: .visible) {
                    Button(role: .destructive) { model.newRound() } label: { Text(verbatim: "ابدأ جديدة") }
                    Button(role: .cancel) {} label: { Text(verbatim: "إلغاء") }
                }
        }
        .font(.subheadline)
        .padding(.horizontal)
        .padding(.vertical, 10)
        .background(.bar)
    }

    @ViewBuilder private var ourMove: some View {
        switch model.advice {
        case let .analysis(analysis):
            if let best = analysis.moves.first {
                Button { choose(best) } label: { BestMove(move: best, side: sideName(best), analysis: analysis) }
                    .buttonStyle(.plain)
                    .accessibilityIdentifier("best-move")
                ForEach(analysis.moves.dropFirst(), id: \.code) { move in
                    Button { choose(move) } label: {
                        HStack(spacing: 12) {
                            DominoView(a: move.tile.hi, b: move.tile.lo, lying: true).frame(height: 28)
                            Text(verbatim: sideName(move))
                            Spacer()
                            Text(verbatim: percent(move.win)).monospacedDigit().bold()
                        }
                        .padding(10)
                        .background(.quaternary.opacity(0.5), in: RoundedRectangle(cornerRadius: 10))
                    }
                    .buttonStyle(.plain)
                }
            }
        case let .rejected(code):
            Text(verbatim: "المحرك رفض الوضع ده (كود \(code)). راجع اللعب بزرار رجوع.").foregroundStyle(.red)
        case nil:
            ProgressView().frame(height: 120)
        }
    }

    private var ourDraw: some View {
        VStack(spacing: 10) {
            Text(verbatim: "مفيش معاك قطعة تنفع. اسحب ودوس على اللي سحبتها").font(.headline).multilineTextAlignment(.center)
            TileGrid(enabled: round.unseen) { model.record(.draw($0)) }
        }
    }

    private var opponentTurn: some View {
        VStack(spacing: 10) {
            Text(verbatim: "دور الخصم: لعب إيه؟").font(.headline)
            if round.yard > 0, !round.chain.isEmpty {
                Button { model.record(.draw(nil)) } label: { Text(verbatim: "الخصم سحب قطعة").bold().frame(maxWidth: .infinity, minHeight: 32) }
                    .buttonStyle(.bordered)
                    .accessibilityIdentifier("opponent-draw")
            }
            TileGrid(enabled: Set(round.playable), tap: choose)
        }
    }

    private var ourHand: some View {
        VStack(spacing: 6) {
            Text(verbatim: "إيدك").font(.subheadline).foregroundStyle(.secondary)
            LazyVGrid(columns: [GridItem(.adaptive(minimum: 36, maximum: 40), spacing: 7)], spacing: 7) {
                ForEach(round.hand) { tile in
                    let canPlay = round.turn == .me && round.fits(tile)
                    Button { choose(tile) } label: { DominoView(tile).opacity(canPlay || round.turn == .opponent ? 1 : 0.4) }
                        .buttonStyle(.plain)
                        .disabled(!canPlay)
                }
            }
        }
    }

    private var result: some View {
        let ours = round.hand.reduce(0) { $0 + $1.hi + $1.lo }, theirs = round.unseen.reduce(0) { $0 + $1.hi + $1.lo }
        let title: String
        if round.hand.isEmpty { title = "كسبت الجولة! 🎉" }
        else if round.opponentCount == 0 { title = "الخصم كسب الجولة" }
        else if round.yard > 0 { title = "اللعبة قفلت" }
        else { title = "اللعبة قفلت: معاك \(ours) نقطة ومع الخصم \(theirs)" }
        return VStack(spacing: 16) {
            Text(verbatim: title).font(.title2.bold()).multilineTextAlignment(.center)
            Button { model.newRound() } label: { Text(verbatim: "جولة جديدة").font(.title3.bold()).frame(maxWidth: .infinity, minHeight: 40) }
                .buttonStyle(.borderedProminent)
        }
        .padding(.vertical, 30)
    }

    // MARK: Actions and names

    private func choose(_ tile: Tile) {
        let arms = round.arms(for: tile)
        if arms.count == 1 { model.record(.play(tile, arms[0])) } else { undecided = tile }
    }
    private func choose(_ move: Candidate) {
        if eitherSide(move) { choose(move.tile) } else { model.record(.play(move.tile, move.arm)) }
    }

    /// The engine lists a move once when both ends are the same.
    private func eitherSide(_ move: Candidate) -> Bool { round.ends.map { $0.left == $0.right } ?? true }
    private func sideName(_ move: Candidate) -> String {
        guard let ends = round.ends else { return "أول قطعة" }
        return eitherSide(move) ? "على الـ \(ends.left)، أي ناحية" : sideName(move.arm)
    }
    private func sideName(_ arm: Arm) -> String {
        guard let ends = round.ends else { return "" }
        return "\(model.isLeft(arm) ? "شمال" : "يمين")، على الـ \(arm == .left ? ends.left : ends.right)"
    }
}

private func percent(_ x: Double) -> String { "\(Int((x * 100).rounded()))%" }

private struct BestMove: View {
    let move: Candidate
    let side: String
    let analysis: Analysis

    var body: some View {
        HStack(spacing: 18) {
            DominoView(move.tile).frame(height: 110)
            VStack(alignment: .leading, spacing: 6) {
                Text(verbatim: "أحسن لعبة").font(.subheadline).foregroundStyle(.secondary)
                Text(verbatim: side).font(.title2.bold())
                Text(verbatim: "فرصة الفوز \(percent(move.win))").font(.title3.bold()).foregroundStyle(.teal)
                Text(verbatim: analysis.exact ? "حساب مؤكد" : analysis.finished ? "دوس هنا لما تلعبها" : "لسه بيفكر…").font(.footnote).foregroundStyle(.secondary)
            }
            Spacer(minLength: 0)
        }
        .padding(14)
        .background(.teal.opacity(0.14), in: RoundedRectangle(cornerRadius: 16))
        .overlay { RoundedRectangle(cornerRadius: 16).stroke(.teal, lineWidth: 2) }
        .contentShape(Rectangle())
    }
}

/// The table: the chain folded into rows like a snake, with the open ends above it.
private struct BoardView: View {
    let round: Round
    let flipped: Bool
    private static let perRow = 6

    var body: some View {
        let chain = flipped ? round.chain.reversed().map(\.mirrored) : round.chain
        VStack(spacing: 8) {
            Text(verbatim: "مع الخصم \(round.opponentCount) · في السحب \(round.yard)").font(.subheadline).foregroundStyle(.white.opacity(0.85))
            if let first = chain.first, let last = chain.last {
                HStack {
                    end("شمال", first.a)
                    Spacer()
                    end("يمين", last.b)
                }
                VStack(spacing: 4) {
                    ForEach(Array(stride(from: 0, to: chain.count, by: Self.perRow)), id: \.self) { start in
                        let back = start / Self.perRow % 2 == 1
                        let row = Array(chain[start..<min(start + Self.perRow, chain.count)])
                        let shown = back ? row.reversed().map(\.mirrored) : row
                        HStack(spacing: 2) {
                            if back { Spacer(minLength: 0) }
                            ForEach(shown.indices, id: \.self) { i in DominoView(a: shown[i].a, b: shown[i].b, lying: true).frame(width: 50, height: 25) }
                            if !back, chain.count > Self.perRow { Spacer(minLength: 0) }
                        }
                        .frame(width: chain.count > Self.perRow ? 310 : nil)
                    }
                }
            } else {
                Text(verbatim: "الترابيزة فاضية").foregroundStyle(.white.opacity(0.7)).padding(.vertical, 12)
            }
        }
        .environment(\.layoutDirection, .leftToRight)
        .padding(12)
        .frame(maxWidth: .infinity)
        .background(Color(red: 0.05, green: 0.35, blue: 0.30), in: RoundedRectangle(cornerRadius: 16))
    }

    private func end(_ name: String, _ pip: Int) -> some View {
        Text(verbatim: "\(name): \(pip)").font(.headline).foregroundStyle(.white)
            .padding(.horizontal, 12).padding(.vertical, 5)
            .background(.white.opacity(0.18), in: Capsule())
    }
}
