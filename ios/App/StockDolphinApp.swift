import SwiftUI

@main
struct StockDolphinApp: App {
    @StateObject private var model: GameModel
    @StateObject private var floating: FloatingWindow

    @StateObject private var reader: ScreenReader
    @Environment(\.scenePhase) private var phase

    init() {
        let model = GameModel()
        _model = StateObject(wrappedValue: model)
        _reader = StateObject(wrappedValue: ScreenReader(model: model))
        _floating = StateObject(wrappedValue: FloatingWindow(model: model))
    }

    /// Unit tests run inside the app and use the port themselves.
    private func listen() {
        if ProcessInfo.processInfo.environment["XCTestConfigurationFilePath"] == nil { reader.receiver.start() }
    }

    var body: some Scene {
        WindowGroup {
            Group { if let round = model.round { RoundView(round: round) } else { SetupView() } }
                .frame(maxWidth: .infinity, maxHeight: .infinity)
                .background(Color(.systemBackground))
                // The floating window grows out of this layer, which has to stay in place while the screens change.
                .background { if FloatingWindow.isSupported { FloatingSource(layer: floating.layer).frame(width: 200, height: 200) } }
                .environmentObject(model)
                .environmentObject(floating)
                .environmentObject(reader)
                .onAppear { listen() }
                .onChange(of: phase) { if $0 == .active { listen() } }
                .environment(\.layoutDirection, .rightToLeft)
                .tint(.teal)
        }
    }
}
