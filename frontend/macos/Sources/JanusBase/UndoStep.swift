import Foundation

extension UndoManager {
    /// ⌘Z does `back`, as a step of its own, named `name` in the Edit menu. The system closes a step only when
    /// the next event comes. What an answer of the server registers, or VoiceOver does, is none: what is done
    /// next would join it, and one ⌘Z take both back.
    @MainActor package func addStep<Target: AnyObject>(_ name: String, for target: Target, back: @escaping @MainActor (Target) -> Void) {
        let alone = groupingLevel == 0, byEvent = groupsByEvent
        if alone {
            groupsByEvent = false
            beginUndoGrouping()
        }
        registerUndo(withTarget: target) { target in MainActor.assumeIsolated { back(target) } }
        setActionName(name)
        if alone {
            endUndoGrouping()
            groupsByEvent = byEvent
        }
    }
}
