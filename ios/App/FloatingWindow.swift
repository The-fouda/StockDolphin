import AVKit
import Combine
import SwiftUI

/// Shows the advice in a Picture in Picture window over other apps. iOS only floats video, so each
/// change of the advice is drawn as a video frame. The window's skip buttons are its only controls:
/// forward records the advised move, back undoes.
@MainActor
final class FloatingWindow: NSObject, ObservableObject {
    static let isSupported = AVPictureInPictureController.isPictureInPictureSupported()
    let layer = AVSampleBufferDisplayLayer()
    private let model: GameModel
    private var controller: AVPictureInPictureController?
    private var updates: Set<AnyCancellable> = []

    init(model: GameModel) {
        self.model = model
        super.init()
        layer.videoGravity = .resizeAspect
        guard Self.isSupported else { return }
        let controller = AVPictureInPictureController(contentSource: .init(sampleBufferDisplayLayer: layer, playbackDelegate: self))
        controller.canStartPictureInPictureAutomaticallyFromInline = true
        self.controller = controller
        // The model announces changes before they happen, so draw on the next turn of the main loop.
        model.objectWillChange.receive(on: DispatchQueue.main).sink { [weak self] _ in self?.draw() }.store(in: &updates)
        // A layer that is flushed while the app is in the background needs a new frame.
        Timer.publish(every: 1, on: .main, in: .common).autoconnect().sink { [weak self] _ in
            if self?.controller?.isPictureInPictureActive == true { self?.draw() }
        }.store(in: &updates)
        activateAudio()
        draw()
    }

    func toggle() {
        guard let controller else { return }
        if controller.isPictureInPictureActive { controller.stopPictureInPicture() } else {
            activateAudio()
            controller.startPictureInPicture()
        }
    }

    /// Needed for a floating window; mixing keeps the game's own sound.
    private func activateAudio() {
        try? AVAudioSession.sharedInstance().setCategory(.playback, mode: .moviePlayback, options: .mixWithOthers)
        try? AVAudioSession.sharedInstance().setActive(true)
    }

    private func draw() {
        guard let frame = Self.image(of: model).flatMap(Self.sample) else { return }
        if layer.status == .failed { layer.flush() }
        layer.enqueue(frame)
    }

    static func image(of model: GameModel) -> CGImage? {
        let renderer = ImageRenderer(content: FloatingAdvice(model: model))
        renderer.scale = 2
        return renderer.cgImage
    }

    private static func sample(_ image: CGImage) -> CMSampleBuffer? {
        var pixels: CVPixelBuffer?
        let options = [kCVPixelBufferIOSurfacePropertiesKey: [:], kCVPixelBufferCGBitmapContextCompatibilityKey: true] as CFDictionary
        guard CVPixelBufferCreate(nil, image.width, image.height, kCVPixelFormatType_32BGRA, options, &pixels) == kCVReturnSuccess, let pixels else { return nil }
        CVPixelBufferLockBaseAddress(pixels, [])
        CGContext(data: CVPixelBufferGetBaseAddress(pixels), width: image.width, height: image.height, bitsPerComponent: 8,
                  bytesPerRow: CVPixelBufferGetBytesPerRow(pixels), space: CGColorSpaceCreateDeviceRGB(),
                  bitmapInfo: CGImageAlphaInfo.premultipliedFirst.rawValue | CGBitmapInfo.byteOrder32Little.rawValue)?
            .draw(image, in: CGRect(x: 0, y: 0, width: image.width, height: image.height))
        CVPixelBufferUnlockBaseAddress(pixels, [])
        var format: CMVideoFormatDescription?
        CMVideoFormatDescriptionCreateForImageBuffer(allocator: nil, imageBuffer: pixels, formatDescriptionOut: &format)
        guard let format else { return nil }
        var timing = CMSampleTimingInfo(duration: .invalid, presentationTimeStamp: CMClockGetTime(CMClockGetHostTimeClock()), decodeTimeStamp: .invalid)
        var sample: CMSampleBuffer?
        CMSampleBufferCreateReadyWithImageBuffer(allocator: nil, imageBuffer: pixels, formatDescription: format, sampleTiming: &timing, sampleBufferOut: &sample)
        if let sample, let list = CMSampleBufferGetSampleAttachmentsArray(sample, createIfNecessary: true) {
            let first = unsafeBitCast(CFArrayGetValueAtIndex(list, 0), to: CFMutableDictionary.self)
            CFDictionarySetValue(first, Unmanaged.passUnretained(kCMSampleAttachmentKey_DisplayImmediately).toOpaque(), Unmanaged.passUnretained(kCFBooleanTrue).toOpaque())
        }
        return sample
    }
}

