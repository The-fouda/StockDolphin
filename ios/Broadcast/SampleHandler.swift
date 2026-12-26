import ReplayKit

/// Runs while the user shares the screen: passes about four pictures a second to the app and
/// keeps none. All reading happens in the app, because an extension may only use 50 MB.
final class SampleHandler: RPBroadcastSampleHandler {
    private var sender: ScreenSender?
    private var last = Date.distantPast

    override func broadcastStarted(withSetupInfo setupInfo: [String: NSObject]?) { sender = ScreenSender() }
    override func broadcastFinished() { sender?.close() }

    override func processSampleBuffer(_ sampleBuffer: CMSampleBuffer, with type: RPSampleBufferType) {
        guard type == .video, let sender, Date().timeIntervalSince(last) >= 0.25 else { return }
        last = Date()
        if sender.secondsAlone > 15 {
            finishBroadcastWithError(NSError(domain: "StockDolphin", code: 1, userInfo: [NSLocalizedDescriptionKey: "افتح StockDolphin وشغّل النافذة العايمة، وبعدين ابدأ تاني."]))
            self.sender = nil
            return
        }
        guard sender.isIdle, let buffer = CMSampleBufferGetImageBuffer(sampleBuffer), CVPixelBufferIsPlanar(buffer) else { return }
        CVPixelBufferLockBaseAddress(buffer, .readOnly)
        defer { CVPixelBufferUnlockBaseAddress(buffer, .readOnly) }
        // Plane 0 of the camera-style formats that ReplayKit delivers is the brightness.
        guard let plane = CVPixelBufferGetBaseAddressOfPlane(buffer, 0) else { return }
        sender.send(ScreenLink.halved(plane.assumingMemoryBound(to: UInt8.self), width: CVPixelBufferGetWidthOfPlane(buffer, 0),
                                      height: CVPixelBufferGetHeightOfPlane(buffer, 0), stride: CVPixelBufferGetBytesPerRowOfPlane(buffer, 0),
                                      videoRange: CVPixelBufferGetPixelFormatType(buffer) == kCVPixelFormatType_420YpCbCr8BiPlanarVideoRange))
    }
}
