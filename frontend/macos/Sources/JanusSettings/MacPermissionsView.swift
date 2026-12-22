import AppKit
import JanusBase
import JanusDesign
import JanusPlatform
import SwiftUI

/// The macOS permissions, one row each: in Settings › 权限, and in the review after installation or
/// an update. The caller supplies the title and the scroll view.
struct MacPermissionsView: View {
    let permissions: MacPermissions

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            Intro(L.text("用到时才需要，可以先跳过。这里看的是 Janus 自己有没有，不改变 Agent 的权限模式。")).padding(.horizontal, 8).padding(.bottom, 6)
            ForEach(MacPermission.allCases) { row($0) }
            if permissions.available { actions } else {
                Note(text: L.text("从已安装的 Janus.app 打开这页。源码运行时权限可能记在终端名下。")).padding(.top, 12)
            }
        }
        .onAppear { permissions.refresh() }
    }

    private func row(_ permission: MacPermission) -> some View {
        let state = permissions.status(permission), active = permissions.current == permission
        return VStack(alignment: .leading, spacing: 0) {
            HStack(spacing: 20) {
                TwoLines(permission.title, permission.purpose)
                Spacer(minLength: 0)
                if active || state == .granted || !permissions.available {
                    Text(state.label).font(.note).foregroundStyle(state == .notGranted ? Color.you : .dim).fixedSize()
                } else {
                    Button(permission.prompts ? L.text("申请授权") : L.text("去打开")) { permissions.begin(permission) }
                        .buttonStyle(.line).controlSize(.small)
                        .disabled(permissions.current != nil)
                }
            }
            if active { steps(permission, state).padding(.top, 10) }
        }
        .rowGround()
    }

    /// What to do in System Settings for the permission being given, under its row.
    private func steps(_ permission: MacPermission, _ state: MacPermissionStatus) -> some View {
        VStack(alignment: .leading, spacing: 10) {
            Text(L.text("去「系统设置 › 隐私与安全性 › \(permission.title)」打开 Janus。列表里没有就点 + 添加当前的 Janus.app，回来会自动检测。"))
            // Switched on in System Settings but not seen here: either Janus has not been reopened
            // since (macOS applies some grants to a new process only), or the switch belongs to the
            // Janus before an update, which macOS treats as another app with the same name.
            if state == .notGranted {
                Text(L.text("已经打开了还是没检测到？先重新打开 Janus。还不行，就在那个列表里删掉旧的 Janus，用 + 加回当前的 Janus.app，再重新打开。"))
                    .foregroundStyle(Color.dim)
            }
            HStack(spacing: 8) {
                Button(L.text("重新检查")) { permissions.refresh() }.buttonStyle(.fill)
                Button(L.text("打开系统设置")) { permissions.openSettings(permission) }.buttonStyle(.line)
                if state == .notGranted { Button(L.text("重新打开 Janus")) { permissions.relaunch() }.buttonStyle(.line) }
                Button(L.text("暂时跳过")) { permissions.skipCurrent() }.buttonStyle(.line)
            }
            .controlSize(.small)
        }
        .font(.note)
        .fixedSize(horizontal: false, vertical: true)
        .inset()
    }

    private var actions: some View {
        VStack(alignment: .leading, spacing: 12) {
            if let error = permissions.error { Note(text: error, tone: .amber) }
            if permissions.flow == .complete {
                Text(permissions.outstanding.isEmpty ? L.text("都已经允许了。") : L.text("还有没允许的，需要时再来。"))
                    .font(.note).foregroundStyle(Color.dim).padding(.horizontal, 8)
            }
            HStack(spacing: 8) {
                if !permissions.outstanding.isEmpty {
                    Button(L.text("一个个打开")) { permissions.beginAll() }.disabled(permissions.current != nil)
                }
                Button(L.text("重新检查")) { permissions.refresh() }
                Button(L.text("在 Finder 中显示 Janus")) { permissions.revealApp() }
            }
            .buttonStyle(.line).controlSize(.small)
            Text(L.text("系统要是说要重启才生效，等任务结束再重开 Janus，并开新的会话。"))
                .font(.note).foregroundStyle(Color.faint).padding(.horizontal, 8)
        }
        .padding(.top, 12)
    }
}

/// The permissions once after installation, or when an update changed who macOS thinks Janus is.
package struct MacPermissionReview: View {
    let permissions: MacPermissions

    package init(permissions: MacPermissions) {
        self.permissions = permissions
    }

    package var body: some View {
        // Nothing to save: one way out, which Esc and ↩ both take.
        SheetLayout(title: L.text("检查 Janus 的系统权限"), subtitle: L.text("首次安装或签名变化后要重新授权；同签名的更新会保留。")) {
            MacPermissionsView(permissions: permissions)
        } footer: {
            Text(L.text("之后可以在「设置 › 权限」接着来。")).font(.note).foregroundStyle(Color.faint)
            Spacer(minLength: 0)
            Button(L.text("完成")) { permissions.dismissReview() }
                .buttonStyle(.primary)
                .keyboardShortcut(.defaultAction)
        }
        .onExitCommand { permissions.dismissReview() }
        .frame(minWidth: 640, idealWidth: 720, minHeight: 480, idealHeight: 620)
    }
}
