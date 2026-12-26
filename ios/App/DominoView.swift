import SwiftUI

/// A real domino; `a` is the top half, or the left half when it lies down.
struct DominoView: View {
    let a: Int, b: Int
    var lying = false
    /// Dark tile with light pips, which the screen reader cannot take for one of the game's.
    var inverted = false

    /// Pips of one half: x across the tile, y along it.
    private static let spots: [[(x: CGFloat, y: CGFloat)]] = {
        let l: CGFloat = 0.25, m: CGFloat = 0.5, h: CGFloat = 0.75
        return [[], [(m, m)], [(l, l), (h, h)], [(l, l), (m, m), (h, h)], [(l, l), (l, h), (h, l), (h, h)],
                [(l, l), (l, h), (m, m), (h, l), (h, h)], [(l, l), (l, m), (l, h), (h, l), (h, m), (h, h)]]
    }()

    var body: some View {
        Canvas { context, size in
            let short = min(size.width, size.height), long = max(size.width, size.height)
            let point = { (x: CGFloat, y: CGFloat) in lying ? CGPoint(x: y, y: x) : CGPoint(x: x, y: y) }
            let body = Path(roundedRect: CGRect(origin: .zero, size: size).insetBy(dx: 0.5, dy: 0.5), cornerRadius: short * 0.16)
            context.fill(body, with: .color(inverted ? Color(white: 0.08) : Color(red: 0.98, green: 0.96, blue: 0.90)))
            let edge = inverted ? Color(white: 0.6) : Color.black.opacity(0.45)
            context.stroke(body, with: .color(edge), lineWidth: 1)
            var line = Path()
            line.move(to: point(short * 0.12, long / 2))
            line.addLine(to: point(short * 0.88, long / 2))
            context.stroke(line, with: .color(edge), lineWidth: 1)
            let r = short * 0.095
            for (half, pips) in [a, b].enumerated() {
                for spot in Self.spots[pips] {
                    let c = point(spot.x * short, (CGFloat(half) + spot.y) * long / 2)
                    context.fill(Path(ellipseIn: CGRect(x: c.x - r, y: c.y - r, width: 2 * r, height: 2 * r)), with: .color(Color(white: inverted ? 0.65 : 0.1)))
                }
            }
        }
        .aspectRatio(lying ? 2 : 0.5, contentMode: .fit)
        .environment(\.layoutDirection, .leftToRight)
        .accessibilityElement()
        .accessibilityLabel(Text(verbatim: "\(a) و \(b)"))
    }
}
extension DominoView {
    init(_ tile: Tile, lying: Bool = false, inverted: Bool = false) { self.init(a: tile.hi, b: tile.lo, lying: lying, inverted: inverted) }
}

/// All 28 tiles, each always in the same place.
struct TileGrid: View {
    var selected: Set<Tile> = []
    var enabled: Set<Tile> = Set(Tile.all)
    let tap: (Tile) -> Void

    // Rows of seven: the sixes; fives and 0|0; fours and ones; threes and twos.
    private static let order = [Array(0...6), Array(7...12) + [27], Array(13...17) + [25, 26], Array(18...24)].joined().map(Tile.init)

    var body: some View {
        LazyVGrid(columns: Array(repeating: GridItem(.flexible(), spacing: 7), count: 7), spacing: 7) {
            ForEach(Self.order) { tile in
                Button { tap(tile) } label: {
                    DominoView(tile)
                        .opacity(enabled.contains(tile) ? 1 : 0.18)
                        .overlay { if selected.contains(tile) { RoundedRectangle(cornerRadius: 8).stroke(.teal, lineWidth: 4) } }
                }
                .buttonStyle(.plain)
                .disabled(!enabled.contains(tile))
                .accessibilityAddTraits(selected.contains(tile) ? .isSelected : [])
                .accessibilityIdentifier("tile-\(tile.hi)-\(tile.lo)")
            }
        }
        .environment(\.layoutDirection, .leftToRight)
    }
}
