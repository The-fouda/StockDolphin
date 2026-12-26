import SwiftUI

struct RoundView: View {
    @EnvironmentObject private var model: GameModel
    @EnvironmentObject private var floating: FloatingWindow
    let round: Round
    /// A tile that fits both ends, waiting for its side.
    @State private var undecided: Tile?
    @State private var askNewRound = false

    var body: some View {
        VStack(spacing: 0) {
            toolbar
            BoardView(round: round, flipped: model.flipped, slots: slots) { model.record(.play($0, $1)) }
                .frame(height: 250)
                .background { if FloatingWindow.isSupported { FloatingSource(layer: floating.layer).padding(20) } }
                .padding(.horizontal).padding(.top, 10)
            ScrollView {
                VStack(spacing: 14) {
                    if round.isOver { result } else if undecided != nil { chooseSide } else if round.turn == .opponent { opponentTurn } else if round.mustDraw { ourDraw } else { ourMove }
                    if !round.isOver { ourHand }
                }
                .padding()
            }
        }
        .onChange(of: round) { _ in undecided = nil }
    }

    /// Where the table offers to put a tile: both ends for the chosen one, else the advised move.
    private var slots: [(tile: Tile, arm: Arm)] {
        if let undecided { return round.arms(for: undecided).map { (undecided, $0) } }
        guard let best = model.best else { return [] }
        return (model.eitherSide(best) ? round.arms(for: best.tile) : [best.arm]).map { (best.tile, $0) }
    }

    // MARK: Parts

    private var toolbar: some View {
        HStack {
            tool("رجوع", "arrow.uturn.backward") { model.undo() }.accessibilityIdentifier("undo")
            tool("اعكس", "arrow.left.arrow.right") { model.flipped.toggle() }
            if FloatingWindow.isSupported { tool("نافذة عايمة", "pip.enter") { floating.toggle() } }
            tool("جولة جديدة", "plus") { if round.isOver { model.newRound() } else { askNewRound = true } }
                .accessibilityIdentifier("new-round")
                .confirmationDialog(Text(verbatim: "تمسح الجولة دي وتبدأ جديدة؟"), isPresented: $askNewRound, titleVisibility: .visible) {
                    Button(role: .destructive) { model.newRound() } label: { Text(verbatim: "ابدأ جديدة") }
                    Button(role: .cancel) {} label: { Text(verbatim: "إلغاء") }
                }
        }
        .padding(.vertical, 6)
        .background(.bar)
    }

    private func tool(_ title: String, _ icon: String, action: @escaping () -> Void) -> some View {
        Button(action: action) {
            VStack(spacing: 3) {
                Image(systemName: icon).font(.title3)
                Text(verbatim: title).font(.caption)
            }
            .frame(maxWidth: .infinity)
        }
    }

    private var chooseSide: some View {
        VStack(spacing: 10) {
            Text(verbatim: "دوس على مكانها في الترابيزة").font(.title3.bold())
            Button { undecided = nil } label: { Text(verbatim: "إلغاء") }.buttonStyle(.bordered)
        }
        .padding(.vertical, 20)
    }

    @ViewBuilder private var ourMove: some View {
        switch model.advice {
        case let .analysis(analysis):
            if let best = analysis.moves.first {
                Button { choose(best) } label: { BestMove(move: best, side: model.sideName(best), analysis: analysis) }
                    .buttonStyle(.plain)
                    .accessibilityIdentifier("best-move")
                ForEach(analysis.moves.dropFirst(), id: \.code) { move in
                    Button { choose(move) } label: {
                        HStack(spacing: 12) {
                            DominoView(a: move.tile.hi, b: move.tile.lo, lying: true).frame(height: 28)
                            Text(verbatim: model.sideName(move))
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
        if model.eitherSide(move) { choose(move.tile) } else { model.record(.play(move.tile, move.arm)) }
    }
}

func percent(_ x: Double) -> String { "\(Int((x * 100).rounded()))%" }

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
