using Janus.Base;
using Janus.Design;
using Janus.Platform;
using Janus.State;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;

namespace Janus.Settings;

/// <summary>What a version changed: new things, improvements and fixes apart, each change by its first sentence with the rest under it. With a newer version out it opens on
/// that one, and the one running is a click away.</summary>
public sealed partial class WhatsNewView : SheetFrame
{
    private readonly AppStore root;
    private readonly Button? page;
    private VersionNotes shown;

    public WhatsNewView(AppStore root, WhatsNewSheet sheet) : base(root, "", L.Text("关闭"), () =>
    {
        root.CloseSheet();
        return Task.CompletedTask;
    }, width: 640)
    {
        (this.root, shown) = (root, sheet.Versions[0]);
        if (sheet.Versions.Count > 1)
            Trail = new Segmented<int>(L.Text("看哪一版"), [(0, L.Text("新版本")), (1, L.Text("现在这一版"))], 0, picked => Turn(sheet.Versions[picked]));
        if (sheet.Versions.Any(v => v.Page is not null)) Also(page = Parts.Link(L.Text("在 GitHub 上看"), () => { if (shown.Page is { } at) root.Services.Effects.Open(at); }));
        OnlyReads();
        Turn(shown);
    }

    private void Turn(VersionNotes version)
    {
        shown = version;
        Title = L.Text($"{Versions.Label(version.Version)} 更新了什么");
        if (page is not null) page.Visibility = version.Page is null ? Visibility.Collapsed : Visibility.Visible;
        var changes = Changes(ReleaseNotes.Grouped(ReleaseNotes.Text(version.Notes, L.ServerLanguage == "en")));
        Form = changes;
        // Each version opens at its top.
        changes.Loaded += (_, _) => changes.StartBringIntoView(new() { VerticalAlignmentRatio = 0, AnimationDesired = false });
    }

    private StackPanel Changes((string Text, Many<ChangeGroup> Groups) read)
    {
        var column = Parts.Column(28);
        if (read.Text.Length == 0 && read.Groups.Count == 0) column.Children.Add(Parts.Text(L.Text("这个版本没写更新内容。"), color: Theme.Faint));
        if (read.Text.Length > 0) column.Children.Add(Markdown(read.Text));
        foreach (var group in read.Groups)
        {
            var part = Parts.Column(12, Parts.Line(7, Parts.Heading(Parts.Text(group.Title, Face.Section)), Parts.Text($"{group.Changes.Count}", Face.Note, Theme.Faint)));
            foreach (var change in group.Changes)
            {
                var dot = Parts.Text("•", color: Theme.Faint);
                (dot.VerticalAlignment, dot.LineHeight) = (VerticalAlignment.Top, Reading.LineHeight);
                part.Children.Add(Parts.Row(8, 1, dot, Parts.Column(3, Markdown(change.Title), change.Detail.Length == 0 ? null : Markdown(change.Detail, Theme.Dim))));
            }
            column.Children.Add(part);
        }
        return column;
    }

    private MarkdownView Markdown(string text, Microsoft.UI.Xaml.Media.Brush? ink = null)
    {
        var view = new MarkdownView(root.Services.Effects, ink);
        view.Show(text);
        return view;
    }
}
