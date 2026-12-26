import SwiftUI

@main
struct StockDolphinApp: App {
    @StateObject private var model: GameModel
    @StateObject private var floating: FloatingWindow

    @StateObject private var receiver = ScreenReceiver()
    @Environment(\.scenePhase) private var phase

    init() {
        let model = GameModel()
        _model = StateObject(wrappedValue: model)
        _floating = StateObject(wrappedValue: FloatingWindow(model: model))
    }

    /// Unit tests run inside the app and use the port themselves.
    private func listen() {
        if ProcessInfo.processInfo.environment["XCTestConfigurationFilePath"] == nil { receiver.start() }
    }

    var body: some Scene {
        WindowGroup {
            Group { if let round = model.round { RoundView(round: round) } else { SetupView() } }
                .environmentObject(model)
                .environmentObject(floating)
                .environmentObject(receiver)
                .onAppear { listen() }
                .onChange(of: phase) { if $0 == .active { listen() } }
                .environment(\.layoutDirection, .rightToLeft)
                .tint(.teal)
        }
    }
}
