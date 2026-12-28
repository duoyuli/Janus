using Janus.Base;
using Janus.Design;
using Janus.State;
using Janus.Wire;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;

namespace Janus.Steward;

/// <summary>信息源: what the steward reads, in the server's parts, each headed by how often it is looked at; a way to read them all now, and to add one.</summary>
internal sealed partial class StewardSources : View
{
    private readonly StewardStore store;
    private readonly KeyedPanel rows = new();

    public StewardSources(StewardStore store)
    {
        this.store = store;
        Content = rows;
        Watch(store, Draw, nameof(StewardStore.Read));
    }

    private void Draw()
    {
        if (store.View is { } view) rows.Show(Rows(view));
    }

    private IEnumerable<Keyed> Rows(StewardView view)
    {
        var any = view.Sources.Count > 0;
        yield return new("head", (view.Look, any), () =>
        {
            Button? look = null;
            if (any)
            {
                look = Parts.Plain(view.Look.Label, () => _ = StewardParts.Once(look!, store.Collect));
                (look.IsEnabled, look.VerticalAlignment) = (!view.Look.Busy, VerticalAlignment.Top);
                ToolTipService.SetToolTip(look, L.Text("马上从每个信息源收一遍新内容。账号和「也收」的 MCP 服务器会调用模型，要等一会儿。"));
            }
            return Parts.Row(12, 0, Parts.Text(L.Text("它只读，不改这些地方的内容；你允许的文件夹，它会提方案帮你收拾。"), color: Theme.Dim, wrap: true), look);
        });
        foreach (var part in view.Parts.Where(p => p.Sources.Count > 0))
        {
            yield return new("part " + part.Title, part.How, () =>
            {
                var title = Lines.Title(part.Title);
                title.Margin = new(0, 20, 0, 0);
                var how = Parts.Text(part.How, Face.Note, Theme.Faint, wrap: true);
                how.Margin = new(0, 0, 0, 6);
                return Parts.Column(0, title, how);
            });
            // A row is its source, whatever its line says: collecting writes the line anew, which must not take the row from under the person's hand.
            foreach (var id in part.Sources) yield return new("source " + id, null, () => new SourceRow(store, id));
        }
        yield return new("add", any, () =>
        {
            var add = any ? Parts.Plain(L.Text("加一个信息源"), () => { }) : Parts.Primary(L.Text("加一个信息源"), () => { });
            (add.HorizontalAlignment, add.Margin) = (HorizontalAlignment.Left, new(0, 16, 0, 0));
            return Popover.Under(add, 320, Addable);
        });
    }

    /// <summary>What can be added, in the same parts; what there is one of, and is there, takes no click.</summary>
    private StackPanel Addable(Action close)
    {
        var list = Parts.Column(0);
        foreach (var part in store.View?.Parts ?? [])
        {
            list.Children.Add(PickList.Section(part.Title));
            foreach (var item in part.Items)
                list.Children.Add(PickList.Row(item.Name, item.Detail, item.Added, !item.Added, Mark(item.Kind, item.Preset, 18), () =>
                {
                    close();
                    _ = store.Add(item);
                }));
        }
        return list;
    }

    /// <summary>What a source is drawn with: a line icon for what is on this computer, the service's own mark for an account, all in the text's color, since color belongs to people.</summary>
    public static FrameworkElement Mark(SourceKind kind, string preset, double size)
    {
        if (kind == SourceKind.Connector && AgentMarks.Shapes(preset).Count > 0) return new AgentLogo(preset, size) { VerticalAlignment = VerticalAlignment.Top };
        var icon = Parts.Symbol(kind switch { SourceKind.Folder => Icon.Folder, SourceKind.Sessions => Icon.Terminal, _ => Icon.Link }, size - 2, Theme.Dim);
        (icon.Width, icon.VerticalAlignment) = (size, VerticalAlignment.Top);
        return icon;
    }
}
