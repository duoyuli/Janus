using Janus.Base;
using Janus.Design;
using Janus.People;
using Janus.State;
using Janus.Wire;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;

namespace Janus.Employees;

/// <summary>The teams kept to be used again, in any project: who is in each, which projects' work goes to it by default, and what keeps it from working. A click changes one; its menu does the
/// rest.</summary>
internal sealed partial class PresetList : View
{
    private readonly AppStore root;
    private readonly KeyedPanel rows = new();

    public PresetList(AppStore root)
    {
        this.root = root;
        Content = Parts.Column(4, Parts.Intro(L.Text("一组配好的人，哪个项目都能用。文件夹、记忆和值班跟着项目走，不在这里。")), rows);
        Watch(root, Draw, nameof(AppStore.Setup));
    }

    private void Draw() => rows.Show(root.Presets.Count == 0 ? [new("none", null, () => Parts.Empty(L.Text("还没有团队预设。常用的一组人存下来，以后一点就能用。")))]
        : root.Presets.Select(p => new Keyed(p.Id, (p.Json, root.People(new Who.Preset(p.Id)), root.StartsWork is null), () => Row(p))));

    private Border Row(Preset p)
    {
        var words = Parts.Column(1, Parts.Text(p.Name, Face.Strong), Parts.Text(p.Line, Face.Note, Theme.Dim));
        words.VerticalAlignment = VerticalAlignment.Center;
        var line = Parts.Row(12, 1, new Avatars(root, root.People(new Who.Preset(p.Id)), 26, 4) { Width = 148 }, words);
        line.Padding = new(0, 12, 6, 12);
        var open = Parts.Bare(line, p.Name, () => root.Show(PresetSheet.Of(p)));
        open.HorizontalAlignment = HorizontalAlignment.Stretch;

        TextBlock? used = null;
        if (p.UsedBy.Count > 0)
        {
            used = Parts.Text(L.Text($"{string.Join(L.Text("、"), p.UsedBy)} 默认用它"), Face.Note, Theme.Faint, wrap: true);
            (used.MaxWidth, used.MaxLines, used.TextTrimming) = (170, 2, TextTrimming.CharacterEllipsis);
        }
        var start = root.StartsWork is { } starts ? Parts.Plain(L.Text("用它开始"), () => starts.Prepare(new Who.Preset(p.Id), null)) : null;
        var row = Menus.Row(Parts.Row(12, 0, open, used, start), L.Text($"{p.Name} 的更多操作"), () => Menu(p));

        var problems = Parts.Column(4);
        problems.Margin = new(160, 0, 0, p.Problems.Count > 0 ? 12 : 0);
        foreach (var fix in p.Problems)
        {
            Button? go = fix.Action is { } action && Enum.TryParse<SettingsTab>(fix.Tab, ignoreCase: true, out var tab) ? Parts.Link(action, () => root.OpenSettings(tab)) : null;
            var said = new Flow { Children = { Parts.Text(fix.Text, Face.Note, Theme.You, wrap: true) } };
            if (go is not null) said.Children.Add(go);
            problems.Children.Add(said);
        }
        return new() { Child = Parts.Column(0, row, problems), BorderBrush = Theme.Line, BorderThickness = new(0, 0, 0, 1) };
    }

    private IEnumerable<MenuFlyoutItemBase> Menu(Preset p)
    {
        yield return Menus.Item(L.Text("修改…"), () => root.Show(PresetSheet.Of(p)));
        if (root.StartsWork is { } starts) yield return Menus.Item(L.Text("用它开始"), () => starts.Prepare(new Who.Preset(p.Id), null));
        yield return new MenuFlyoutSeparator();
        yield return Menus.Item(L.Text("删除…"), () => _ = root.RemovePreset(p.Id), destroys: true);
    }
}
