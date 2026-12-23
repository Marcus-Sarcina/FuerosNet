// Copyright 2026 FuerosNet contributors. Licensed under Apache-2.0.
//
// Vision QR barcode decoding and AVFoundation camera capture bridge for
// Proof-of-Presence ceremonies (`design §7.1`, §7.5). Compiles cleanly on
// both macOS 14+ and iOS 17+.

import Foundation

#if canImport(CoreGraphics) && canImport(Vision)
import CoreGraphics
import Vision

/// Decodes QR payloads (bootstrap v1/v2 or Base45 optical frames) from
/// `CGImage` or `CVPixelBuffer` camera frames using Apple's `Vision` framework.
public enum VisionQRDecoder {
    /// Detect all QR string payloads in `cgImage`.
    public static func decodeStrings(in cgImage: CGImage) -> [String] {
        let request = VNDetectBarcodesRequest()
        request.symbologies = [.qr]
        let handler = VNImageRequestHandler(cgImage: cgImage, options: [:])
        do {
            try handler.perform([request])
            return (request.results ?? []).compactMap(\.payloadStringValue)
        } catch {
            return []
        }
    }

    /// Detect and Base45-decode all `Optical` payloads in `cgImage`.
    public static func decodeOptical(in cgImage: CGImage) -> [Data] {
        decodeStrings(in: cgImage).compactMap { Optical.bytes($0) }
    }
}
#endif

#if canImport(AVFoundation) && canImport(CoreVideo) && canImport(CoreImage)
@preconcurrency import AVFoundation
import CoreImage
import CoreVideo

/// Captures 640×480 RGB frames from the front camera for `ShellHooks.capture`
/// and `ShellHooks.probe` (`design §7.5`). Starts lazily and releases hardware
/// cleanly on `stop()`.
public final class FaceFrameCapturer: NSObject, AVCaptureVideoDataOutputSampleBufferDelegate, @unchecked Sendable {
    private let lock = NSLock()
    private let queue = DispatchQueue(label: "com.comptus.fueros.facecam")
    private var session: AVCaptureSession?
    private var latestRGB: Data = Data()
    private let ciContext = CIContext()

    public override init() {
        super.init()
    }

    /// Start the front camera capture session if hardware is available.
    public func start() -> Bool {
        lock.lock()
        if session != nil {
            lock.unlock()
            return true
        }
        lock.unlock()

        #if os(iOS)
        let device = AVCaptureDevice.default(.builtInWideAngleCamera, for: .video, position: .front)
        #else
        let device = AVCaptureDevice.default(for: .video)
        #endif
        guard let device, let input = try? AVCaptureDeviceInput(device: device) else {
            return false
        }

        let captureSession = AVCaptureSession()
        captureSession.beginConfiguration()
        if captureSession.canSetSessionPreset(.vga640x480) {
            captureSession.sessionPreset = .vga640x480
        }
        guard captureSession.canAddInput(input) else {
            captureSession.commitConfiguration()
            return false
        }
        captureSession.addInput(input)

        let output = AVCaptureVideoDataOutput()
        output.videoSettings = [
            kCVPixelBufferPixelFormatTypeKey as String: Int(kCVPixelFormatType_32BGRA)
        ]
        output.alwaysDiscardsLateVideoFrames = true
        output.setSampleBufferDelegate(self, queue: queue)
        guard captureSession.canAddOutput(output) else {
            captureSession.commitConfiguration()
            return false
        }
        captureSession.addOutput(output)
        captureSession.commitConfiguration()

        lock.lock()
        session = captureSession
        lock.unlock()

        queue.async {
            captureSession.startRunning()
        }
        return true
    }

    /// Return the most recently captured RGB frame bytes, or empty `Data` if unavailable.
    public func latestFrame() -> Data {
        lock.lock()
        defer { lock.unlock() }
        return latestRGB
    }

    /// Stop and release the camera hardware.
    public func stop() {
        lock.lock()
        let active = session
        session = nil
        latestRGB = Data()
        lock.unlock()
        queue.async {
            active?.stopRunning()
        }
    }

    public func captureOutput(
        _ output: AVCaptureOutput,
        didOutput sampleBuffer: CMSampleBuffer,
        from connection: AVCaptureConnection
    ) {
        guard let pixelBuffer = CMSampleBufferGetImageBuffer(sampleBuffer) else { return }
        let ciImage = CIImage(cvPixelBuffer: pixelBuffer)
        guard let cgImage = ciContext.createCGImage(ciImage, from: ciImage.extent),
              let dataProvider = cgImage.dataProvider,
              let cfData = dataProvider.data else {
            return
        }
        let bytes = cfData as Data
        lock.lock()
        latestRGB = bytes
        lock.unlock()
    }
}
#endif
