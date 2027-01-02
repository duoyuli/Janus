using System.Collections.ObjectModel;
using Janus.Base;
using Janus.Design;
using Janus.State;
using Janus.Wire;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Input;
using Microsoft.UI.Xaml.Markup;
using Microsoft.UI.Xaml.Media;
using Microsoft.UI.Xaml.Media.Animation;
using Windows.System;
using Control = Microsoft.UI.Xaml.Controls.Control;

namespace Janus.Review;

/// <summary>One diff to read and comment on, with what is given over its files in the same scroll. Only the rows on screen are made, so a diff of any size scrolls.</summary>
public sealed partial class DiffPane : View
{
    private readonly Reviews reviews;
    private readonly DiffReview review;
    private readonly ObservableCollection<DiffRow> rows = [];
    private readonly ListView list;
    private readonly TextField search;
    private readonly TextBlock heading = Parts.Text("", Face.Note, Theme.Faint), hint = Parts.Text(L.Text("点一行写评论，写完一起发过去。"), Face.Note, Theme.Faint, wrap: true),
        sent = Parts.Text("", Face.Note, Theme.Dim, wrap: true), count = Parts.Text("", Face.Note, Theme.Dim);
    private readonly Border state = new(), bar;
    private readonly TextField summary;
    private readonly List<Button> sends = [];
    private readonly Action? inWindow;

    /// <param name="inWindow">Opens it in a window of its own, from a chat's first heading.</param>
    public DiffPane(Reviews reviews, DiffReview review, UIElement? top = null, Action? inWindow = null)
    {
        (this.reviews, this.review, this.inWindow) = (reviews, review, inWindow);
        search = new(L.Text("按路径搜索文件"), review.Query, text => _ = review.Search(text), L.Text("按路径搜索文件"));
        heading.Margin = new(0, 6, 0, 6);
        hint.Margin = sent.Margin = new(0, 12, 0, 0);
        var row = new Style(typeof(ListViewItem)) { BasedOn = (Style)Application.Current.Resources["DefaultListViewItemStyle"] };
        foreach (var (property, value) in new (DependencyProperty, object)[]
        {
            (PaddingProperty, new Thickness(0)), (MarginProperty, new Thickness(0)), (MinHeightProperty, 0.0), (MinWidthProperty, 0.0), (HorizontalContentAlignmentProperty, HorizontalAlignment.Stretch),
            (VerticalContentAlignmentProperty, VerticalAlignment.Stretch), (TemplateProperty, Place),
        }) row.Setters.Add(new Setter(property, value));
        list = new()
        {
            ItemsSource = rows, SelectionMode = ListViewSelectionMode.None, IsItemClickEnabled = true, Padding = new(16, 4, 16, 20), ItemContainerStyle = row,
            ItemContainerTransitions = [], Header = Parts.Column(0, top, search, heading, state), Footer = Parts.Column(0, hint, sent),
            // The row is made in code, once its place is on screen.
            ItemTemplate = (DataTemplate)XamlReader.Load("""<DataTemplate xmlns="http://schemas.microsoft.com/winfx/2006/xaml/presentation"><Border/></DataTemplate>"""),
            // Half a screen of rows is made beyond each end of what is in view. Left to itself the list makes two, which was half the work of opening a diff.
            ItemsPanel = (ItemsPanelTemplate)XamlReader.Load("""<ItemsPanelTemplate xmlns="http://schemas.microsoft.com/winfx/2006/xaml/presentation"><ItemsStackPanel CacheLength="1"/></ItemsPanelTemplate>"""),
        };
        Parts.Named(list, L.Text("改动"));
        list.ContainerContentChanging += (_, e) => Fill(e);
        list.ItemClick += (_, e) => Press((DiffRow)e.ClickedItem);
        list.ContextRequested += OnMenu;

        summary = new(L.Text("总体意见（可选）"), review.Summary, text => review.Summary = text, L.Text("总体意见（可选）"));
        bar = new() { Child = Parts.Column(8, summary, Bar()), Padding = new(16, 12, 16, 12), BorderBrush = Theme.Line, BorderThickness = new(0, 1, 0, 0) };
        var page = new Grid();
        page.RowDefinitions.Add(new());
        page.RowDefinitions.Add(new() { Height = GridLength.Auto });
        Grid.SetRow(bar, 1);
        page.Children.Add(list);
        page.Children.Add(bar);
        Content = page;

        Watch(review, () => rows.Follow(review.Rows), nameof(DiffReview.Rows));
        Watch(review, DrawEdges);
        Watch(reviews, DrawEdges);
        _ = review.Begin();
    }

