using Janus.Base;
using Janus.Platform;

namespace Janus.State;

/// <summary>What the person does about updates of the app, from the page, the sidebar and the menus.</summary>
public sealed partial class AppStore
{
    /// <summary>「检查更新…」: shows the update page and looks for a newer version.</summary>
    public Task CheckForUpdates()
    {
        OpenSettings(State.SettingsSection.Updates);
        return Services.Updater.Check();
    }

    /// <summary>Does what the update page's button says.</summary>
    public Task Update(UpdateAction action) => action switch
    {
        UpdateAction.Check => Services.Updater.Check(),
        UpdateAction.Download => Services.Updater.Download(),
        UpdateAction.Restart => RestartToUpdate(),
        _ => Services.Updater.Retry(),
    };

    /// <summary>Whether an update has to wait: a run is at work, or the steward is; no answer counts as that.</summary>
    public async Task<bool> BusyForUpdate()
    {
        try { return await Api.Get("/api/meta", TimeSpan.FromSeconds(3)) is var meta && (meta["atWork"].Array.Count > 0 || meta["stewardAtWork"].Truthy); }
        catch (ApiException) { return true; }
    }

    /// <summary>Reopening the app cuts off the runs and what the steward is at, so with any under way it asks first.</summary>
    private async Task RestartToUpdate()
    {
        if (await Services.Updater.IsBusy() && !await Services.Effects.Ask(new(L.Text("现在重启并更新？"), L.Text("还有任务、对话在跑，或管家正在做事。重启会中断它们，重开后任务自动接着做。"), L.Text("重启并更新")))) return;
        Services.Updater.Install();
    }
}
