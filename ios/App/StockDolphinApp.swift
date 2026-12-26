import SwiftUI

@main
struct StockDolphinApp: App {
    @StateObject private var model = GameModel()

    var body: some Scene {
        WindowGroup {
            Group { if let round = model.round { RoundView(round: round) } else { SetupView() } }
                .environmentObject(model)
                .environment(\.layoutDirection, .rightToLeft)
                .tint(.teal)
        }
    }
}