    /// <summary>What is around the rows: the search, how the reading went, and what is to be sent.</summary>
    private void DrawEdges()
    {
        var files = review.List;
        var searchable = files?.Searchable(review.Query) ?? review.Query.Length > 0;
        search.Visibility = heading.Visibility = searchable ? Visibility.Visible : Visibility.Collapsed;
        heading.Text = files?.Heading(review.Query.Length > 0) ?? "";
        state.Child = review.Failure is { } problem ? ProblemView.Note(problem, reviews.Record.Root, review.Retry)
            : files is null ? new ProgressRing { Width = 20, Height = 20, Margin = new(0, 30, 0, 0) } : null;
        hint.Visibility = files is { Files.Count: > 0 } && reviews.Changes.Heard && review.Comments == 0 ? Visibility.Visible : Visibility.Collapsed;
        sent.Text = review.Sent ?? "";
        sent.Visibility = review.Sent is null ? Visibility.Collapsed : Visibility.Visible;
        bar.Visibility = review.Comments > 0 ? Visibility.Visible : Visibility.Collapsed;
        count.Text = L.Text($"{review.Comments} 条评论");
        summary.Show(review.Summary);
        summary.Takes = reviews.Changes.Heard;
        foreach (var send in sends) send.IsEnabled = reviews.Changes.Heard && !review.Sending;
    }

    private Flow Bar()
    {
        var line = new Flow();
        line.Children.Add(count);
        void Send(Button button, string? help)
        {
            ToolTipService.SetToolTip(button, help);
            sends.Add(button);
            line.Children.Add(button);
        }
        if (reviews.Changes.OfChat)
        {
            Send(Parts.Primary(L.Text($"发给{reviews.Record.Who(Reviews.Lead).Person.Name}"), () => _ = review.Send(Reviews.Lead)), null);
            return line;
        }
        // The whole run's diff has no one agent behind it: its review goes to the lead.
        if (reviews.Changes.Doer(review.Output) is { } member)
            Send(Parts.Plain(L.Text($"发给{reviews.Record.Who(member).Person.Name}"), () => _ = review.Send(member)), L.Text("直接发给做这个子任务的协作者：在线就插进这一轮，不在线就下次会话带给它"));
        Send(Parts.Primary(L.Text("一起发给负责人"), () => _ = review.Send(Reviews.Lead)), L.Text("负责人读完决定：让协作者修改、重做，或者自己处理"));
        return line;
    }

    // MARK: Rows

    /// <summary>The place of a row: of Windows' own template what a row shows that can be pressed but not picked. The rest of it looks up some fifty colors of check boxes
    /// and of what is picked, for each row. The rows are one block, so it has no corners.</summary>
    private static readonly ControlTemplate Place = (ControlTemplate)XamlReader.Load("""
        <ControlTemplate xmlns="http://schemas.microsoft.com/winfx/2006/xaml/presentation" TargetType="ListViewItem">
          <ListViewItemPresenter ContentTransitions="{TemplateBinding ContentTransitions}" Control.IsTemplateFocusTarget="True" FocusVisualMargin="{TemplateBinding FocusVisualMargin}"
            FocusVisualPrimaryBrush="{TemplateBinding FocusVisualPrimaryBrush}" FocusVisualPrimaryThickness="{TemplateBinding FocusVisualPrimaryThickness}"
            FocusVisualSecondaryBrush="{TemplateBinding FocusVisualSecondaryBrush}" FocusVisualSecondaryThickness="{TemplateBinding FocusVisualSecondaryThickness}"
            PointerOverBackground="{ThemeResource ListViewItemBackgroundPointerOver}" PressedBackground="{ThemeResource ListViewItemBackgroundPressed}"
            HorizontalContentAlignment="{TemplateBinding HorizontalContentAlignment}" VerticalContentAlignment="{TemplateBinding VerticalContentAlignment}"
            ContentMargin="{TemplateBinding Padding}" CornerRadius="0"/>
        </ControlTemplate>
        """);

