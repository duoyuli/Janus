using Janus.Base;
using Janus.Design;
using Janus.State;
using Microsoft.UI.Xaml.Controls;

namespace Janus.Settings;

/// <summary>Settings › 关于: the app itself: its version, and 反馈问题, a line or a few about a problem or a wish, sent on as a GitHub issue (`Feedback`). What was written stays while other pages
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
        var version = root.Services.Version;
        field = new(L.Text("反馈问题"), root.FeedbackText, typed => root.FeedbackText = typed, L.Text("遇到了什么问题，或者想要什么"), 120);
        send = Parts.Primary(L.Text("去 GitHub 提交"), root.SendFeedback);
        ToolTipService.SetToolTip(send, L.Text("在浏览器打开 GitHub 的新建 issue 页，内容已填好，登录后点提交"));
        var goes = Parts.Text(L.Text($"会附上：{Feedback.Info(version)}"), Face.Note, Theme.Faint, wrap: true);
        goes.IsTextSelectionEnabled = true;
        feedback = Parts.Block(L.Text("反馈问题"), Parts.Column(12, field, Parts.Row(16, 0, goes, send)), note: L.Text("到 GitHub 上提。第一行做标题。"));
        Content = Parts.Page(L.Text("关于"), Parts.Column(0,
            Parts.Block("Janus", Parts.Setting(L.Text("版本"), "", Parts.Text(version == "0" ? L.Text("从源码运行") : version, color: Theme.Dim)), first: true), feedback));
        Watch(root, () =>
        {
            field.Show(root.FeedbackText);
            send.IsEnabled = !string.IsNullOrWhiteSpace(root.FeedbackText);
        }, nameof(AppStore.FeedbackText));
        Watch(root, Section, nameof(AppStore.SettingsSection));
    }

    private void Section()
    {
        if (root.SettingsSection != SettingsSection.Feedback || !IsLoaded) return;
        root.TakeSection();
        feedback.StartBringIntoView(new() { VerticalAlignmentRatio = 0, AnimationDesired = false });
        field.TakeFocus();
    }
}
