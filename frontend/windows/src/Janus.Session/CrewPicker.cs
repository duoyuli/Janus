using Janus.Base;
using Janus.Design;
using Janus.People;
using Janus.State;
using Janus.Wire;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;

namespace Janus.Session;

/// <summary>Bringing others into a chat, or changing who is on a task: the team as it is, to add to and take from, or one of the presets.</summary>
public sealed partial class CrewPicker : View
{
    private readonly RecordModel run;
    /// <summary>Who is on it now.</summary>
    private readonly Crew now;
    private readonly CrewDraft draft;
    private readonly Button go;
    private bool sending;

    public CrewPicker(RecordModel run, Action close)
    {
        (this.run, now) = (run, run.CrewNow ?? Crew.Empty);
        var (root, chat) = (run.Root, run.View.Chat);
        // The lead of a task under way stays: the server refuses another.
        var leadStays = !chat && run.People.Count > 0;
        draft = new(root, root.Settled(now), leadStays: leadStays);
        go = Parts.Primary(chat ? L.Text("开始一起做") : L.Text("就这样改"), async () =>
        {
            sending = true;
            Draw();
            if (await run.Bring(draft.Crew)) close();
            sending = false;
            Draw();
        });
        var presets = new Flow { Down = 8 };
        presets.Children.Add(Parts.Text(L.Text("或直接用"), Face.Note, Theme.Faint));
        foreach (var preset in root.Presets)
        {
            var use = Parts.Plain(preset.Name, () => Use(preset));
            ToolTipService.SetToolTip(use, preset.Line);
            presets.Children.Add(use);
        }
        var foot = Parts.Line(8, Parts.Plain(L.Text("取消"), close), go);
        foot.HorizontalAlignment = HorizontalAlignment.Right;
        var page = Parts.Column(12,
            Parts.Column(2, Parts.Heading(Parts.Text(chat ? L.Text("拉人进来，接着做") : L.Text("加人或换人"), Face.Section)), Parts.Text(Line(), Face.Note, Theme.Dim, wrap: true)),
            new CrewRows(root, draft), AddPeople.Button(root, L.Text("加人"), draft), root.Presets.Count > 0 && !leadStays ? presets : null, foot);
        page.Padding = new(8);
        Content = page;
        Watch(draft, Draw);
    }

    private void Draw() => go.IsEnabled = !sending && draft.Crew.Sessions > 1 && draft.Crew.Lead is not null && !draft.Crew.Same(now);

    private string Line()
    {
        if (!run.View.Chat || now.Seats.Count == 0) return L.Text("前面的内容都保留。负责人会知道谁来了、谁走了；走的人做完的事都在。");
        var one = now.Seats[0].Who;
        var name = run.Root.Person(one).Name;
        return run.Root.CanLead(one) ? L.Text($"前面的对话都保留。{name} 已经了解情况，默认由它当负责人。") : L.Text($"前面的对话都保留。{name} 不能当负责人，要选一位能当的。");
    }

    /// <summary>The preset's team, with the one already in the chat kept, who leads it when they can.</summary>
    private void Use(Preset preset)
    {
        var team = preset.Crew;
        if (run.View.Chat && now.Seats.Count > 0 && now.Seats[0] is var one && !team.Has(one.Who))
            team = team with { Lead = run.Root.CanLead(one.Who) ? one.Who : team.Lead, Seats = [one, .. team.Seats] };
        else team = team with { Preset = preset.Id };
        draft.Take(team);
    }
}
