using Janus.Base;
using Janus.Design;
using Janus.People;
using Janus.State;
using Janus.Wire;
using Microsoft.UI.Xaml.Controls;

namespace Janus.Steward;

/// <summary>A routine changed by the person: its name, when it is done, what it looks at and what it writes. It holds at once.</summary>
public sealed partial class RoutineForm : SheetFrame
{
    private static readonly Many<ScheduleDraft.Often> Often = [.. Enum.GetValues<ScheduleDraft.Often>().Where(o => o != ScheduleDraft.Often.Called)];

    private readonly StewardStore store;
    private readonly RoutineEdit edit;
    private readonly ScheduleFields schedule;
    private readonly KeyedPanel when = new() { Spacing = 8 };

    public RoutineForm(StewardStore store, RoutineEdit edit) : base(store.Root, L.Text($"修改「{edit.Now.Name}」"), L.Text("保存"), edit.Save, store.View?.Routines.Note ?? "", width: 620)
    {
        (this.store, this.edit) = (store, edit);
        var now = edit.Now;
        schedule = new(store.Root, now.When, Often, store.View?.Routines.Minutes ?? ScheduleDraft.MinuteChoices, () =>
        {
            edit.Now = edit.Now with { When = schedule!.Now };
            // The server may have said when it comes round, with nothing changed.
            Draw();
        });
        Form = Parts.Column(18,
            Parts.FormField(L.Text("名字"), new TextField(L.Text("名字"), now.Name, t => edit.Now = edit.Now with { Name = t }, L.Text("比如：周报"))),
            when,
            Parts.FormField(L.Text("看什么"), new TextField(L.Text("看什么"), now.Look, t => edit.Now = edit.Now with { Look = t }, lines: 76)),
            Parts.FormField(L.Text("写成"), new TextField(L.Text("写成"), now.Deliver, t => edit.Now = edit.Now with { Deliver = t }, lines: 76)));
        Watch(edit, Draw);
        Watch(store, Draw, nameof(StewardStore.Zone));
        _ = store.LoadZone();
    }

    private void Draw()
    {
        var (now, clock) = (edit.Now, edit.Now.Trigger == RoutineTrigger.Schedule);
        when.Show([
            new("trigger", null, () => Parts.FormField(L.Text("什么时候"), new Segmented<RoutineTrigger>(L.Text("什么时候"),
                [(RoutineTrigger.Schedule, L.Text("按时间")), (RoutineTrigger.Items, L.Text("收进新内容时"))], now.Trigger, t => edit.Now = edit.Now with { Trigger = t }))),
            clock ? new("schedule", null, () => schedule) : new("items", null, Items),
            new("hint", (clock, store.Zone, now.SourcesHint), () => Parts.Text(clock ? L.Text($"按 {store.Zone} 的时间，在设置 › 通用里改。电脑睡着错过的，醒来补一次。") : now.SourcesHint, Face.Fine, Theme.Dim, wrap: true)),
        ]);
        (Blocked, Dirty) = (now.Missing ?? (clock ? schedule.Blocked : null), edit.Dirty);
    }

    private StackPanel Items()
    {
        var sources = new Flow { Across = 14 };
        foreach (var (id, label) in store.View?.Routines.Sources ?? [])
            sources.Children.Add(Parts.Line(7, StewardParts.Box(label, edit.Now.Sources.Contains(id), on => edit.Now = edit.Now.With(id, on)), Parts.Text(label)));
        return Parts.Column(8, sources, new TextField(L.Text("关键词"), edit.Now.Words, t => edit.Now = edit.Now with { Words = t }, L.Text("关键词，用逗号分开；有任何一个就算")));
    }
}
