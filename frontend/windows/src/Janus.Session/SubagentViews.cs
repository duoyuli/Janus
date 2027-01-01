using Janus.Base;
using Janus.Design;
using Janus.State;
using Janus.Wire;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;

namespace Janus.Session;

/// <summary>An agent that the agent handed work to by itself, in one line where it was: what it works on and what it is at right now, how long, how it ended; a click from all it did.</summary>
public static class SubagentLine
{
    /// <summary>What it works on, and what it does now: as its newest frame has it, else as the view does.</summary>
    public static string Words(Conversation talk, Line.Subagent one)
    {
        var now = one.State != Line.Subagent.States.Running ? "" : talk.Preview?.Subagents[one.Id]["doing"].Str is { Length: > 0 } live ? live : one.Doing;
        return string.Join(" · ", new[] { one.Name, one.AtWork ? now : one.Said }.Where(s => s.Length > 0));
    }

    /// <param name="open">Null where there is nothing to open.</param>
    public static FrameworkElement Of(Conversation talk, Line.Subagent one, Action? open)
    {
        // No event comes of what it does: the words follow its frames by the clock, as those of the running turn do.
        var words = one.State == Line.Subagent.States.Running ? Shimmer.Over(Parts.Ticking(() => Words(talk, one), Face.Note, Theme.Dim)) : Parts.Text(Words(talk, one), Face.Note, Theme.Dim);
        var badge = one.Badge is not { } said ? null : Parts.Text(said.Text, Face.Note, one.State == Line.Subagent.States.Asking || said.Tone == Tone.Red ? Theme.You : Theme.Faint);
        var time = one.AtWork && one.Start > 0 ? Parts.Ticking(() => Format.Dur(Math.Max(0, Format.NowMs() - one.Start)), Face.Note, Theme.Faint)
            : one.Took.Length > 0 ? Parts.Text(one.Took, Face.Note, Theme.Faint) : null;
        var line = Parts.Row(8, 1, Parts.Text(one.Label, Face.NoteStrong, Theme.Dim), words, badge, time, open is null ? null : Parts.Text(L.Text("打开"), Face.Note, Theme.Dim));
        line.Padding = new(15, 2, 4, 2);
        ToolTipService.SetToolTip(line, string.Join('\n', new[] { one.Name, one.Said }.Where(s => s.Length > 0)));
        return open is null ? line : Parts.Bare(line, L.Text($"打开「{one.Name}」"), open);
    }
}

/// <summary>All a subagent did, as any conversation reads, with nothing to say to it; why it cannot be read, while that is so.</summary>
internal sealed partial class SubagentPane : View
{
    private readonly RecordModel did;
    private readonly Border shows = new();
    private readonly Transcript talk;

    public SubagentPane(RecordModel did, AppServices services, SideWindows windows)
    {
        this.did = did;
        talk = new(did, did.Lead, services.Effects, windows);
        Content = shows;
        Watch(did, Draw, nameof(RecordModel.Loaded), nameof(RecordModel.Failure));
    }

    private void Draw()
    {
        if (did.Loaded || did.Failure is not { } failure)
        {
            Parts.Put(shows, did.Loaded ? talk : null);
            return;
        }
        var said = ProblemView.Note(failure, did.Root, did.Reread);
        (said.MaxWidth, said.VerticalAlignment, said.HorizontalAlignment) = (480, VerticalAlignment.Center, HorizontalAlignment.Center);
        shows.Child = said;
    }
}
