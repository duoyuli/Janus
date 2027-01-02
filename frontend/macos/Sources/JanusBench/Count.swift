import Darwin

/// What a piece of work cost: the instructions and cycles this process retired, and the time it held a processor.
struct Cost {
    var instructions: UInt64, cycles: UInt64, cpuNs: UInt64

    private static func now() -> Cost {
        var usage = rusage_info_v6()
        let read = withUnsafeMutablePointer(to: &usage) {
            $0.withMemoryRebound(to: rusage_info_t?.self, capacity: 1) { proc_pid_rusage(getpid(), RUSAGE_INFO_V6, $0) }
        }
        precondition(read == 0 && usage.ri_instructions > 0, "this Mac counts no instructions: a virtual machine, perhaps")
        return Cost(instructions: usage.ri_instructions, cycles: usage.ri_cycles, cpuNs: clock_gettime_nsec_np(CLOCK_PROCESS_CPUTIME_ID))
    }

    /// The least of four rounds of `work`, each of ten milliseconds or more, and how many times a round did it.
    @MainActor static func of(_ work: () -> Void) -> (times: Int, cost: Cost) {
        func round(_ times: Int) -> Cost {
            let before = now()
            for _ in 0..<times { autoreleasepool(invoking: work) }
            return now() - before
        }
        // What is made once and kept is not in it.
        _ = round(2)
        var times = 1
        while round(times).cpuNs < 10_000_000 { times *= 2 }
        let all = (0..<4).map { _ in round(times) }, n = UInt64(times)
        return (times, Cost(instructions: all.map(\.instructions).min()! / n, cycles: all.map(\.cycles).min()! / n, cpuNs: all.map(\.cpuNs).min()! / n))
    }

    private static func - (a: Cost, b: Cost) -> Cost {
        Cost(instructions: a.instructions - b.instructions, cycles: a.cycles - b.cycles, cpuNs: a.cpuNs - b.cpuNs)
    }
}
