using Janus.Base;
using Janus.Design;
using Janus.Platform;
using Janus.Wire;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;

namespace Janus.Runs;

/// <summary>Every step of a subtask, as the server words it. The newest are made first: a long subtask has hundreds.</summary>
internal static class TraceList
{
    public const int Batch = 60;

    public static StackPanel Of(Many<Trace> all, ISystemEffects effects, int most, Action<int> more, Action<int> audit)
    {
        var hidden = Math.Max(0, all.Count - most);
        return Parts.Column(8, [
            hidden > 0 ? Parts.Link(L.Text($"显示更早的 {Math.Min(Batch, hidden)} 条（还有 {hidden} 条）"), () => more(most + Batch)) : null,
            .. all.Skip(hidden).Select(t => Step(t, effects, audit)),
        ]);
    }

    private static Grid Step(Trace step, ISystemEffects effects, Action<int> audit)
    {
        var at = Parts.Bare(Parts.Text(Format.When(step.At, Format.NowMs()), Face.Fine, Theme.Faint), L.Text($"事件 {step.Seq}，在审计日志中查看"), () => audit(step.Seq));
        at.Padding = new(4, 0, 4, 0);
        Bits.Tip(at, L.Text("在审计日志中查看这条事件"));
        if (step.Try is { } start)
            return Bits.Tip(Parts.Row(8, 1, Parts.Text(start.Title, Face.Note), Parts.Text(start.Agent, Face.Note, Theme.Faint), at), $"{start.Session}\n{start.Place}");
        var mark = Parts.Symbol(Symbol(step.Mark), 11, step.Tone is Tone.Amber or Tone.Red ? Theme.You : Theme.Faint);
        (mark.Width, mark.VerticalAlignment, mark.Margin, at.VerticalAlignment) = (14, VerticalAlignment.Top, new(0, 3, 0, 0), VerticalAlignment.Top);
        return Parts.Row(8, 1, mark, Parts.Column(4, Bits.Read($"{step.Who}  {step.Text}"), step.Under switch
        {
            null => null,
            { Kind: Trace.Shows.Code } code => new CodeBox(effects, code.Text),
            { Kind: Trace.Shows.Call } call => Bits.Read(call.Text, Face.MonoText, Theme.Faint),
            var note => Bits.Read(note.Text, color: note.Tone == Tone.Red ? Theme.You : Theme.Faint),
        }), at);
    }

    /// <summary>The symbol for what the server calls <paramref name="mark"/> (`event_mark` in `backend/crates/janus-view/src/page.rs`).</summary>
    private static Icon Symbol(string mark) => mark switch
    {
        "stop" => Icon.Stop,
        "pause" or "interrupt" => Icon.Pause,
        "start" => Icon.Play,
        "fail" => Icon.Close,
        "blocked" => Icon.Blocked,
        "retry" or "reopen" => Icon.Again,
        "done" or "delivered" => Icon.Check,
        "output" => Icon.Files,
        "question" => Icon.Help,
        "warning" => Icon.Warning,
        "waiting" or "stall" => Icon.Clock,
        "write" => Icon.Write,
        "tool" => Icon.Tool,
        "hand" => Icon.Person,
        _ => Icon.ChevronRight,
    };
}
