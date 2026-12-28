using Janus.Base;
using Janus.Design;
using Janus.Platform;
using Janus.State;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;

namespace Janus.Shell;

/// <summary>What the window shows until the service answers: that it is on its way, or why not and what to do.</summary>
internal sealed partial class StartupPage : View
{
    private readonly AppModel model;

    public StartupPage(AppModel model)
    {
        this.model = model;
        Watch(model.Backend, Draw, nameof(Backend.Now));
    }

    private void Draw()
    {
        var page = Parts.Column(16);
        (page.HorizontalAlignment, page.VerticalAlignment, page.Padding) = (HorizontalAlignment.Center, VerticalAlignment.Center, new(40));
        switch (model.Backend.Now)
        {
            case Backend.Phase.Stale(var why):
                Say(page, L.Text("Janus 服务不是这个版本"), why, "");
                page.Children.Add(Buttons(Logs(), Parts.Primary(L.Text("停止旧服务并重试"), () => _ = model.StopRunningAndStart())));
                break;
            case Backend.Phase.Held(var why):
                Say(page, L.Text("Janus 服务没有应答"), why, "");
                page.Children.Add(Buttons(Logs(), Parts.Plain(L.Text("再等等"), Again), Parts.Primary(L.Text("停止它并重试"), () => _ = model.StopRunningAndStart())));
                break;
            case Backend.Phase.Failed(var problem):
                Say(page, L.Text("Janus 服务没有启动"), problem.Title, problem.Fix);
                if (problem.HasDetail) page.Children.Add(Detail(problem.Detail));
                page.Children.Add(Buttons(Logs(), Parts.Primary(L.Text("重试"), Again)));
                break;
            default:
                page.Children.Add(new ProgressRing { Width = 20, Height = 20 });
                page.Children.Add(Centered(Parts.Text(model.Backend.Now is Backend.Phase.Starting(var line) ? line : L.Text("正在读取数据…"), color: Theme.Dim, wrap: true)));
                break;
        }
        Content = new ScrollViewer { Content = page, VerticalScrollBarVisibility = ScrollBarVisibility.Auto };
        page.MinHeight = ActualHeight;
    }

    private void Again() => _ = model.Start();

    private Button Logs() => Parts.Plain(L.Text("打开日志"), () => model.Services.Effects.Reveal(model.Backend.Home.Logs));

    private static void Say(StackPanel page, string title, string text, string fix)
    {
        page.Children.Add(Centered(Parts.Heading(Parts.Text(title, Face.PaneTitle))));
        page.Children.Add(Centered(Parts.Text(text, fix.Length > 0 ? Face.Strong : null, fix.Length > 0 ? null : Theme.Dim, wrap: true)));
        if (fix.Length > 0) page.Children.Add(Centered(Parts.Text(fix, color: Theme.Dim, wrap: true)));
    }

    private static TextBlock Centered(TextBlock text)
    {
        (text.HorizontalAlignment, text.TextAlignment, text.MaxWidth, text.IsTextSelectionEnabled) = (HorizontalAlignment.Center, TextAlignment.Center, 520, true);
        return text;
    }

    private static Border Detail(string said)
    {
        var text = Parts.Text(said, Face.MonoText, Theme.Dim, wrap: true);
        text.IsTextSelectionEnabled = true;
        // What stopped it is at the end.
        var log = new ScrollViewer { Content = text, MaxHeight = 220 };
        log.Loaded += (_, _) =>
        {
            log.UpdateLayout();
            log.ChangeView(null, log.ScrollableHeight, null, disableAnimation: true);
        };
        return new() { Child = Parts.Named(log, L.Text("详细信息")), Background = Theme.Up, BorderBrush = Theme.Edge, BorderThickness = new(1), CornerRadius = Radius.Field, Padding = new(12, 10, 12, 10), MaxWidth = 640 };
    }

    private static StackPanel Buttons(params ReadOnlySpan<UIElement?> buttons)
    {
        var line = Parts.Line(8, buttons);
        line.HorizontalAlignment = HorizontalAlignment.Center;
        return line;
    }
}
