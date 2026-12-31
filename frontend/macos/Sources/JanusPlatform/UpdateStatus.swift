import Foundation
import JanusBase

/// What the update page says at its top, in one place: how things stand, a quieter line on it, how
/// far a download is, and the one thing to do now.
package struct UpdateStatus: Equatable {
    /// What the page's one button does.
    package enum Action {
        case check, download, restart, retry

        package var label: String {
            switch self {
            case .check: L.text("检查更新")
            case .download: L.text("下载更新")
            case .restart: L.text("重启并更新")
            case .retry: L.text("重试")
            }
        }
    }

    package var title: String
    package var note = ""
    /// How much of the download is here, while it runs and while it is checked.
    package var progress: Updater.Download?
    /// Something goes on that has no measure.
    package var busy = false
    package var action: Action?
    /// Why it did not work.
    package var problem: Problem?
    /// There is a newer version, or it did not work: said louder than that nothing is new.
    package var isNews = false
}

extension Updater {
    /// Nothing newer on the channel; an app of the other channel waits for one that is.
    private var nothingNewer: String {
        switch (channel, channel.carries(current)) {
        case (.stable, true): L.text("已是最新")
        case (.rc, true): L.text("已是最新的测试版")
        case (.stable, false): L.text("还没有比它新的稳定版")
        case (.rc, false): L.text("还没有比它新的测试版")
        }
    }

    /// What there is to know of the channel followed: why a release candidate does not go back to stable,
    /// and on RC that a version may break and the stable one to get by switching. Nothing of stable alone.
    package var channelNote: String {
        switch channel {
        case .stable where latest == nil && !channel.carries(current):
            L.text("只收稳定版。现在装的是测试版 \(current)，不会退回旧版本，有比它新的稳定版时才更新")
        case .stable: ""
        case .rc:
            if let newerStable {
                L.text("只收测试版，可能不稳定。稳定版已经有 \(newerStable)，想用就换到稳定版")
            } else if enabled, latest == nil, !channel.carries(current) {
                L.text("只收测试版，可能不稳定。现在装的是稳定版 \(current)，有比它新的测试版时才更新")
            } else {
                L.text("只收测试版，可能不稳定")
            }
        }
    }

    /// What to say of the update now.
    package var status: UpdateStatus {
        guard enabled else {
            return UpdateStatus(title: L.text("这个 Janus 不会自己更新"), note: L.text("从 GitHub 下载安装的 Janus 才检查更新"))
        }
        let new = latest.map { Self.label($0.version) } ?? ""
        switch state {
        case .idle:
            return UpdateStatus(title: L.text("还没检查过更新"), note: L.text("打开后会自己检查，之后每 5 分钟一次"), action: .check)
        case .checking:
            return UpdateStatus(title: L.text("正在检查更新…"), busy: true)
        case .upToDate:
            let title = checkedAt.map { L.text("\(nothingNewer)，\(L.dateTime($0.timeIntervalSince1970 * 1000)) 检查过") } ?? nothingNewer
            return UpdateStatus(title: title, action: .check)
        case .available:
            return UpdateStatus(title: L.text("有新版本 \(new)"), note: L.text("要下载 \(L.bytes(downloadSize))，下载时照常用"), action: .download, isNews: true)
        case .downloading(let progress):
            return UpdateStatus(title: L.text("正在下载 \(new)"), note: "\(L.bytes(progress.done)) / \(L.bytes(progress.total))", progress: progress, isNews: true)
        case .verifying:
            return UpdateStatus(title: L.text("正在校验 \(new)"), note: L.text("下载完了，确认它完整、没被改过"), busy: true, isNews: true)
        case .ready:
            let note = automatic
                ? L.text("没有事在做时会自己装上。现在装会重开 Janus，进行中的任务重开后接着做。")
                : L.text("装上时会重开 Janus，进行中的任务重开后接着做。")
            return UpdateStatus(title: L.text("\(new) 已下载"), note: note, action: .restart, isNews: true)
        case .relaunching:
            return UpdateStatus(title: L.text("正在重开 Janus…"), busy: true, isNews: true)
        case .failed(.check, let problem):
            return UpdateStatus(title: L.text("没能检查更新"), action: .retry, problem: problem, isNews: true)
        case .failed(.install, let problem):
            return UpdateStatus(title: L.text("没能更新到 \(new)"), action: .retry, problem: problem, isNews: true)
        }
    }
}
