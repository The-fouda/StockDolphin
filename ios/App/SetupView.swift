import SwiftUI

struct SetupView: View {
    @EnvironmentObject private var model: GameModel

    var body: some View {
        ScrollView {
            VStack(spacing: 18) {
                ScreenSharing()
                Text(verbatim: "اختار السبع قطع اللي معاك").font(.title2.bold())
                Text(verbatim: "\(model.picked.count) من 7").font(.headline).foregroundStyle(.secondary)
                TileGrid(selected: model.picked, enabled: model.picked.count < 7 ? Set(Tile.all) : model.picked, tap: model.pick)
                Text(verbatim: "مين هيبدأ؟").font(.headline)
                HStack(spacing: 12) {
                    starter("أنا", .me)
                    starter("الخصم", .opponent)
                }
                .disabled(model.picked.count != 7)
            }
            .padding()
        }
    }

    private func starter(_ title: String, _ player: Player) -> some View {
        Button { model.start(player) } label: { Text(verbatim: title).font(.title3.bold()).frame(maxWidth: .infinity, minHeight: 40) }
            .buttonStyle(.borderedProminent)
            .accessibilityIdentifier(player == .me ? "start-me" : "start-opponent")
    }
}
