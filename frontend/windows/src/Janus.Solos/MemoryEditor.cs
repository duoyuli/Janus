using Janus.Base;
using Janus.Design;
using Janus.State;
using Janus.Wire;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;

namespace Janus.Solos;

/// <summary>One memory, to read and change: its kind, its title, the line a search shows and the memory itself; who wrote it last and where, and its earlier versions. Deleting it, or adding it
/// to the shared context, which everyone working in the project then follows as the person's own.</summary>
public sealed partial class MemoryEditor : SheetFrame
{
    private sealed class Held(MemoryDraft draft)
    {
        public MemoryDraft Was { get; } = draft;
        public MemoryDraft Now { get; set; } = draft;
    }

    private readonly Held form;
    private readonly Button share;

    public MemoryEditor(AppStores stores, MemorySheet sheet) : this(stores, sheet.Memory, new Held(MemoryDraft.Of(sheet.Memory))) { }

    private MemoryEditor(AppStores stores, Memory memory, Held form) : base(stores.Root, L.Text("修改记忆"), L.Text("保存"),
        async () => { if (await stores.Memory.Save(memory, form.Now)) stores.Root.CloseSheet(); }, memory.Source, width: 640)
    {
        this.form = form;
        var now = form.Now;
        var kinds = stores.Memory.Of(memory.Project)?.Kinds ?? [];
        var facts = Parts.Column(3);
        foreach (var fact in memory.Facts.Append(L.Text("做事的人读到它会先核对再用。要每次都照做的，加进共享资料。"))) facts.Children.Add(Parts.Text(fact, Face.Note, Theme.Faint, wrap: true));
        Form = Parts.Column(18,
            kinds.Count == 0 ? null : Parts.FormField(L.Text("类型"), new Segmented<string>(L.Text("类型"), kinds, now.Kind, kind => Put(d => d with { Kind = kind }))),
            Parts.FormField(L.Text("标题"), new TextField(L.Text("标题"), now.Title, text => Put(d => d with { Title = text }))),
            Parts.FormField(L.Text("一句话摘要"), new TextField(L.Text("一句话摘要"), now.Hook, text => Put(d => d with { Hook = text })), L.Text("查到这条时，先看到的是这一行。")),
            Parts.FormField(L.Text("正文"), new TextField(L.Text("正文"), now.Body, text => Put(d => d with { Body = text }), lines: 130)), facts);
        Remove(L.Text("删除…"), async () => { if (await stores.Memory.Delete(memory)) stores.Root.CloseSheet(); });
        Also(Popover.Under(Parts.Plain(L.Text("历史版本…"), () => { }), 420, close => new MemoryHistory(stores, memory, () =>
        {
            // What the form holds is the text before.
            close();
            stores.Root.CloseSheet();
        })));
        share = Parts.Plain(L.Text("加进共享资料…"), () => _ = Do(() => stores.Memory.AddToSharedContext(memory, form.Now)));
        ToolTipService.SetToolTip(share, L.Text("作为一行加进共享资料，保存后每个人做事都按它来"));
        Also(share);
        Put(d => d);
    }

    private void Put(Func<MemoryDraft, MemoryDraft> change)
    {
        form.Now = change(form.Now);
        Dirty = form.Now != form.Was;
        share.IsEnabled = form.Now.Missing is null;
        Blocked = form.Now.Missing ?? (Dirty ? null : L.Text("还没有改动"));
    }
}

/// <summary>The earlier versions of a memory, newest first: each with what ended it, and a button that puts it back.</summary>
internal sealed partial class MemoryHistory : UserControl
{
    private readonly AppStores stores;
    private readonly Memory memory;
    private readonly Action restored;

    public MemoryHistory(AppStores stores, Memory memory, Action restored)
    {
        (this.stores, this.memory, this.restored) = (stores, memory, restored);
        IsTabStop = false;
        Show(new Loadable<List<Memory>>.Loading());
        _ = Load();
    }

    private async Task Load() => Show(await stores.Memory.History(memory));

    private void Show(Loadable<List<Memory>> read) => Content = new Border
    {
        Padding = new(8), Child = Parts.Column(6, Parts.Heading(Parts.Text(L.Text("历史版本"), Face.Section)), Parts.Loaded(read, stores.Root, Load, Versions)),
    };

    private UIElement Versions(List<Memory> versions)
    {
        if (versions.Count == 0) return Parts.Empty(L.Text("这条记忆还没有改过。"));
        var all = Parts.Column(0);
        foreach (var version in versions)
        {
            var body = Parts.Text(version.Body, Face.Note, Theme.Dim, wrap: true);
            (body.MaxLines, body.TextTrimming) = (6, TextTrimming.CharacterEllipsis);
            var back = Parts.Link(L.Text("恢复"), async () => { if (await stores.Memory.Restore(memory, version)) restored(); });
            ToolTipService.SetToolTip(back, L.Text("恢复这一版"));
            AutomationProperties.SetHelpText(back, version.Title);
            all.Children.Add(Lines.Line(null, Parts.Column(3, Parts.Text(version.Title, wrap: true), body, Parts.Text(version.Version.Ended, Face.Note, Theme.Faint, wrap: true),
                Parts.Text(version.Source, Face.Note, Theme.Faint, wrap: true)), back));
        }
        return all;
    }
}
