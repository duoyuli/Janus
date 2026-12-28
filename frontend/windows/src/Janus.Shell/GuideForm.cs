using Janus.Base;
using Janus.Design;
using Janus.Settings;
using Janus.State;

namespace Janus.Shell;

/// <summary>The guide: the setting up is handed to an agent of the person's own, with the line the server gives. A switch at the top changes the app's language at once,
/// since a new Janus opens here before the person has found the settings.</summary>
internal sealed partial class GuideForm : SheetFrame
{
    public GuideForm(AppStore root) : base(root, L.Text("欢迎来到 Janus"), L.Text("复制这句话"), () => Copy(root), L.Text("你定目标，一支 Agent 团队替你干活。"), trail: Languages(root), width: 620)
    {
        CancelLabel = L.Text("自己来配");
        Watch(root, () =>
        {
            Form = Parts.Column(14, Parts.Text(L.Text("最快的配法：在这台电脑上找一个 Agent（比如终端里的 Claude Code 或 Codex），把下面这句话发给它，照它说的做。"), wrap: true), SetupLine.Of(root),
                Parts.Text(L.Text("配置时保持 Janus 开着。想自己配，在「设置 › Agent」里添加 Agent；想再看这一页，在「设置 › 关于 › 新手引导」。"), Face.Fine, Theme.Dim, wrap: true));
            Blocked = root.Setup?.SetupLine.Length > 0 ? null : L.Text("正在读取数据…");
        }, nameof(AppStore.Setup));
    }

    private static Task Copy(AppStore root)
    {
        root.CopySetupLine();
        root.CloseSheet();
        return Task.CompletedTask;
    }

    /// <summary>The same choice as 设置 › 通用 › 语言, each in its own words; following the system shows as the language that is.</summary>
    private static Segmented<AppLanguage> Languages(AppStore root) =>
        new("中文 / English", [(AppLanguage.Chinese, "中文"), (AppLanguage.English, "English")], L.ServerLanguage == "en" ? AppLanguage.English : AppLanguage.Chinese, picked =>
        {
            LanguageSettings.Shared.Selection = picked;
            _ = root.LanguageChanged();
        });
}
