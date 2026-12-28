using System.Text;
using Janus.Base;
using Janus.Design;
using Janus.State;
using Janus.Wire;
using Microsoft.UI.Xaml.Controls;

namespace Janus.Settings;

/// <summary>The whole log of a runtime's installs, to read and to copy.</summary>
public sealed partial class LogView : SheetFrame
{
    private string text = "";
    private readonly Button copy;

    public LogView(AppStore root, LogSheet sheet) : base(root, sheet.Title, L.Text("关闭"), () =>
    {
        root.CloseSheet();
        return Task.CompletedTask;
    }, width: 860)
    {
        copy = Parts.Plain(L.Text("复制"), () => root.Copy(text));
        copy.IsEnabled = false;
        Also(copy);
        OnlyReads();
        Form = Parts.Reading();
        _ = Read(root, sheet.Of);
    }

    private async Task Read(AppStore root, string of)
    {
        try
        {
            text = Encoding.UTF8.GetString(await root.Api.Data($"/api/runtimes/{Api.Q(of)}/log"));
            var shown = Parts.Text(text, Face.MonoText, Theme.Dim, wrap: true);
            shown.IsTextSelectionEnabled = true;
            (Form, copy.IsEnabled) = (shown, true);
        }
        catch (ApiException e) { Form = ProblemView.Note(Problem.Of(e), root); }
    }
}
