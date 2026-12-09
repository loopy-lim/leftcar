// Host-only probe: actual packet preparation and pacing, no capture, encoding,
// network send, Android decoder, display, or product-default changes.
import Foundation
import Darwin

struct Sample: Codable {
    let auBytes: Int
    let bitrate: Int
    let burstDatagrams: Int
    let parityShards: Int
}

@main struct PacingReplayProbe {
    static func quantiles(_ values: [UInt64]) -> [String: Double] {
        let sorted = values.sorted()
        func percentile(_ p: Double) -> Double {
            Double(sorted[max(0, min(sorted.count - 1, Int(ceil(Double(sorted.count) * p)) - 1))])
        }
        return ["p50": percentile(0.5), "p95": percentile(0.95), "max": Double(sorted.last!)]
    }
    static func main() throws {
        guard CommandLine.arguments.count == 4 else {
            throw NSError(domain: "usage: probe fixture.json recorded|burst16|custom16 rounds", code: 1)
        }
        let samples = try JSONDecoder().decode([Sample].self, from: Data(contentsOf: URL(fileURLWithPath: CommandLine.arguments[1])))
        let mode = CommandLine.arguments[2]
        guard ["recorded", "burst16", "custom16"].contains(mode),
            let rounds = Int(CommandLine.arguments[3]), (1...5).contains(rounds),
            !samples.isEmpty, samples.count <= 1000,
            samples.allSatisfy({ (1...1_000_000).contains($0.auBytes) && (1...200_000_000).contains($0.bitrate) && [2,4,8,16].contains($0.burstDatagrams) && (1...4).contains($0.parityShards) }) else {
            throw NSError(domain: "invalid bounded replay input", code: 2)
        }
        let session = CaptureSession(targetAddr: sockaddr_in(), targetPort: 0,
            targetLabel: "offline-pacing-replay", width: 2560, height: 1440, fps: 60,
            backend: .screenCaptureKit, udpStability: AppliedUdpStability(
                profile: mode == "custom16" ? .custom : .auto,
                burstDatagrams: 8, fecParityShards: 2, adaptivePacing: false),
            mediaKey: Data(repeating: 0x19, count: 32))
        let done = DispatchSemaphore(value: 0)
        var outcome: Result<[String: Any], Error>?
        session.networkQueue.async {
            outcome = Result { try replay(session, samples: samples, mode: mode, rounds: rounds) }
            done.signal()
        }
        done.wait()
        let result = try outcome!.get()
        let data = try JSONSerialization.data(withJSONObject: result, options: [.prettyPrinted, .sortedKeys])
        print(String(decoding: data, as: UTF8.self))
    }
    static func replay(_ session: CaptureSession, samples: [Sample], mode: String, rounds: Int) throws -> [String: Any] {
        var prepareUs: [UInt64] = [], drainUs: [UInt64] = [], budgetUs: [UInt64] = []
        var datagrams = 0, bursts = 0, bytes = 0
        for _ in 0..<rounds {
            for sample in samples {
                session.currentAverageBitrate = sample.bitrate
                let burst = mode == "recorded" ? sample.burstDatagrams : 16
                session.activeUdpBurstDatagrams = burst
                session.nextUdpSendNs = 0 // Each sampled AU starts independently; no invented frame trace.
                var frame = Data(repeating: 0x37, count: sample.auBytes + 21)
                frame[0] = 0x47; frame[1] = 0; frame[2] = 1; frame[3] = 0x4c; frame[4] = 0x32
                let preparedAt = DispatchTime.now().uptimeNanoseconds
                guard let prepared = session.prepareUdpAccessUnit(frame, isKeyframe: false, parityOverride: sample.parityShards) else {
                    throw NSError(domain: "production packet preparation failed", code: 3)
                }
                prepareUs.append((DispatchTime.now().uptimeNanoseconds - preparedAt) / 1000)
                let started = DispatchTime.now().uptimeNanoseconds
                for range in udpPacingBurstRanges(datagramCount: prepared.datagrams.count, maxDatagrams: burst) {
                    let count = range.reduce(0) { $0 + prepared.datagrams[$1].count }
                    session.paceUdpDatagram(bytes: count, accessUnitBytes: frame.count,
                        dataFragmentCount: prepared.fragmentCount, selectedParity: sample.parityShards)
                    bursts += 1; bytes += count
                }
                drainUs.append((DispatchTime.now().uptimeNanoseconds - started) / 1000)
                // Include the pacing debit carried to the following AU separately.
                session.paceNetwork(until: session.nextUdpSendNs)
                budgetUs.append((DispatchTime.now().uptimeNanoseconds - started) / 1000)
                datagrams += prepared.datagrams.count
            }
        }
        return ["schema": 2, "qosClass": qos_class_self().rawValue, "mode": mode, "rounds": rounds,
            "sourceSamples": samples.count, "observations": drainUs.count,
            "preparedDatagrams": datagrams, "pacedBursts": bursts, "packetBytesBeforeEncryption": bytes,
            "packetPreparationUs": quantiles(prepareUs), "pacingDrainUs": quantiles(drainUs),
            "pacingIncludingTailUs": quantiles(budgetUs),
            "drainOverFrameBudget": drainUs.filter { $0 > 16_667 }.count,
            "totalDebitOverFrameBudget": budgetUs.filter { $0 > 16_667 }.count,
            "boundary": "independent sampled delta AU sizes; production packet preparation and sleep pacing only; excludes capture encode crypto sendto network receiver display; not physical acceptance"]
    }

}
