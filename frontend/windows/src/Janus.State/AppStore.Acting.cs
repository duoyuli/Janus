using Janus.Base;

namespace Janus.State;

/// <summary>Doing what a problem's buttons say (`IProblemHost`).</summary>
public sealed partial class AppStore
{
    public bool Can(Problem.Target to, Func<Task>? retry) => to switch
    {
        Problem.Target.Retry or Problem.Target.Resume => retry is not null,
        Problem.Target.Open(var place, var item) => Way(place, item) is not null,
        _ => true,
    };

    public async Task Perform(Problem.Target to, Func<Task>? retry)
    {
        switch (to)
        {
            case Problem.Target.Open(var place, var item) when Way(place, item) is { } go: await FromSheet(go); break;
            case Problem.Target.Retry or Problem.Target.Resume when retry is not null: await retry(); break;
            case Problem.Target.Link(var url): Services.Effects.Open(url); break;
        }
    }

    /// <summary>Go to a place in the window. Under a sheet it would not be seen: that closes first, and what is written in it goes only if the person says so.</summary>
    private async Task FromSheet(Action go)
    {
        if (Sheet is not null)
        {
            if (!await MayDiscard()) return;
            CloseSheet();
        }
        go();
    }

    /// <summary>How the app goes to a place the server names (`problem::Place`); null for one Windows has nothing for or that is gone. `permissions` is one: the server means what macOS has to allow, which 权限 has no part for here.</summary>
    private Action? Way(string place, string? item) => place switch
    {
        "general" => () => OpenSettings(SettingsTab.General),
        "agents" => () => OpenSettings(SettingsTab.Agents),
        "library" => () => OpenSettings(SettingsTab.Library),
        "steward" => () => OpenSettings(SettingsTab.Steward),
        "stewardSources" => () => OpenSteward(StewardTab.Sources),
        "stewardWiki" => () => OpenSteward(StewardTab.Wiki),
        "preset" => OpenPresets,
        "project" when item is not null && Project(item) is not null => () => Open(new Screen.Project(item)),
        _ => null,
    };

    /// <summary>The tab of the steward's page the person was taken to; null once the page shows it.</summary>
    public StewardTab? StewardAt { get; set => Set(ref field, value); }

    private void OpenSteward(StewardTab tab)
    {
        StewardAt = tab;
        Open(new Screen.Steward());
    }

    public void Copy(string text) => _ = Copy(text, L.Text("已复制"));

    /// <summary><paramref name="text"/> on the clipboard; <paramref name="said"/> once it is there.</summary>
    public async Task Copy(string text, string said)
    {
        if (await Services.Effects.Copy(text)) Show(said);
    }

    public async Task Report(Problem problem)
    {
        var logs = "";
        try { logs = (await Api.Post("/api/feedback/logs", Json.Of(("of", problem.Logs))))["text"].Str; }
        catch (ApiException)
        {
            // Without the service it goes without the logs.
        }
        await Send(problem.Report, logs);
    }

    /// <summary>What the person writes in Settings › 通用 › 反馈问题, kept while other pages show.</summary>
    public string FeedbackText { get; set => Set(ref field, value); } = "";

    /// <summary>GitHub's page for a new issue with what the person wrote, which is cleared.</summary>
    /// <returns>Whether all that is written went: not where the page did not open, nor with more written since.</returns>
    public async Task<bool> SendFeedback()
    {
        var written = FeedbackText;
        if (!await Send(written, "") || FeedbackText != written) return false;
        FeedbackText = "";
        return true;
    }

    /// <summary>Whether GitHub's page opened: not without what the person is to paste there.</summary>
    private async Task<bool> Send(string text, string logs)
    {
        var issue = Feedback.Of(text, Feedback.Info(Services.Version), logs);
        if (issue.Clipboard is { } rest && !await Services.Effects.Copy(rest)) return false;
        Services.Effects.Open(issue.Url);
        Show(issue.Said);
        return true;
    }
}
