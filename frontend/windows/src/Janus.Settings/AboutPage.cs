using Janus.Base;
using Janus.Design;
using Janus.State;
using Microsoft.UI.Xaml.Controls;

namespace Janus.Settings;

/// <summary>Settings › 关于: the app itself: its version and its updates (`UpdatesView`), the guide and the first steps again, and 反馈问题, a line or a few about a problem or a wish, sent on as a GitHub issue (`Feedback`). What was written stays while other pages
/// show and is cleared once it goes.</summary>
public sealed partial class AboutPage : View
{
    private readonly AppStore root;
    private readonly TextField field;
    private readonly Button send;
    private readonly StackPanel feedback;

    public AboutPage(AppStores stores)
    {
        root = stores.Root;
        field = new(L.Text("反馈问题"), root.FeedbackText, typed => root.FeedbackText = typed, L.Text("遇到了什么问题，或者想要什么"), 120);
        send = Parts.Primary(L.Text("去 GitHub 提交"), () => _ = root.SendFeedback());
        ToolTipService.SetToolTip(send, L.Text("在浏览器打开 GitHub 的新建 issue 页，内容已填好，登录后点提交"));
        var goes = Parts.Text(L.Text($"会附上：{Feedback.Info(root.Services.Updater.Current)}"), Face.Note, Theme.Faint, wrap: true);
        goes.IsTextSelectionEnabled = true;
        feedback = Parts.Block(L.Text("反馈问题"), Parts.Column(12, field, Parts.Row(16, 0, goes, send)), note: L.Text("到 GitHub 上提。第一行做标题。"));
        Content = Parts.Page(L.Text("关于"), Parts.Column(0,
            new UpdatesView(root),
            Parts.Block(L.Text("帮助"), Parts.Column(0,
                Parts.Setting(L.Text("新手引导"), L.Text("复制一句话交给这台电脑上的 Agent，由它配好 Janus"), Parts.Plain(L.Text("重新看一遍"), root.ReplayGuide)),
                Parts.Setting(L.Text("开始使用清单"), L.Text("从接入 Agent 到看第一个结果的几步，做到哪了自动打勾"), Parts.Plain(L.Text("打开清单"), () => _ = root.ShowGetStarted())))), feedback));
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
        feedback.StartBringIntoView(new() { VerticalAlignmentRatio = 0, AnimationDesired = false });
        field.TakeFocus();
    }
}
