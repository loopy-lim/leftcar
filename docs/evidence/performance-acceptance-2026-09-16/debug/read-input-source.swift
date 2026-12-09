import Foundation
import Carbon
var previous = ""
let end = Date().addingTimeInterval(300)
while Date() < end {
    let source = TISCopyCurrentKeyboardInputSource().takeRetainedValue()
    if let raw = TISGetInputSourceProperty(source, kTISPropertyInputSourceID) {
        let id = Unmanaged<CFString>.fromOpaque(raw).takeUnretainedValue() as String
        if id != previous {
            let value: [String: Any] = ["hostTime": Date().timeIntervalSince1970, "inputSource": id]
            print(String(data: try! JSONSerialization.data(withJSONObject: value), encoding: .utf8)!)
            fflush(stdout)
            previous = id
        }
    }
    RunLoop.current.run(until: Date().addingTimeInterval(0.1))
}
