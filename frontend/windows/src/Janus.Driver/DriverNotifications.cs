using Janus.Platform;

namespace Janus.Driver;

/// <summary>The notifications of an app a test drives: none is shown on the machine. `state` says which stand, and `notice` clicks one.</summary>
public sealed class DriverNotifications : INotifications
{
    public event Action<string>? Clicked;

    public List<(string Key, string Title, string Text)> Standing { get; } = [];

    public void Post(string key, string title, string text) => Standing.Add((key, title, text));
    public void TakeBack(string key) => Standing.RemoveAll(n => n.Key == key);

    /// <summary>The one titled <paramref name="title"/> is clicked, and goes as Windows' do.</summary>
    public void Click(string title)
    {
        var at = Standing.FindIndex(n => n.Title == title);
        if (at < 0) throw new InvalidOperationException($"no notification 「{title}」");
        var key = Standing[at].Key;
        Standing.RemoveAt(at);
        Clicked?.Invoke(key);
    }
}
