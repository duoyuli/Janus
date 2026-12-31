using Janus.Base;
using Janus.Design;
using Janus.State;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;

namespace Janus.Settings;

/// <summary>Settings › 关于: the app itself: its version and its updates (`UpdatesView`), and help: the guide and the first steps again, and 反馈问题, a line or a few about a problem or a wish, sent
/// on as a GitHub issue (`Feedback`). That one is a line until the person opens it. What was written stays while other pages show, open then; once it goes it is cleared and the field put away.</summary>
public sealed partial class AboutPage : View
{
    private readonly AppStore root;
    private readonly TextField field;
    private readonly Button send;
    private readonly Border feedback, box = new();
    private readonly FontIcon arrow = Parts.Symbol(Icon.ChevronRight, 12, Theme.Faint);
    private readonly UIElement writing;

    public AboutPage(AppStores stores)
    {
        root = stores.Root;
        field = new(L.Text("反馈问题"), root.FeedbackText, typed => root.FeedbackText = typed, L.Text("遇到了什么问题，或者想要什么。第一行做标题"), 120);
        send = Parts.Primary(L.Text("去 GitHub 提交"), () => _ = Send());
        ToolTipService.SetToolTip(send, L.Text("在浏览器打开 GitHub 的新建 issue 页，内容已填好，登录后点提交"));
        var goes = Parts.Text(L.Text($"会附上：{Feedback.Info(root.Services.Updater.Current)}"), Face.Note, Theme.Faint, wrap: true);
        goes.IsTextSelectionEnabled = true;
        writing = Parts.Column(12, field, Parts.Row(16, 0, goes, send));
        feedback = Parts.Way(L.Text("反馈问题"), L.Text("到 GitHub 上提。第一行做标题。"), () =>
        {
            Unfold(box.Child is null);
            if (box.Child is not null) Write();
        }, arrow, last: true);
        Unfold(!string.IsNullOrWhiteSpace(root.FeedbackText));
        Content = Parts.Page(L.Text("关于"), Parts.Column(0,
            new UpdatesView(root),
            Parts.Block(L.Text("帮助"), Parts.Column(0,
                Parts.Way(L.Text("重看新手引导"), L.Text("复制一句话交给这台电脑上的 Agent，由它配好 Janus"), root.ReplayGuide),
                Parts.Way(L.Text("开始使用清单"), L.Text("从接入 Agent 到看第一个结果的几步，做到哪了自动打勾"), () => _ = root.ShowGetStarted()), feedback, box))));
        Watch(root, () =>
        {
            field.Show(root.FeedbackText);
            send.IsEnabled = !string.IsNullOrWhiteSpace(root.FeedbackText);
        }, nameof(AppStore.FeedbackText));
        Watch(root, Section, nameof(AppStore.SettingsSection));
    }

    private void Section()
    {
        if (root.SettingsSection is not (SettingsSection.Feedback or SettingsSection.Updates) || !IsLoaded) return;
        if (root.TakeSection() == SettingsSection.Updates)
        {
            this.Descendant<ScrollViewer>(_ => true)?.ChangeView(null, 0, null, disableAnimation: true);
            return;
        }
        Unfold(true);
        Write();
    }

    /// <summary>Show the field, or put it away with what is in it.</summary>
    private void Unfold(bool open)
    {
        box.Child = open ? writing : null;
        arrow.Glyph = ((char)(open ? Icon.ChevronDown : Icon.ChevronRight)).ToString();
        AutomationProperties.SetItemStatus(feedback.Child, open ? L.Text("已展开") : L.Text("已收起"));
    }

    /// <summary>What was written goes, and the field with it: the keyboard is then on the line that opens it again.</summary>
    private async Task Send()
    {
        if (!await root.SendFeedback()) return;
        (feedback.Child as Button)?.Focus(FocusState.Programmatic);
        Unfold(false);
    }

    /// <summary>The field that just came is on screen, with the keyboard in it.</summary>
    private void Write()
    {
        UpdateLayout();
        feedback.StartBringIntoView(new() { VerticalAlignmentRatio = 0, AnimationDesired = false });
        field.TakeFocus();
    }
}
