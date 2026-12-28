using Janus.Base;
using Janus.Design;
using Janus.State;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;

namespace Janus.Settings;

/// <summary>The line the person pastes into their own Claude Code or Codex, which then sets Janus up with the `janus` command: the server words it, with this
/// Janus's own path.</summary>
public static class SetupLine
{
    /// <summary>「让 Agent 来配置」: what it is about, the line, and 复制.</summary>
    public static Button Ask(AppStore root)
    {
        var ask = Parts.Plain(L.Text("让 Agent 来配置"), () => { });
        ToolTipService.SetToolTip(ask, L.Text("复制一段话给你终端里的 Claude Code 或 Codex，由它来配置 Janus"));
        return Popover.Under(ask, 420, close =>
        {
            var copy = Parts.Primary(L.Text("复制"), () =>
            {
                root.CopySetupLine();
                close();
            });
            copy.HorizontalAlignment = HorizontalAlignment.Right;
            var all = Parts.Column(10, Parts.Text(L.Text("让你的 Agent 来配置"), Face.Strong),
                Parts.Text(L.Text("把这段话发给你终端里的 Claude Code 或 Codex。它先看这台电脑和 Janus 的现状、给出方案，你确认后再动手。"), Face.Note, wrap: true), Of(root),
                Parts.Text(L.Text("它能配 Agent 的凭据和登录、数字员工用哪个 Agent、管家的模型。项目、团队预设、管家的隐私同意和删除仍在应用里做。配置时保持 Janus 开着。"), Face.Note, Theme.Dim, wrap: true), copy);
            all.Padding = new(8);
            return all;
        });
    }

    /// <summary>The line itself, to read and select.</summary>
    public static Border Of(AppStore root)
    {
        var line = Parts.Text((root.Setup?.SetupLine ?? ""), Face.MonoText, wrap: true);
        line.IsTextSelectionEnabled = true;
        return Parts.Inset(line);
    }
}
