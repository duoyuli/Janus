using Janus.Base;

namespace Janus.State;

/// <summary>The guide for a new Janus: one page that hands the setting up to an agent of the person's own, with the line to give it.</summary>
public sealed record GuideSheet() : Sheet("guide");

public sealed partial class AppStore
{
    /// <summary>The person has closed the guide on this computer: it does not open by itself again.</summary>
    internal const string GuideKey = "janus.guideSeen";

    /// <summary>The guide, as 通用 and the menu open it.</summary>
    public void ReplayGuide()
    {
        ShowingSettings = false;
        Show(new GuideSheet());
    }

    /// <summary>Once the lists are read at launch: the guide opens by itself while the list of first steps shows with one still to take. Whoever had started before an
    /// update has no such list.</summary>
    private void OpenGuideIfNew()
    {
        if (!Services.Defaults.Bool(GuideKey) && Sidebar.GetStarted?.Steps.Any(s => !s.Done) == true) Show(new GuideSheet());
    }

    /// <summary>The line for the person's agent on the clipboard.</summary>
    public void CopySetupLine() => _ = Copy(Known.SetupLine, L.Text("已复制，粘贴给你的 Agent"));
}
