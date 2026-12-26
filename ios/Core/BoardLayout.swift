import CoreGraphics

/// Where the tiles lie on the table, in half-tile units around the first tile. The right arm runs
/// right and folds downwards, the left arm runs left and folds upwards, so they never meet.
struct BoardLayout {
    struct Item: Equatable {
        let center: CGPoint
        let lying: Bool
        /// Left and right half when lying, else top and bottom.
        let a: Int, b: Int
        var rect: CGRect {
            let size = lying ? CGSize(width: 2, height: 1) : CGSize(width: 1, height: 2)
            return CGRect(x: center.x - size.width / 2, y: center.y - size.height / 2, width: size.width, height: size.height)
        }
    }

    static let halfWidth: CGFloat = 7
    private(set) var items: [Item] = []
    private var left: Cursor?
    private var right: Cursor?

    /// `origin`: index in `chain` of the tile that was played first.
    init(chain: [Placed], origin: Int) {
        guard chain.indices.contains(origin) else { return }
        let first = chain[origin], double = first.a == first.b
        var right = Cursor(edge: CGPoint(x: double ? 0.5 : 1, y: 0), direction: 1, fold: 1)
        var left = Cursor(edge: CGPoint(x: double ? -0.5 : -1, y: 0), direction: -1, fold: -1)
        let before = chain[..<origin].reversed().map { left.place(near: $0.b, far: $0.a) }
        let after = chain[(origin + 1)...].map { right.place(near: $0.a, far: $0.b) }
        items = before.reversed() + [Item(center: .zero, lying: !double, a: first.a, b: first.b)] + after
        self.left = left
        self.right = right
    }

    /// Where a tile would go; `near` is its half that touches the chain.
    func next(onRight: Bool, near: Int, far: Int) -> Item {
        guard var cursor = onRight ? right : left else { return Item(center: .zero, lying: near != far, a: near, b: far) }
        return cursor.place(near: near, far: far)
    }

    private struct Cursor {
        var edge: CGPoint // middle of the open edge
        var direction: CGFloat
        let fold: CGFloat
        var folded = false // the last tile was the one that turns the corner

        mutating func place(near: Int, far: Int) -> Item {
            let room = BoardLayout.halfWidth - direction * edge.x
            if room < 2 {
                let item = Item(center: CGPoint(x: edge.x - direction / 2, y: edge.y + fold * 1.5), lying: false,
                                a: fold > 0 ? near : far, b: fold > 0 ? far : near)
                edge.y += fold * 3
                direction = -direction
                folded = true
                return item
            }
            // Doubles lie across, except next to a corner, where they would touch the corner tile.
            let across = near == far && !folded && room >= 3
            let length: CGFloat = across ? 1 : 2
            let item = Item(center: CGPoint(x: edge.x + direction * length / 2, y: edge.y), lying: !across,
                            a: direction > 0 ? near : far, b: direction > 0 ? far : near)
            edge.x += direction * length
            folded = false
            return item
        }
    }
}
