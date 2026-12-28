using Janus.Base;
using Janus.Wire;

namespace Janus.State;

/// <summary>The pages agents publish: they open in the browser, at the address the service gives.</summary>
public sealed partial class AppStore
{
    /// <summary>Open an artifact of the record at <paramref name="record"/> at its newest version, where the person comments on it and goes to the others.</summary>
    public async Task OpenArtifact(string record, string artifact)
    {
        try
        {
            var path = (await Api.Get($"{record}/artifacts/{Api.Q(artifact)}/link"))["path"].Str;
            // Of the service itself, whatever it says.
            if (!Uri.TryCreate(Api.Base, path, out var page) || page.Authority != Api.Base.Authority || page.Scheme != Api.Base.Scheme) throw new ApiException(200, L.Text("服务给的地址不是它自己的"));
            Services.Effects.Open(page);
        }
        catch (ApiException e) { Fail(e, L.Text("打不开这个页面")); }
    }

    /// <summary>What opens it on other devices; null when they could not be had, which is told.</summary>
    public async Task<ArtifactLinks?> LinksOf(string record, string artifact)
    {
        try { return new(await Api.Get($"{record}/artifacts/{Api.Q(artifact)}/devices")); }
        catch (ApiException e)
        {
            Fail(e, L.Text("没能拿到链接"));
            return null;
        }
    }

    /// <summary>One of them on the clipboard, for the person to pass on.</summary>
    public void Copy(ArtifactLinks.Link link)
    {
        Services.Effects.Copy(link.Url);
        Show(L.Text("已复制链接"));
    }
}
