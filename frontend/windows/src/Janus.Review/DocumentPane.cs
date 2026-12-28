using Janus.Base;
using Janus.Design;
using Janus.Platform;
using Janus.State;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Windows.Graphics;

namespace Janus.Review;

/// <summary>Opens the documents of a record, each in a window of its own. Opened again, the window comes forward and reads the file again.</summary>
public sealed class Documents(AppStore root, SideWindows windows)
{
    /// <param name="from">What it was opened from: its window has the look of that one.</param>
    public void Open(DocSource source, string path, FrameworkElement from)
    {
        if (Shown(path) is { } there) _ = there.Document.Load();
        windows.Show("document", path, Path.GetFileName(path), from, new SizeInt32(880, 720), new SizeInt32(480, 360), () => new DocumentPane(this, new(root, source, path)));
    }

    /// <summary>Go where a link leads that an agent wrote in document <paramref name="doc"/>: only a document opens, any other file is shown in its folder.</summary>
    public void Follow(DocSource source, string doc, string target, FrameworkElement from)
    {
        switch (DocLink.Of(doc, target))
        {
            case DocLink.Doc(var path): Open(source, path, from); break;
            case DocLink.File(var path) when Path.Exists(path): root.Services.Effects.Reveal(path); break;
        }
    }

    public DocumentPane? Shown(string path) => windows.Page(path) is Panel { Children: [DocumentPane there] } ? there : null;
}

/// <summary>A file a record's agents wrote: Markdown as it reads, anything else as text.</summary>
public sealed partial class DocumentPane : View
{
    private readonly Documents all;
    private readonly Border body = new();
    private readonly MarkdownView reading;
    private readonly ScrollViewer page;

    public DocumentPane(Documents all, Document document)
    {
        (this.all, Document) = (all, document);
        reading = new(document.Root.Services.Effects, beside: new(Follow, Picture)) { MaxWidth = 816, Margin = new(32, 24, 32, 24) };
        page = new() { Content = reading };
        var layout = new Grid { RowDefinitions = { new() { Height = GridLength.Auto }, new() } };
        var head = new Border { Child = Head(), BorderBrush = Theme.Line, BorderThickness = new(0, 0, 0, 1), Padding = new(12, 8, 12, 8) };
        Grid.SetRow(body, 1);
        layout.Children.Add(head);
        layout.Children.Add(body);
        Content = layout;
        Watch(document, Draw);
        _ = document.Load();
    }

    public Document Document { get; }

    private Grid Head()
    {
        var where = FileLine.Where(Format.Tilde(Document.Path));
        ToolTipService.SetToolTip(where, Document.Path);
        FrameworkElement? ways = null;
        if (Document.Markdown)
        {
            ways = new Segmented<bool>(L.Text("显示"), [(false, L.Text("预览")), (true, L.Text("源文本"))], Document.Raw, raw => Document.Raw = raw);
            ToolTipService.SetToolTip(ways, L.Text("在渲染后的文档和 Markdown 源文本之间切换"));
        }
        var again = Parts.Symbol(Icon.Again, L.Text("重新读取"), () => _ = Document.Load());
        ToolTipService.SetToolTip(again, L.Text("重新读取文件（Agent 可能还在修改它）"));
        var effects = Document.Root.Services.Effects;
        var contents = new MenuFlyoutItem { Text = L.Text("复制内容") };
        contents.Click += (_, _) => effects.Copy(Document.Text.Value ?? "");
        var path = new MenuFlyoutItem { Text = L.Text("复制路径") };
        path.Click += (_, _) => effects.Copy(Document.Path);
        var reveal = new MenuFlyoutItem { Text = L.Text("在文件资源管理器中显示") };
        reveal.Click += (_, _) => effects.Reveal(Document.Path);
        var menu = new MenuFlyout { Items = { contents, path, new MenuFlyoutSeparator(), reveal } };
        if (OwnApp.Opens(Document.Path))
        {
            var open = new MenuFlyoutItem { Text = L.Text("用默认应用打开") };
            open.Click += (_, _) => effects.OpenFile(Document.Path);
            menu.Items.Add(open);
        }
        menu.Opening += (_, _) => contents.IsEnabled = Document.Text.Value is not null;
        var more = Parts.Symbol(Icon.More, L.Text("更多操作"), () => { });
        more.Flyout = menu;
        return Parts.Row(8, 0, where, ways, again, more);
    }

    private void Draw()
    {
        if (Document.Text.Value is not { } text)
        {
            body.Child = new Border { Child = Parts.Loaded(Document.Text, Document.Root, Document.Load, _ => reading), Padding = new(24), VerticalAlignment = VerticalAlignment.Top };
            return;
        }
        if (Document.Markdown && !Document.Raw)
        {
            reading.Show(text);
            body.Child = page;
            return;
        }
        var words = Parts.Text(text, Face.MonoText);
        (words.IsTextSelectionEnabled, words.TextTrimming, words.VerticalAlignment) = (true, TextTrimming.None, VerticalAlignment.Top);
        body.Child = new ScrollViewer { Content = new Sideways(words).View, Padding = new(12) };
    }

    /// <summary>Go where a link in it leads.</summary>
    public void Follow(string target)
    {
        if (DocLink.Of(Document.Path, target) is DocLink.Heading(var name)) reading.GoTo(name);
        else all.Follow(Document.Source with { By = Document.Path }, Document.Path, target, this);
    }

    private Task<byte[]?> Picture(string target) =>
        DocLink.Of(Document.Path, target) is DocLink.File(var path) ? Document.Source.Picture(Document.Path, path) : Task.FromResult<byte[]?>(null);
}