    private void Fill(ContainerContentChangingEventArgs e)
    {
        var place = (Border)e.ItemContainer.ContentTemplateRoot;
        e.Handled = true;
        if (e.InRecycleQueue)
        {
            // A line's row is used again for the next one; anything else is made anew.
            if (place.Child is not LineRow) place.Child = null;
            return;
        }
        var row = (DiffRow)e.Item;
        if (row is DiffRow.Line { Of: var line })
        {
            if (place.Child is not LineRow there) place.Child = there = new();
            there.Show(line);
        }
        else place.Child = Make(row);
        var (said, help) = Words(row);
        AutomationProperties.SetName(e.ItemContainer, said);
        // A place used again mostly says the same, and to set it again makes another.
        if (!Equals(ToolTipService.GetToolTip(e.ItemContainer), help)) ToolTipService.SetToolTip(e.ItemContainer, help);
        // The box is its own place to go; a heading or a note does nothing.
        e.ItemContainer.IsTabStop = row is DiffRow.File or DiffRow.Line or DiffRow.Comment;
    }

    private (string Said, string? Help) Words(DiffRow row) => row switch
    {
        DiffRow.File f => ($"{FileLine.Said(f.Path, f.Added, f.Removed, New(f))} {(f.Open ? L.Text("已展开") : L.Text("已收起"))}", f.Path),
        DiffRow.Heading h => (h.Text, null),
        DiffRow.Hunk h => (h.Header, null),
        DiffRow.Line { Of: var l } => ($"{l.New ?? l.Old} {l.Mark}{l.Text}", reviews.Changes.Heard ? L.Text("对这一行写评论") : null),
        DiffRow.Comment c => (c.Added ? c.Text : $"{c.Text} {L.Text("还没加上，点这里接着写")}", L.Text("改这条评论")),
        DiffRow.Note n => (n.Text, null),
        DiffRow.Box => (L.Text("这一行要怎么改"), null),
        _ => (L.Text("正在读取…"), null),
    };

    private static string New(DiffRow.File f) => f.Untracked ? L.Text("新文件") : "";

    private UIElement Make(DiffRow row)
    {
        switch (row)
        {
            case DiffRow.File f:
                return new Border
                {
                    Child = Parts.Row(6, 1, Parts.Symbol(f.Open ? Icon.ChevronDown : Icon.ChevronRight, 9, Theme.Faint), FileLine.Of(f.Path, f.Added, f.Removed, New(f))),
                    Padding = new(0, 7, 0, 7), BorderBrush = Theme.Line, BorderThickness = new(0, 1, 0, 0),
                };
            case DiffRow.Heading h:
                var heading = Parts.Row(8, 0, Parts.Heading(Parts.Text(h.Text, Face.Note, Theme.Dim)),
                    h.First && inWindow is { } open ? Parts.Symbol(Icon.NewWindow, L.Text("在单独的窗口里审阅"), open) : null);
                (heading.MinHeight, heading.Margin) = (34, new(0, h.First ? 0 : 14, 0, 0));
                return heading;
            case DiffRow.Hunk h:
                return new Border { Child = Parts.Text(h.Header, Face.MonoText, Theme.Faint), Background = Theme.Ground, Padding = new(10, 4, 10, 4) };
            case DiffRow.Note n:
                return new Border { Child = Parts.Text(n.Text, Face.Note, Theme.Dim, wrap: true), Padding = new(0, 8, 0, 8) };
            case DiffRow.Comment c:
                return new Border
                {
                    Child = Parts.Column(2, Parts.Text(c.Text, wrap: true), c.Added ? null : Parts.Text(L.Text("还没加上，点这里接着写"), Face.Note, Theme.You, wrap: true)),
                    Background = Theme.Up2, Padding = new(12, 8, 12, 8),
                };
            case DiffRow.Box b:
                return Box(b);
            default:
                return new ProgressRing { Width = 16, Height = 16, Margin = new(17, 4, 0, 10), HorizontalAlignment = HorizontalAlignment.Left };
        }
    }

