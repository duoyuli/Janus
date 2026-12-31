using System.Runtime.InteropServices;
using Janus.Platform;
using Janus.State;
using static Janus.Tests.OneThread;

namespace Janus.Tests;

/// <summary>The clipboard while another program holds it: `SetContent` and what is read of it throw then, and a click has nobody to catch that.</summary>
public sealed class PatientEffectsTests
{
    private static Exception Held => Marshal.GetExceptionForHR(unchecked((int)0x800401D0))!;

    private static (NoEffects, PatientEffects, List<string>) Made()
    {
        var (inner, said) = (new NoEffects(), new List<string>());
        return (inner, new(inner, said.Add) { Pause = TimeSpan.FromMilliseconds(1) }, said);
    }

    [Fact]
    public void Held_for_a_moment_it_is_copied_all_the_same() => Run(async () =>
    {
        var (inner, effects, said) = Made();
        inner.HeldFor = 3;
        Assert.True(await effects.Copy("命令"));
        Assert.Equal("命令", inner.Copied);
        Assert.Empty(said);
    });

    [Fact]
    public void Held_for_good_the_person_is_told_and_nothing_is_thrown() => Run(async () =>
    {
        var (inner, effects, said) = Made();
        inner.HeldFor = int.MaxValue;
        Assert.False(await effects.Copy("命令"));
        Assert.Null(inner.Copied);
        Assert.Contains("剪贴板", Assert.Single(said), StringComparison.Ordinal);
    });

    [Fact]
    public void What_is_pasted_is_read_again_and_then_told_of() => Run(async () =>
    {
        var (_, effects, said) = Made();
        var asked = 0;
        Assert.Equal("字", await effects.Bring<string>(() => ++asked < 3 ? throw Held : Task.FromResult<string?>("字")));
        Assert.Null(await effects.Bring(() => Task.FromResult<string?>(null)));
        Assert.Empty(said);
        Assert.Null(await effects.Bring<string>(async () => { await Task.Yield(); throw new UnauthorizedAccessException(); }));
        Assert.Single(said);
    });

    /// <summary>No program for the address, a picker Windows does not open: the person is told, and the app goes on.</summary>
    [Fact]
    public void What_does_not_open_is_told_and_nothing_is_thrown() => Run(async () =>
    {
        var (inner, effects, said) = Made();
        inner.Refuses = new System.ComponentModel.Win32Exception(1155);
        effects.Open(new("mailto:a@b.c"));
        Assert.Contains("mailto:a@b.c", said[0], StringComparison.Ordinal);
        effects.Reveal("/nowhere");
        Assert.Equal(2, said.Count);
        Assert.False(effects.OpenFile("/a.txt") || effects.OpenInObsidian(new("obsidian://open?path=a")));
        Assert.Equal(2, said.Count);
        inner.Refuses = Marshal.GetExceptionForHR(unchecked((int)0x80004005));
        Assert.Equal((null, null, null), (await effects.PickFolder(), await effects.PickFile([".png"]), await effects.PickSave("a.txt")));
        Assert.Empty(await effects.PickFiles([".md"]));
        Assert.Empty(await effects.PickInHome(true));
        Assert.Equal(7, said.Count);
    });

    /// <summary>The app's own effects are these: whoever copies is told what came of it, and 「已复制」 only once it is so.</summary>
    [Fact]
    public void The_app_says_copied_only_when_it_is() => Run(async () =>
    {
        var service = new FakeService();
        var backend = new Backend(new(Path.GetTempPath()), new Dictionary<string, string>(), null!, _ => Task.FromResult<Janus.Base.Json?>(null), "1.0", "");
        Assert.IsType<PatientEffects>(new AppModel(backend, new(service.Effects, new()), _ => service.Api).Services.Effects);

        var said = new List<string>();
        var root = new AppStore(service.Api, new(new PatientEffects(service.Effects, said.Add) { Pause = TimeSpan.FromMilliseconds(1) }, new()));
        service.Effects.HeldFor = int.MaxValue;
        await root.Copy("命令", "已复制");
        Assert.Null(root.Toast);
        Assert.Single(said);
        service.Effects.HeldFor = 0;
        await root.Copy("命令", "已复制");
        Assert.Equal("已复制", root.Toast);
    });

    /// <summary>A long report goes by the clipboard: without it GitHub's page asks for what is not there, so neither opens and the words stay.</summary>
    [Fact]
    public void A_report_that_could_not_be_copied_stays() => Run(async () =>
    {
        var service = new FakeService();
        var root = new AppStore(service.Api, new(new PatientEffects(service.Effects, _ => { }) { Pause = TimeSpan.FromMilliseconds(1) }, new())) { FeedbackText = new string('长', 3000) };
        service.Effects.HeldFor = int.MaxValue;
        Assert.False(await root.SendFeedback());
        Assert.Empty(service.Effects.Opened);
        Assert.NotEmpty(root.FeedbackText);
        service.Effects.HeldFor = 0;
        Assert.True(await root.SendFeedback());
        Assert.Single(service.Effects.Opened);
        Assert.Empty(root.FeedbackText);
    });
}
