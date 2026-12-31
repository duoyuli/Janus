using Janus.Base;

namespace Janus.Platform;

/// <summary>What the one button of the update page does.</summary>
public enum UpdateAction { Check, Download, Restart, Retry }

/// <summary>What the update page says at its top: how things stand, a quieter line on it, how far a download is, and the one thing to do now.</summary>
/// <param name="Progress">How much of a download is here, 0 to 1, while it runs.</param>
/// <param name="Busy">Something goes on that has no measure.</param>
public sealed record UpdateStatus(string Title, string Note = "", double? Progress = null, bool Busy = false, UpdateAction? Action = null, Problem? Problem = null)
{
    /// <summary>There is another version, to download or to restart into.</summary>
    public bool News => Action is UpdateAction.Download or UpdateAction.Restart;

    public static string Label(UpdateAction action) => action switch
    {
        UpdateAction.Check => L.Text("检查更新"),
        UpdateAction.Download => L.Text("下载更新"),
        UpdateAction.Restart => L.Text("重启并更新"),
        _ => L.Text("重试"),
    };
}

/// <summary>A version and what it changed, to read.</summary>
public sealed record VersionNotes(string Version, string Notes, Uri? Page = null);

public sealed partial class Updater
{
    /// <summary>What to say of the update now.</summary>
    public UpdateStatus Status
    {
        get
        {
            if (!Enabled) return new(L.Text("这个 Janus 不会自己更新"), L.Text("从 GitHub 下载安装的 Janus 才检查更新"));
            var next = Versions.Label(Latest?.Version ?? refused ?? "");
            return Now switch
            {
                Phase.Checking => new(L.Text("正在检查更新…"), Busy: true),
                Phase.UpToDate => new(CheckedAt is { } at ? L.Text($"{NothingNewer}，{Format.When(at, Format.NowMs())} 检查过") : NothingNewer, Action: UpdateAction.Check),
                Phase.Available => new(L.Text($"有新版本 {next}"), L.Text($"要下载 {Format.Bytes(size)}，下载时照常用"), Action: UpdateAction.Download),
                Phase.Downloading(var done) => new(L.Text($"正在下载 {next}"), $"{Format.Bytes((long)(size * done))} / {Format.Bytes(size)}", Progress: done),
                Phase.Verifying => new(L.Text($"正在校验 {next}"), L.Text("下载完了，确认它完整、没被改过"), Busy: true),
                Phase.Ready => new(L.Text($"{next} 已下载"), Automatic
                    ? L.Text("没有事在做时会自己装上。现在装会重开 Janus，进行中的任务重开后接着做。")
                    : L.Text("装上时会重开 Janus，进行中的任务重开后接着做。"), Action: UpdateAction.Restart),
                Phase.Relaunching => new(L.Text("正在重开 Janus…"), Busy: true),
                Phase.Failed(true, var why) => new(L.Text($"没能更新到 {next}"), Action: UpdateAction.Retry, Problem: why),
                Phase.Failed(_, var why) => new(L.Text("没能检查更新"), Action: UpdateAction.Retry, Problem: why),
                _ => new(L.Text("还没检查过更新"), L.Text("打开后会自己检查，之后每 5 分钟一次"), Action: UpdateAction.Check),
            };
        }
    }

    /// <summary>Nothing newer on the channel; an app of the other channel waits for one that is.</summary>
    private string NothingNewer => (Following, Following.Carries(Current)) switch
    {
        (Channel.Stable, true) => L.Text("已是最新"),
        (Channel.Rc, true) => L.Text("已是最新的测试版"),
        (Channel.Stable, false) => L.Text("还没有比它新的稳定版"),
        _ => L.Text("还没有比它新的测试版"),
    };

    /// <summary>What following the channel means: which versions come, that an older one never does, and on RC the stable version one gets by switching. Nothing for a stable app on stable, as most are.</summary>
    public string ChannelNote => Following switch
    {
        Channel.Stable when Latest is null && !Channel.Stable.Carries(Current) => L.Text($"只收稳定版。现在装的是测试版 {Current}，不会退回旧版本，有比它新的稳定版时才更新"),
        Channel.Stable => "",
        _ when NewerStable is { } stable => L.Text($"只收测试版，可能不稳定。稳定版已经有 {stable}，想用就换到稳定版"),
        _ when Enabled && Latest is null && !Channel.Rc.Carries(Current) => L.Text($"只收测试版，可能不稳定。现在装的是稳定版 {Current}，有比它新的测试版时才更新"),
        _ => L.Text("只收测试版，可能不稳定"),
    };
}
