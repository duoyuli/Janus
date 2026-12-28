using Janus.Base;
using Janus.Design;
using Janus.State;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;

namespace Janus.Library;

/// <summary>推荐, last on a library tab, as the service lists it (`setup_view/recommended.rs`): community skills or MCP servers, each added in one click. A skill is imported from its repository; a
/// server that needs a key opens the MCP editor with all but the key filled in. What the library already has says so.</summary>
internal sealed partial class Recommended : View
{
    /// <summary>Rows shown before 「显示全部」.</summary>
    private const int First = 6;

    private readonly LibraryStore store;
    private readonly Looking looking;
    private readonly LibraryKind kind;
    private readonly KeyedPanel rows = new();
    private bool all;

    public Recommended(LibraryStore store, Looking looking, LibraryKind kind)
    {
        (this.store, this.looking, this.kind) = (store, looking, kind);
        Content = Parts.Block(L.Text("推荐"), rows);
        Watch(store, Draw, nameof(LibraryStore.Recommended), nameof(LibraryStore.Busy));
        Watch(looking, Draw);
    }

    private void Draw()
    {
        var list = store.Suggested(kind, looking.Query);
        Visibility = list.Count == 0 ? Visibility.Collapsed : Visibility.Visible;
        var searching = looking.Query.Length > 0;
        List<Keyed> shown = [.. list.Take(all || searching ? list.Count : First).Select(r => new Keyed(r["id"].Str, (r, store.Busy.Contains(r["id"].Str)), () => Row(r)))];
        if (!searching && list.Count > First)
            shown.Add(new("all", (all, list.Count), () =>
            {
                var more = Parts.Link(all ? L.Text("收起") : L.Text($"显示全部 {list.Count} 个"), () =>
                {
                    all = !all;
                    Draw();
                });
                more.Margin = new(-4, 10, 0, 0);
                return more;
            }));
        rows.Show(shown);
    }

    private Border Row(Json r)
    {
        var (id, title) = (r["id"].Str, r["title"].Str);
        var name = new Flow { Children = { Parts.Text(title) } };
        foreach (var tag in r["tags"].Strings) name.Children.Add(Parts.Tag(tag));
        var words = Parts.Column(1, name, Parts.Text(r["blurb"].Str, Face.Note, Theme.Faint, wrap: true));
        if (r["byline"].Truthy) ToolTipService.SetToolTip(words, r["byline"].Str);
        FrameworkElement end = store.Busy.Contains(id) ? Parts.Reading(L.Text("正在添加…")) : r["have"].Truthy ? Parts.Text(L.Text("已添加"), Face.Note, Theme.Faint)
            : Parts.Named(Parts.Plain(L.Text("添加"), () => _ = store.AddRecommended(kind, id)), L.Text($"添加 {title}"));
        end.VerticalAlignment = VerticalAlignment.Center;
        return Parts.Lined(Parts.Row(20, 0, words, end));
    }
}
