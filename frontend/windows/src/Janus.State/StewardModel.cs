using Janus.Base;
using Janus.Wire;

namespace Janus.State;

/// <summary>The steward's model as the person fills it in: the kind of endpoint, its address, the model and the key, saved together. The page holds it, so a key typed and not saved
/// is gone with the page.</summary>
public sealed class StewardModel : Observable
{
    private readonly StewardStore store;
    private StewardSetup saved;

    public StewardModel(StewardStore store, StewardSetup saved)
    {
        (this.store, this.saved) = (store, saved);
        Reset();
    }

    public string ApiId { get; set => Set(ref field, value); } = "";
    public string BaseUrl { get; set => Set(ref field, value); } = "";
    public string Model { get; set => Set(ref field, value); } = "";
    /// <summary>Empty keeps the one saved.</summary>
    public string Key { get; set => Set(ref field, value); } = "";
    public bool Saving { get; private set => Set(ref field, value); }

    /// <summary>What the server says of the kind picked.</summary>
    public StewardSetup.Api? Picked => saved.Apis.FirstOrDefault(a => a.Id == ApiId);
    public bool Dirty => ApiId != saved.ApiId || BaseUrl != saved.BaseUrl || Model != saved.Model || Key.Length > 0;
    public bool CanSave => Dirty && !Saving && !string.IsNullOrWhiteSpace(Model) && (saved.KeySet || Key.Length > 0);
    /// <summary>Trying it is offered: it reaches the endpoint, which the person has to have agreed to.</summary>
    public bool Tries => saved is { Consented: not null, KeySet: true, Model.Length: > 0 };

    /// <summary>What is saved now, as read again: shown, unless the person is changing it.</summary>
    public void Take(StewardSetup now)
    {
        var dirty = Dirty;
        saved = now;
        if (!dirty && !Saving) Reset();
    }

    public async Task Save()
    {
        if (!CanSave) return;
        Saving = true;
        List<(string, Json)> body = [("api", ApiId), ("baseUrl", BaseUrl), ("model", Model)];
        if (Key.Length > 0) body.Add(("key", Key));
        var took = await store.Save([.. body]);
        Saving = false;
        if (!took) return;
        if (store.View is { } view) saved = view.Setup;
        Reset();
    }

    private void Reset() => (ApiId, BaseUrl, Model, Key) = (saved.ApiId, saved.BaseUrl, saved.Model, "");
}
