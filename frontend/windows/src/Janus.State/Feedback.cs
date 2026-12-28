using Janus.Base;

namespace Janus.State;

/// <summary>What the person writes, or a problem they report with its logs, as a new issue on Janus's GitHub repository: filled in on GitHub's page in the browser, where
/// they read it and submit it with their own account. The app sends nothing itself.</summary>
/// <param name="Clipboard">What did not fit the link, for the person to paste.</param>
/// <param name="Said">What to tell them.</param>
public sealed record Feedback(Uri Url, string? Clipboard, string Said)
{
    private const string Repository = "duoyuli/Janus";
    /// <summary>GitHub turns away links much longer than this.</summary>
    internal const int MaxLink = 8000;
    private const int TitleLength = 80;

    /// <summary>What goes under every issue, one line: the app's version, Windows' and the interface's language.</summary>
    public static string Info(string version) => $"Janus {version} · Windows {Environment.OSVersion.Version} · {L.ServerLanguage}";

    public static Feedback Of(string text, string info, string logs = "")
    {
        var title = Title(text);
        var body = $"{text.Trim()}\n\n---\n{info}";
        var whole = logs.Length == 0 ? body : $"{body}\n\n{logs}";
        if (Page(title, whole) is { } full && full.AbsoluteUri.Length <= MaxLink) return new(full, null, L.Text("已在浏览器打开 GitHub，点提交就好"));
        if (logs.Length > 0 && Page(title, $"{body}\n\n{L.Text("日志放进了剪贴板：粘贴到这里")}") is { } without && without.AbsoluteUri.Length <= MaxLink)
            return new(without, logs, L.Text("已在浏览器打开 GitHub，日志在剪贴板里，粘贴进正文再提交"));
        return new(Page(title, L.Text("正文太长，放进了剪贴板：粘贴到这里")), whole, L.Text("已在浏览器打开 GitHub，正文在剪贴板里"));
    }

    private static string Title(string text)
    {
        var first = text.Split('\n').Select(l => l.Trim()).FirstOrDefault(l => l.Length > 0) ?? "";
        return first.Length > TitleLength ? first[..(TitleLength - 1)] + "…" : first;
    }

    private static Uri Page(string title, string body) => new($"https://github.com/{Repository}/issues/new?title={Uri.EscapeDataString(title)}&body={Uri.EscapeDataString(body)}");
}
