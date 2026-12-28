using Janus.Base;
using Janus.Design;
using Janus.Session;
using Janus.State;
using Janus.Wire;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;

namespace Janus.Runs;

/// <summary>Someone on the task in the panel: who they are, how they stand, their session across everything they did here, and what they were given. The lead's session is the
/// conversation beside it.</summary>
public sealed partial class MemberPane : View
{
    private readonly RecordModel run;
    private readonly SidePanel panel;
    private readonly string id;
    private readonly KeyedPanel head = new() { Spacing = 10, Padding = new(16, 14, 16, 10) }, list = new();
    private readonly Border shows = new();
    private readonly ScrollViewer read;
    private readonly ConversationView? session;
    private bool work;

    public MemberPane(RecordModel run, SidePanel panel, AppServices services, SideWindows windows, string id)
    {
        (this.run, this.panel, this.id) = (run, panel, id);
        var target = new PanelTab.Member(id).Session;
        if (target is not null) session = new(run, run.Talk(target), services, windows);
        work = target is null;
        read = PanelTabs.Scroll(list);
        var page = new Grid { RowDefinitions = { new() { Height = GridLength.Auto }, new() }, Children = { head, shows } };
        Grid.SetRow(shows, 1);
        Content = page;
        Watch(run, Draw, nameof(RecordModel.View));
    }

    private void Draw()
    {
        var team = TeamView.Of(run.View);
        var line = team.Line(id);
        var given = team.Subtasks.Where(t => t.Member == id).ToList();
        var duty = run.Members.FirstOrDefault(m => m.Id == id)?.Duty ?? "";
        head.Show([
            new("who", (run.Who(id), line?.Setup, line?.Version, line?.Pill, line?.Left), () => Bits.Who(run, id, line, line is null ? null : Bits.Standing(line.Pill.Text, line.Pill.Tone),
                session is null ? Bits.Tag(L.Text("负责人")) : null, line?.Left == true ? Bits.Tag(L.Text("已离开")) : null)),
            .. duty.Length > 0 ? [new Keyed("duty", duty, () => Bits.Read(duty))] : Array.Empty<Keyed>(),
            .. session is null ? Array.Empty<Keyed>() : [new Keyed("part", given.Count, () => new Segmented<bool>(L.Text("看这个人的什么"), [(false, L.Text("会话")), (true, L.Text($"子任务 {given.Count}"))], work, w =>
            {
                work = w;
                Draw();
            }))],
        ]);
        if (!work)
        {
            Parts.Put(shows, session);
            return;
        }
        list.Show([
            .. line is { Doing.Length: > 0 } ? [new Keyed("doing", line.Doing, () => new Border { Child = Bits.Quiet(line.Doing), Padding = new(0, 0, 0, 8) })] : Array.Empty<Keyed>(),
            .. given.Count == 0 ? [new Keyed("none", null, () => Bits.Quiet(session is null ? L.Text("负责人管规划和协调，和它的对话在左边。") : L.Text("还没有分配子任务。")))] : Array.Empty<Keyed>(),
            .. given.Select(t => new Keyed(t.Id, SubtaskLine.Drawn(run, t.Id), () => SubtaskLine.Of(run, t.Id))),
        ]);
        Parts.Put(shows, read);
    }
}
