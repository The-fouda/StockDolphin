import ReplayKit
import SwiftUI

/// Starts the screen sharing and shows whether pictures arrive.
struct ScreenSharing: View {
    @EnvironmentObject private var receiver: ScreenReceiver

    var body: some View {
        HStack(spacing: 12) {
            BroadcastButton().frame(width: 52, height: 52)
            VStack(alignment: .leading, spacing: 3) {
                Text(verbatim: "قراية الشاشة (تجربة)").font(.headline)
                Text(verbatim: receiver.isReceiving ? "الشاشة واصلة ✓ (\(receiver.frames) صورة)" : "دوس على العلامة وبعدين ابدأ البث")
                    .font(.subheadline).foregroundStyle(receiver.isReceiving ? .green : .secondary)
            }
            Spacer(minLength: 0)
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
