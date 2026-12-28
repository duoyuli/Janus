using Janus.Base;
using Janus.Design;
using Janus.State;
using Janus.Wire;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;

namespace Janus.Settings;

/// <summary>Settings › 用量: what every Agent used over a period: the total, what it would cost at list prices, a bar for each Agent and its models, and the numbers behind them.</summary>
public sealed partial class UsagePage : View
{
    private readonly AppStore root;
    private readonly UsageStore store;
    private readonly Border summary = new() { Margin = new(0, 22, 0, 0) };
    private readonly Button copy, sync;

    public UsagePage(AppStores stores)
    {
        (root, store) = (stores.Root, stores.Usage);
        copy = Parts.Plain(L.Text("复制用量"), store.Copy);
        sync = Parts.Plain(L.Text("同步价格"), () => { });
        sync.Click += async (_, _) =>
        {
            Parts.Work(sync, true, L.Text("正在同步价格…"));
            await store.SyncPrices();
            Parts.Work(sync, false, L.Text("同步价格"));
        };
        ToolTipService.SetToolTip(sync, L.Text("价格每天同步一次，现在就从 models.dev 下载最新的"));
        var periods = new Segmented<UsagePeriod>(L.Text("区间"),
            [(UsagePeriod.Week, L.Text("近 7 天")), (UsagePeriod.Days30, L.Text("近 30 天")), (UsagePeriod.ThisMonth, L.Text("本月")), (UsagePeriod.LastMonth, L.Text("上月"))], store.Period, p => _ = store.Pick(p));
        Content = Parts.Page(L.Text("用量"), Parts.Column(0, periods, summary), Parts.Line(8, sync, copy));
        Watch(store, Draw, nameof(UsageStore.Summary));
        Loaded += (_, _) => _ = store.Load();
    }

    private void Draw()
    {
        copy.IsEnabled = store.Summary.Value is not null;
        summary.Child = Parts.Loaded(store.Summary, root, store.Load, Summary);
    }

    private StackPanel Summary(UsageSummary s)
    {
        static TextBlock Read(TextBlock text)
        {
            text.IsTextSelectionEnabled = true;
            return text;
        }
        var headline = Read(Parts.Text(s.Headline, Face.Display));
        if (s.HeadlineHelp.Length > 0) ToolTipService.SetToolTip(headline, s.HeadlineHelp);
        var lines = Parts.Column(0);
        foreach (var (label, value) in s.Lines)
        {
            var amount = Read(Parts.Text(value, wrap: true));
            amount.TextAlignment = TextAlignment.Right;
            lines.Children.Add(new Border { Child = Parts.Row(20, 1, Parts.Text(label, color: Theme.Dim), amount), Padding = new(0, 8, 0, 8), BorderBrush = Theme.Line, BorderThickness = new(0, 0, 0, 1) });
        }
        var notes = Parts.Column(3);
        notes.Margin = new(0, 14, 0, 0);
        foreach (var note in s.Notes) notes.Children.Add(Parts.Text(note, Face.Note, Theme.Faint, wrap: true));
        return Parts.Column(0,
            Parts.Column(2, headline, Read(Parts.Text(s.HeadlineCaption, color: Theme.Faint, wrap: true)), Read(Parts.Text(s.HeadlineDetail, Face.Note, Theme.Faint, wrap: true))),
            s.Groups.Count == 0 ? null : Parts.Block(L.Text("按 Agent 和模型"), Bars(s.Groups)), Parts.Block(L.Text("明细"), lines), notes);
    }

    /// <summary>The Agents one under another, each with its models; every bar against the largest.</summary>
    private StackPanel Bars(Many<UsageGroup> groups)
    {
        var most = groups.Max(g => g.Total) ?? 0;
        var all = Parts.Column(12);
        all.Margin = new(0, 8, 0, 0);
        foreach (var g in groups)
        {
            var agent = Parts.Column(0, Bar(g, most, root.Agent(g.Agent)?["kind"].Str ?? ""));
            foreach (var m in g.Models) agent.Children.Add(Bar(m, most, null));
            all.Children.Add(agent);
        }
        return all;
    }

    /// <summary>An Agent's or a model's share: its name, its bar, its tokens and what they would cost.</summary>
    /// <param name="kind">The Agent's kind; null for a model, which stands under its Agent.</param>
    private static Grid Bar(UsageGroup line, double most, string? kind)
    {
        var name = Parts.Text(line.Name, kind is null ? Face.Note : Face.Strong, kind is null ? Theme.Dim : null);
        var who = Parts.Row(8, 1, kind is null ? new Border { Width = 16 } : new AgentLogo(kind, 16), name);
        who.Width = 190;
        var share = most > 0 ? (line.Total ?? 0) / most : 0;
        var bar = new Grid { Height = 10, VerticalAlignment = VerticalAlignment.Center, MinWidth = 40 };
        bar.ColumnDefinitions.Add(new() { Width = new(share, GridUnitType.Star), MinWidth = share > 0 ? 2 : 0 });
        bar.ColumnDefinitions.Add(new() { Width = new(1 - share, GridUnitType.Star) });
        bar.Children.Add(new Border { Background = kind is null ? Theme.Up2 : Theme.Dim, CornerRadius = Radius.Chip });
        TextBlock End(string words, double width, Face face, Microsoft.UI.Xaml.Media.Brush? color)
        {
            var text = Parts.Text(words, face, color);
            (text.Width, text.TextAlignment) = (width, TextAlignment.Right);
            return text;
        }
        var row = Parts.Row(14, 1, who, bar, End(line.Tokens, 64, Face.Text, null), End(line.Estimate ?? line.Cost ?? "", 116, Face.Note, Theme.Faint));
        row.Padding = new(0, 5, 0, 5);
        if (line.Help.Length > 0) ToolTipService.SetToolTip(row, line.Help);
        AutomationProperties.SetName(row, $"{line.Name} {line.Tokens} {line.Estimate ?? line.Cost}");
        return row;
    }
}
