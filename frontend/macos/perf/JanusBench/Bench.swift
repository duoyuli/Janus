import AppKit
import JanusDesign

/// What the interface's hot paths cost, without a window on screen: each at a few sizes, a line of JSON for each, as `janus-bench` tells of the service's.
///
///     JanusBench [--list] [--only WORD ...] [--size N] [--for SECONDS]
///
/// `--for` does nothing but the work for so long, for `sample` to look at.
@main @MainActor enum Bench {
    static func main() {
        // The app's own settings on this Mac are the person's (`UserDefaults.janus`).
        setenv("JANUS_DEFAULTS_SUITE", "janus-bench", 1)
        var list = false, only: [String] = [], size: Int?, going: Double?
        var args = CommandLine.arguments.dropFirst()
        while let a = args.popFirst() {
            switch a {
            case "--list": list = true
            case "--only": only.append(args.popFirst()!)
            case "--size": size = Int(args.popFirst()!)!
            case "--for": going = Double(args.popFirst()!)!
            default: fatalError("unknown argument \(a)")
            }
        }
        NSApplication.shared.setActivationPolicy(.prohibited)
        Typeface.register()
        for one in cases where only.isEmpty || only.contains(where: one.name.contains) {
            for n in one.sizes where size == nil || size == n {
                if list { print(#"{"name":"\#(one.name)","size":\#(n),"of":"\#(one.of)"}"#); continue }
                let work = one.make(n)
                if let going {
                    let end = Date(timeIntervalSinceNow: going)
                    while Date() < end { autoreleasepool { work() } }
                    continue
                }
                let (times, cost) = Cost.of(work)
                print(#"{"name":"\#(one.name)","size":\#(n),"of":"\#(one.of)","times":\#(times),"shown":\#(one.shown),"instructions":\#(cost.instructions),"cycles":\#(cost.cycles),"cpuNs":\#(cost.cpuNs)}"#)
            }
        }
    }
}
