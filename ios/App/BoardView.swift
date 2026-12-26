import SwiftUI

/// The table. `slots` are the places where a tile can go now; tapping one plays it there.
struct BoardView: View {
    let round: Round
    let flipped: Bool
    var slots: [(tile: Tile, arm: Arm)] = []
    var tap: (Tile, Arm) -> Void = { _, _ in }

    var body: some View {
        VStack(spacing: 6) {
            HStack(spacing: 4) {
                Text(verbatim: "الخصم \(round.opponentCount)")
                ForEach(0..<min(round.opponentCount, 12), id: \.self) { _ in
                    RoundedRectangle(cornerRadius: 2).fill(.white.opacity(0.75)).frame(width: 9, height: 18)
                }
                Spacer(minLength: 4)
                Text(verbatim: "في السحب \(round.yard)")
            }
            .font(.footnote.bold()).foregroundStyle(.white.opacity(0.9))
            .accessibilityElement(children: .combine)
            table
            if let ends = round.ends {
                HStack {
                    Text(verbatim: "شمال: \(flipped ? ends.right : ends.left)")
                    Spacer()
                    Text(verbatim: "يمين: \(flipped ? ends.left : ends.right)")
                }
                .font(.subheadline.bold()).foregroundStyle(.white)
            }
        }
        .padding(12)
        .background(
            RoundedRectangle(cornerRadius: 18)
                .fill(RadialGradient(colors: [Color(red: 0.08, green: 0.46, blue: 0.38), Color(red: 0.03, green: 0.27, blue: 0.23)], center: .center, startRadius: 10, endRadius: 260))
                .overlay(RoundedRectangle(cornerRadius: 18).strokeBorder(Color(red: 0.42, green: 0.26, blue: 0.14), lineWidth: 5))
        )
        .environment(\.layoutDirection, .leftToRight)
    }

    private var table: some View {
        let chain = flipped ? round.chain.reversed().map(\.mirrored) : round.chain
        let origin = flipped ? chain.count - 1 - round.origin : round.origin
        let layout = BoardLayout(chain: chain, origin: origin)
        let ghosts = slots.map { slot -> (tile: Tile, arm: Arm, item: BoardLayout.Item) in
            let near = round.ends.map { slot.arm == .left ? $0.left : $0.right } ?? (flipped ? slot.tile.lo : slot.tile.hi)
            let far = near == slot.tile.hi ? slot.tile.lo : slot.tile.hi
            return (slot.tile, slot.arm, layout.next(onRight: (slot.arm == .right) != flipped, near: near, far: far))
        }
        let bounds = (layout.items + ghosts.map(\.item)).reduce(CGRect(x: -1, y: -1, width: 2, height: 2)) { $0.union($1.rect) }
        return GeometryReader { space in
            let unit = min(32, space.size.width / bounds.width, space.size.height / bounds.height)
            let point = { (p: CGPoint) in
                CGPoint(x: space.size.width / 2 + (p.x - bounds.midX) * unit, y: space.size.height / 2 + (p.y - bounds.midY) * unit)
            }
            ZStack {
                ForEach(Array(layout.items.enumerated()), id: \.offset) { index, item in
                    domino(item, unit).position(point(item.center)).id(index - origin)
                }
                ForEach(ghosts.indices, id: \.self) { i in
                    let ghost = ghosts[i]
                    Button { tap(ghost.tile, ghost.arm) } label: {
                        domino(ghost.item, unit)
                            .opacity(0.65)
                            .overlay { RoundedRectangle(cornerRadius: 6).stroke(.yellow, style: StrokeStyle(lineWidth: 3, dash: [6, 4])).padding(-3) }
                            .contentShape(Rectangle().inset(by: -10))
                    }
                    .buttonStyle(.plain)
                    .position(point(ghost.item.center))
                    .accessibilityIdentifier("slot-\(ghost.arm == .left ? "left" : "right")")
                }
                if layout.items.isEmpty, ghosts.isEmpty {
                    Text(verbatim: "الترابيزة فاضية").foregroundStyle(.white.opacity(0.7)).position(x: space.size.width / 2, y: space.size.height / 2)
                }
            }
        }
    }

    private func domino(_ item: BoardLayout.Item, _ unit: CGFloat) -> some View {
        DominoView(a: item.a, b: item.b, lying: item.lying)
            .frame(width: item.rect.width * unit - 1.5, height: item.rect.height * unit - 1.5)
            .shadow(color: .black.opacity(0.35), radius: 1.5, y: 1)
    }
}