    private Border Box(DiffRow.Box on)
    {
        void Done(Action<int> what)
        {
            what(on.On);
            // The box goes, and the keyboard with it, unless its line takes it.
            DispatcherQueue.TryEnqueue(() => (Container($"line {on.On}") as Control)?.Focus(FocusState.Programmatic));
        }
        var box = new TextField(L.Text("这一行要怎么改"), review.Draft(on.On), text => review.Type(on.On, text), L.Text("这一行要怎么改"), lines: 34, enter: () => Done(review.Add));
        var focused = false;
        box.Loaded += (_, _) =>
        {
            // Scrolled away and back it does not take the keyboard from where the person is.
            if (!focused) box.TakeFocus();
            focused = true;
        };
        box.KeyDown += (_, e) =>
        {
            if (e.Key != VirtualKey.Escape) return;
            e.Handled = true;
            Done(review.Leave);
        };
        var actions = Parts.Line(8, on.Added ? Parts.Plain(L.Text("删除"), () => Done(review.Remove)) : null, Parts.Plain(L.Text("取消"), () => Done(review.Leave)),
            Parts.Primary(L.Text("加上评论"), () => Done(review.Add)));
        actions.HorizontalAlignment = HorizontalAlignment.Right;
        return new() { Child = Parts.Column(8, box, actions), Background = Theme.Up2, Padding = new(10) };
    }

    private void Press(DiffRow row)
    {
        switch (row)
        {
            case DiffRow.File f: _ = review.Turn(f.Id); break;
            case DiffRow.Line { Of.Id: var line }: review.Edit(line); break;
            case DiffRow.Comment c: review.Edit(c.On); break;
        }
    }

    private void OnMenu(UIElement sender, ContextRequestedEventArgs e)
    {
        var at = e.OriginalSource as DependencyObject;
        while (at is not null and not ListViewItem) at = VisualTreeHelper.GetParent(at);
        if (at is not ListViewItem item || list.ItemFromContainer(item) is not DiffRow.Line { Of.Text: var text }) return;
        e.Handled = true;
        var copy = new MenuFlyoutItem { Text = L.Text("复制这一行") };
        copy.Click += (_, _) => reviews.Record.Root.Services.Effects.Copy(text);
        var menu = new MenuFlyout { Items = { copy } };
        if (e.TryGetPosition(item, out var point)) menu.ShowAt(item, point);
        else menu.ShowAt(item);
    }

    // MARK: For a test

    /// <summary>The list, whose rows a test presses as assistive technology does.</summary>
    public ListView List => list;

    /// <summary>The place of a row on screen; null while it is not there.</summary>
    public DependencyObject? Container(string key) => rows.FirstOrDefault(r => r.Key == key) is { } row ? list.ContainerFromItem(row) : null;

    /// <summary>A line: its number, then what it is and says. Used again for another as the list scrolls.</summary>
    private sealed partial class LineRow : UserControl
    {
        private readonly TextBlock number = Parts.Text("", Face.MonoText, Theme.Faint), text = Parts.Text("", Face.MonoText, wrap: true);
        private readonly Border ground = new();

        public LineRow()
        {
            IsTabStop = false;
            (number.Width, number.TextAlignment, number.VerticalAlignment) = (44, TextAlignment.Right, VerticalAlignment.Top);
            var row = Parts.Row(8, 1, number, text);
            row.Padding = new(0, 1.5, 8, 1.5);
            ground.Child = row;
            Content = new Border { Child = ground, Background = Theme.Ground };
        }

        public void Show(DiffLine line)
        {
            number.Text = $"{line.New ?? line.Old}";
            text.Text = line.Mark + line.Text;
            var plain = line.Kind == DiffLine.Kinds.Context;
            (number.Foreground, text.Foreground) = (plain ? Theme.Faint : Theme.Dim, plain ? Theme.Dim : Theme.Ink);
            ground.Background = line.Kind switch { DiffLine.Kinds.Added => Theme.AddGround, DiffLine.Kinds.Removed => Theme.DelGround, _ => Theme.Clear };
        }
    }
}
