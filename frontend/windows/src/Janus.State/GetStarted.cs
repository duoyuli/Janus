using Janus.Base;
using Janus.Wire;

namespace Janus.State;

/// <summary>「开始使用 Janus」: going where a step is taken, and closing the list or bringing it back.</summary>
public sealed partial class AppStore
{
    /// <summary>The window shows the start page of a Janus without a project, which has the steps itself: the sidebar leaves them to it.</summary>
    public bool OnFirstPage => Screen is Screen.Start(var place) && place == StartPlace.Anywhere && Setup is { Projects.Count: 0 };

    public void Take(GetStarted.Go go)
    {
        switch (go)
        {
            case GetStarted.Go.Agents: OpenSettings(SettingsTab.Agents); break;
            case GetStarted.Go.NewProject: Show(new NewProjectSheet()); break;
            case GetStarted.Go.Start(var project): Open(new Screen.Start(new(project))); break;
            case GetStarted.Go.Record(var id, var owner): Open(new Screen.Record(id, owner)); break;
        }
    }

    /// <summary>The person closed the list: it stays away until the window's menu brings it back, which is said.</summary>
    public async Task CloseGetStarted()
    {
        if (await OpenGetStarted(false)) Show(L.Text("需要时从窗口菜单的「开始使用清单」再打开"));
    }

    /// <summary>The list, as the window's menu and 设置 › 通用 open it, with the settings closed.</summary>
    public async Task ShowGetStarted()
    {
        if (!await OpenGetStarted(true)) return;
        ShowingSettings = false;
        GetStartedAsked++;
    }

    /// <summary>How often the list was asked for: each time the sidebar, which has it, opens.</summary>
    public int GetStartedAsked { get; private set => Set(ref field, value); }

    private async Task<bool> OpenGetStarted(bool open)
    {
        try { await Api.Put("/api/get-started", Json.Of(("open", open)), closed.Token); }
        catch (OperationCanceledException) { return false; }
        catch (ApiException e)
        {
            Fail(e, L.Text("改「开始使用」清单失败"));
            return false;
        }
        await LoadSidebar();
        return true;
    }
}
