using System.Runtime.InteropServices.WindowsRuntime;
using System.Text;
using Janus.Base;
using Janus.Platform;
using Microsoft.Web.WebView2.Core;
using Windows.Storage.Streams;

namespace Janus.Design;

/// <summary>The page in a web view of Windows that has no window. It keeps nothing, opens its one page, is given nothing else and goes nowhere.</summary>
// @project-doc docs/operations/20261206-security_network.md#diagrams
public sealed partial class DiagramPage : IDiagramPage
{
    /// <summary>Where the page is said to be: no such place exists. The page is too large to be handed over as a text.</summary>
    private const string Address = "https://diagram.invalid/";
    /// <summary>A parent no window of which is ever shown (`HWND_MESSAGE`).</summary>
    private const long NoWindow = -3;
    /// <summary>The largest side a picture may have, in points, and in pixels.</summary>
    private const double Largest = 12_000;
    private const double MostPixels = 16_000;

    private readonly CoreWebView2Controller controller;
    private readonly TaskCompletionSource<bool> opened = new();
    private string? itself;

    private DiagramPage(CoreWebView2Controller controller) => this.controller = controller;

    public bool Gone { get; private set; }

    /// <param name="folder">Where the web view has its own files while it runs.</param>
    public static async Task<IDiagramPage?> Open(string html, string folder)
    {
        var web = await CoreWebView2Environment.CreateWithOptionsAsync(null, folder, new());
        var options = web.CreateCoreWebView2ControllerOptions();
        options.IsInPrivateModeEnabled = true;
        var page = new DiagramPage(await web.CreateCoreWebView2ControllerAsync(CoreWebView2ControllerWindowReference.CreateFromWindowHandle(unchecked((ulong)NoWindow)), options));
        if (await page.Load(web, html)) return page;
        page.Dispose();
        return null;
    }

    private async Task<bool> Load(CoreWebView2Environment web, string html)
    {
        var view = controller.CoreWebView2;
        controller.Bounds = new(0, 0, 800, 600);
        (view.Settings.AreDevToolsEnabled, view.Settings.AreHostObjectsAllowed, view.Settings.IsWebMessageEnabled, view.Settings.AreDefaultScriptDialogsEnabled) = (false, false, false, false);
        using var whole = new InMemoryRandomAccessStream();
        await whole.WriteAsync(Encoding.UTF8.GetBytes(html).AsBuffer());
        whole.Seek(0);
        var (asked, went) = (false, false);
        view.AddWebResourceRequestedFilter("*", CoreWebView2WebResourceContext.All);
        view.WebResourceRequested += (_, e) =>
        {
            e.Response = !asked && e.Request.Uri == Address ? web.CreateWebResourceResponse(whole, 200, "OK", "Content-Type: text/html; charset=utf-8") : web.CreateWebResourceResponse(null, 403, "Forbidden", "");
            asked = true;
        };
        view.NavigationStarting += (_, e) => (e.Cancel, went) = (went || e.Uri != Address, true);
        view.FrameNavigationStarting += (_, e) => e.Cancel = true;
        view.NewWindowRequested += (_, e) => e.Handled = true;
        view.DownloadStarting += (_, e) => e.Cancel = true;
        view.PermissionRequested += (_, e) => e.State = CoreWebView2PermissionState.Deny;
        view.NavigationCompleted += (_, e) => opened.TrySetResult(e.IsSuccess);
        view.ProcessFailed += (_, _) =>
        {
            Gone = true;
            opened.TrySetResult(false);
        };
        view.Navigate(Address);
        if (!await opened.Task) return false;
        // A page taller or wider than the picture has bars, and their corners were drawn at the picture's edge.
        await Call("Emulation.setScrollbarsHidden", Json.Of(("hidden", true)));
        itself = (await Call("Runtime.evaluate", Json.Of(("expression", "globalThis"))))["result"]["objectId"].Str;
        return itself.Length > 0;
    }

    public async Task<DiagramPicture?> Draw(string source, bool dark)
    {
        // The words go to the page as what its function is called with, never into a script.
        var size = (await Call("Runtime.callFunctionOn", Json.Of(
            ("functionDeclaration", "function (source, theme) { return draw(source, theme); }"), ("objectId", itself ?? ""),
            ("arguments", Json.List([Json.Of(("value", source)), Json.Of(("value", dark ? "dark" : "light"))])),
            ("awaitPromise", true), ("returnByValue", true))))["result"]["value"];
        var (width, height) = (size["width"].Double ?? 0, size["height"].Double ?? 0);
        if (width <= 0 || height <= 0 || Math.Max(width, height) > Largest) return null;
        var shot = await Call("Page.captureScreenshot", Json.Of(
            ("format", "png"), ("captureBeyondViewport", true),
            ("clip", Json.Of(("x", 0), ("y", 0), ("width", width), ("height", height), ("scale", Math.Min(2, MostPixels / Math.Max(width, height)))))));
        return shot["data"].Str is { Length: > 0 } png ? new(Convert.FromBase64String(png), width, height) : null;
    }

    private async Task<Json> Call(string method, Json with) => Json.Parse(Encoding.UTF8.GetBytes(await controller.CoreWebView2.CallDevToolsProtocolMethodAsync(method, Encoding.UTF8.GetString(with.Utf8()))));

    public void Dispose() => controller.Close();
}
