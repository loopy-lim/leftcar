import Foundation
import AppKit
import ScreenCaptureKit
import VideoToolbox
import CoreMedia
import CoreVideo
import CoreGraphics
import IOSurface
import Security
import Darwin
import OSLog

extension CaptureSession {
     func setupEncoder(for imageBuffer: CVImageBuffer) {
        let w = Int32(CVPixelBufferGetWidth(imageBuffer))
        let h = Int32(CVPixelBufferGetHeight(imageBuffer))
        let latencyPolicy = encoderLatencyPolicy(width: UInt32(w), height: UInt32(h))

        let activeCount = max(1, withRegistry { $0.count })
        let rememberedCeiling = peerCongestionStartCeiling(
            addressHostOrder: UInt32(bigEndian: targetAddr.sin_addr.s_addr),
            nowNs: DispatchTime.now().uptimeNanoseconds
        )
        let avgBitrate = Double(initialAverageBitrate(
            width: UInt32(w),
            height: UInt32(h),
            fps: fps,
            contentMode: contentMode,
            activeCount: activeCount,
            remoteLink: isRemoteMediaPeer,
            rememberedCeiling: rememberedCeiling
        ))

        stateLock.lock()
        let requestedExperiment = requestedEncoderExperiment
        stateLock.unlock()
        let policies = encoderSessionPolicies(
            for: requestedExperiment,
            width: UInt32(w),
            height: UInt32(h),
            contentMode: contentMode.rawValue
        )
        let availableEncoders = availableEncoderDescriptors()
        var lastFailure = "no encoder session policy"
        stateLock.lock()
        var aveFallbackReason = encoderFallbackReason
        stateLock.unlock()

        for policy in policies {
            switch attemptEncoderSetup(
                policy: policy,
                width: w,
                height: h,
                latencyPolicy: latencyPolicy,
                averageBitrate: avgBitrate,
                requestedExperiment: requestedExperiment,
                availableEncoders: availableEncoders,
                priorAveFallbackReason: aveFallbackReason
            ) {
            case .installed:
                return
            case let .failed(reason):
                lastFailure = reason
                if policy.mode == .ave {
                    aveFallbackReason = reason
                }
            }
        }

        stateLock.lock()
        encoderFallbackReason = requestedExperiment == .auto
            ? aveFallbackReason
            : nil
        stateLock.unlock()
        setLastError(lastFailure)
        markStopped(lastFailure)
    }

}
