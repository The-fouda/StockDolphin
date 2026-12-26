import ReplayKit
import SwiftUI

/// Starts the screen sharing and shows whether pictures arrive.
struct ScreenSharing: View {
    @EnvironmentObject private var reader: ScreenReader
    @EnvironmentObject private var floating: FloatingWindow

    private var status: String {
        if reader.seesGame { return "بقرا اللعبة ✓" }
        return reader.receiver.isReceiving ? "الشاشة واصلة. افتح جولة Draw" : "1. افتح النافذة  2. دوس العلامة وابدأ البث"
    }

    var body: some View {
        HStack(spacing: 12) {
            BroadcastButton().frame(width: 52, height: 52)
            VStack(alignment: .leading, spacing: 3) {
                Text(verbatim: "اقرا اللعبة لوحدك").font(.headline)
                Text(verbatim: status).font(.subheadline).foregroundStyle(reader.seesGame ? .green : .secondary)
            }
            Spacer(minLength: 0)
            if FloatingWindow.isSupported {
                Button { floating.toggle() } label: { Image(systemName: "pip.enter").font(.title) }
                    .accessibilityLabel(Text(verbatim: "نافذة عايمة"))
            }
        }
        .padding(12)
        .background(.quaternary.opacity(0.5), in: RoundedRectangle(cornerRadius: 14))
    }
}

/// Apple's own button: an app may not start sharing the screen by itself.
private struct BroadcastButton: UIViewRepresentable {
    /// Signing with Sideloadly changes the identifiers, so look ours up.
    private static let extensionID: String? = Bundle.main.builtInPlugInsURL
        .flatMap { try? FileManager.default.contentsOfDirectory(at: $0, includingPropertiesForKeys: nil) }?
        .first { $0.pathExtension == "appex" }.flatMap(Bundle.init(url:))?.bundleIdentifier

    func makeUIView(context: Context) -> RPSystemBroadcastPickerView {
        let view = RPSystemBroadcastPickerView(frame: CGRect(x: 0, y: 0, width: 52, height: 52))
        view.preferredExtension = Self.extensionID
        view.showsMicrophoneButton = false
        return view
    }
    func updateUIView(_: RPSystemBroadcastPickerView, context: Context) {}
}