extension FloatingWindow: AVPictureInPictureSampleBufferPlaybackDelegate {
    nonisolated func pictureInPictureController(_: AVPictureInPictureController, setPlaying: Bool) {}
    nonisolated func pictureInPictureControllerIsPlaybackPaused(_: AVPictureInPictureController) -> Bool { false }
    nonisolated func pictureInPictureController(_: AVPictureInPictureController, didTransitionToRenderSize: CMVideoDimensions) {}
    nonisolated func pictureInPictureControllerTimeRangeForPlayback(_: AVPictureInPictureController) -> CMTimeRange {
        // Finite, because a live video has no skip buttons.
        let day = CMTime(seconds: 86_400, preferredTimescale: 1)
        return CMTimeRange(start: CMClockGetTime(CMClockGetHostTimeClock()) - day, duration: day + day)
    }
    nonisolated func pictureInPictureController(_: AVPictureInPictureController, skipByInterval interval: CMTime, completion: @escaping () -> Void) {
        let forward = interval.seconds > 0
        DispatchQueue.main.async {
            MainActor.assumeIsolated { if forward { self.model.playBest() } else { self.model.undo() } }
            completion()
        }
    }
}

/// Holds the video layer that the window grows out of.
struct FloatingSource: UIViewRepresentable {
    let layer: AVSampleBufferDisplayLayer
    final class Host: UIView {
        override func layoutSubviews() { super.layoutSubviews(); layer.sublayers?.first?.frame = bounds }
    }
    func makeUIView(context: Context) -> Host {
        let host = Host()
        host.layer.addSublayer(layer)
        return host
    }
    func updateUIView(_: Host, context: Context) {}
}

/// What the floating window shows. Everything is darker than the game's tiles, because the window
/// is in the pictures that the screen reader gets.
struct FloatingAdvice: View {
    let model: GameModel

    var body: some View {
        content
            .frame(width: 200, height: 200)
            .background(Color(red: 0.02, green: 0.16, blue: 0.20))
            .foregroundStyle(Color(white: 0.65))
            .environment(\.layoutDirection, .rightToLeft)
    }

    @ViewBuilder private var content: some View {
        if let round = model.round {
            if round.isOver { message("خلصت", model.isFollowing ? "مستني الجولة الجاية" : "ابدأ جولة جديدة من التطبيق") }
            else if round.turn == .opponent { message("دور الخصم", model.isFollowing ? "بتابع اللعب" : "سجّل لعبته في التطبيق") }
            else if round.mustDraw { message("اسحب", "مفيش معاك قطعة تنفع") }
            else if let best = model.best {
                VStack(spacing: 9) {
                    DominoView(best.tile, lying: true, inverted: true).frame(width: 150, height: 75)
                    Text(verbatim: model.sideName(best)).font(.system(size: 25, weight: .bold)).lineLimit(1).minimumScaleFactor(0.5)
                    Text(verbatim: "فوز \(percent(best.win))").font(.system(size: 30, weight: .heavy)).foregroundStyle(Color(red: 0.85, green: 0.55, blue: 0.1))
                }
                .padding(.horizontal, 10)
            } else { message("بيفكر…", "") }
        } else { message("StockDolphin", model.isFollowing ? "مستني جولة Draw" : "اختار قطعك من التطبيق") }
    }

    private func message(_ title: String, _ detail: String) -> some View {
        VStack(spacing: 8) {
            Text(verbatim: title).font(.system(size: 30, weight: .bold)).lineLimit(1).minimumScaleFactor(0.5)
            Text(verbatim: detail).font(.system(size: 18)).multilineTextAlignment(.center)
        }
        .padding(10)
    }
}
