using Janus.Base;
using Janus.State;
using Janus.Wire;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Media;

namespace Janus.Driver;

/// <summary>
/// The inbox and the projects:
///
///     inbox-act &lt;entry key&gt;:&lt;n&gt; (its nth answer) | snooze &lt;entry key&gt; (its 「1 小时后」) | wake &lt;entry key&gt; | ignore &lt;entry key&gt;
///     project &lt;id&gt; (its settings) | shared-context &lt;id&gt; [text] | delete-project &lt;id&gt; | rename &lt;record&gt; (its field in the sidebar)
///     loop &lt;id&gt; (its project's page, on it) | loop-new &lt;project&gt; | loop-edit &lt;id&gt;
///     memory &lt;id&gt; (its form) | memory-filter all|attention|&lt;kind&gt; [words] | consolidate &lt;project&gt;
///     menu &lt;name&gt; (what a right click on it opens)
/// </summary>
public sealed partial class Snapshots
{
    /// <summary>Run one of them; whether it was one.</summary>
    private async Task<bool> Overview(AppStores stores, string name, string arg)
    {
        var (root, inbox) = (stores.Root, stores.Root.Inbox);
        switch (name)
        {
            case "inbox-act":
                var at = arg.LastIndexOf(':');
                var entry = inbox.View.Pending.First(e => e.Key == arg[..at]);
                await inbox.Act(entry, entry.Actions[int.Parse(arg[(at + 1)..], System.Globalization.CultureInfo.InvariantCulture)]);
                return true;
            case "snooze": await inbox.Snooze(arg, DateTimeOffset.Now.AddHours(1)); return true;
            case "wake": await inbox.Wake(arg); return true;
            case "ignore": await inbox.Ignore(arg); return true;
            case "project": root.Show(new ProjectSheet(root.Project(arg)!)); return true;
            case "shared-context":
                var (id, text) = Cut(arg, ' ');
                if (text.Length == 0) await root.EditSharedContext(id);
                else root.Show(new SharedContextSheet(id, text.Replace("\\n", "\n", StringComparison.Ordinal)));
                return true;
            case "delete-project": await root.Delete(root.Project(arg)!); return true;
            case "rename": root.Renaming = (arg, AppStore.ListPlace.Sidebar); return true;
            case "loop": stores.Loops.Open(stores.Loops.All.First(l => l.Id == arg)); return true;
            case "loop-new": root.Show(new LoopSheet(arg)); return true;
            case "loop-edit":
                var loop = stores.Loops.All.First(l => l.Id == arg);
                root.Show(new LoopSheet(loop.Project, loop));
                return true;
            case "memory": root.Show(new MemorySheet(Remembered(stores)!.All.First(m => m.Id == arg))); return true;
            case "memory-filter":
                var (part, words) = Cut(arg, ' ');
                stores.Memory.Filter = new(part switch { "all" => MemoryFilter.Part.All, "attention" => MemoryFilter.Part.ToCheck, _ => new(part) }, words);
                return true;
            case "consolidate": await stores.Memory.Consolidate(arg); return true;
            case "menu": await Menu(arg); return true;
            default: return false;
        }
    }

    private async Task Menu(string of)
    {
        DependencyObject? on = Buttons.Everything(window).FirstOrDefault(e => e is UIElement && AutomationProperties.GetName(e) == of);
        while (on is not null and not FrameworkElement { ContextFlyout: not null }) on = VisualTreeHelper.GetParent(on);
        if (on is not FrameworkElement { ContextFlyout: { } menu } element) throw new InvalidOperationException($"no menu on 「{of}」");
        // By the mouse, as a person asks for it, and open before what comes next.
        var open = new TaskCompletionSource();
        void Opened(object? sender, object e) => open.TrySetResult();
        menu.Opened += Opened;
        await Hand.RightClick(window, element);
        var opened = await Task.WhenAny(open.Task, Task.Delay(2000)) == open.Task;
        menu.Opened -= Opened;
        if (!opened) throw new InvalidOperationException($"the menu on 「{of}」 did not open");
    }

    private static Json Entries(IEnumerable<InboxEntry> entries) => Json.List(entries.Select(e => Json.Of(("key", e.Key), ("run", e.Record), ("title", e.Title), ("runTitle", e.RecordTitle),
        ("project", e.ProjectName), ("text", e.Text), ("sub", e.Sub), ("canWait", e.CanWait), ("actions", Strings(e.Actions.Select(a => a.Label))))));

    /// <summary>What is remembered of the project whose memory shows.</summary>
    private static ProjectMemory? Remembered(AppStores stores) => stores.Root.Screen is Screen.Memory(var id) ? stores.Memory.Of(id) : null;

    private static Json Memory(AppStores stores) => Remembered(stores) is not { } m ? Json.Null : Json.Of(
        ("memories", Json.List(m.All.Select(x => Json.Of(("id", x.Id), ("title", x.Title), ("hook", x.Hook), ("kind", x.Kind), ("source", x.Source), ("facts", Strings(x.Facts)), ("attention", x.Attention ?? ""))))),
        ("listed", Strings(stores.Memory.Filter.Listed(m).Select(x => x.Id))), ("takenOut", Strings(m.TakenOut.Select(x => x.Id))), ("running", m.Running), ("last", m.Last?.Solo), ("canStart", m.CanStart));

    private static Json Loops(AppStores stores) =>
        Json.List(stores.Loops.All.Select(l => Json.Of(("id", l.Id), ("project", l.Project), ("title", l.Title), ("label", l.Pill.Text), ("when", l.When), ("to", l.Gives), ("asked", l.Asked))));
}
