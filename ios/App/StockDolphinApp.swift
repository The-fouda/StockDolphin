import SwiftUI

@main
struct StockDolphinApp: App {
    @StateObject private var model: GameModel
    @StateObject private var floating: FloatingWindow

    init() {
        let model = GameModel()
        _model = StateObject(wrappedValue: model)
        _floating = StateObject(wrappedValue: FloatingWindow(model: model))
    }

    var body: some Scene {
        WindowGroup {
            Group { if let round = model.round { RoundView(round: round) } else { SetupView() } }
                .environmentObject(model)
                .environmentObject(floating)
                .environment(\.layoutDirection, .rightToLeft)
                .tint(.teal)
        }
    }
}
