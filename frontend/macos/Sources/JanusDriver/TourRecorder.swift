import Foundation
import JanusBase
import JanusState
import JanusWire

/// Records what the app reads, for `just tour` (frontend/macos/e2e/tour.py): between `mark` and
/// `seal`, every answer read lands in the frame named; what is read after the seal (the run moving
/// on before the next mark) is left out.
package final class TourRecorder: ResponseTap, @unchecked Sendable {
    private let lock = NSLock()
    private var frames: [(name: String, at: Double, paths: [String: JSON])] = []
    private var open = false

    /// Begin frame `name`: answers read from now on are its own.
    func mark(_ name: String) {
        lock.withLock {
            frames.append((name, L.nowMs(), [:]))
            open = true
        }
    }

    /// The frame named last is complete.
    func seal() { lock.withLock { open = false } }

    package func note(_ path: String, _ answer: JSON) {
        lock.withLock {
            guard open, !frames.isEmpty else { return }
            frames[frames.count - 1].paths[path] = answer
        }
    }

    /// The recording as `TourTape` reads it, each distinct answer kept once.
    func tape(followUp: String, run: String) -> JSON {
        lock.withLock {
            var answers: [JSON] = []
            var index: [JSON: Int] = [:]
            let out: [JSON] = frames.map { f in
                var paths: [String: JSON] = [:]
                for (path, answer) in f.paths {
                    if let i = index[answer] { paths[path] = JSON(i); continue }
                    index[answer] = answers.count
                    paths[path] = JSON(answers.count)
                    answers.append(answer)
                }
                return ["name": JSON(f.name), "at": .number(f.at.rounded()), "paths": .object(paths)]
            }
            return ["version": JSON(TourTape.version), "followUp": JSON(followUp), "run": JSON(run),
                    "frames": .array(out), "answers": .array(answers)]
        }
    }
}
