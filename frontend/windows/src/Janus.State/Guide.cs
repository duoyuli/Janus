using Janus.Base;

namespace Janus.State;

/// <summary>The guide for a new Janus: one page that hands the setting up to an agent of the person's own, with the line to give it.</summary>
public sealed record GuideSheet() : Sheet("guide");

public sealed partial class AppStore
{
    /// <summary>The person has closed the guide on this computer: it does not open by itself again.</summary>
    internal const string GuideKey = "janus.guideSeen";

    /// <summary>The guide, as 关于 and the menu open it.</summary>
    public void ReplayGuide()
    {
        ShowingSettings = false;
        Show(new GuideSheet());
    }

    /// <summary>Once the setup is read at launch: the guide opens by itself for a Janus with a first step still to take. One set up already, by a release without the
    /// guide, never shows it by itself, whatever is taken away later.</summary>
    private void OpenGuideIfNew()
    {
        if (Services.Defaults.Bool(GuideKey) || Setup is not { FirstSteps.Count: > 0 } setup) return;
        if (setup.FirstSteps.Any(done => !done)) Show(new GuideSheet());
        else Services.Defaults.Set(GuideKey, true);
    }

    /// <summary>The line for the person's agent on the clipboard.</summary>
    public void CopySetupLine()
    {
        Services.Effects.Copy(Known.SetupLine);
        Show(L.Text("已复制，粘贴给你的 Agent"));
    }
}
