using System.Collections.Immutable;
using Janus.Base;
using Janus.Wire;

namespace Janus.State;

/// <summary>Connecting an account to the steward, step by step.</summary>
public sealed record ConnectSheet(StewardConnect Connect) : Sheet("steward-connect");

/// <summary>
/// An account being connected: the connection as the server last said it, the step shown, and what the person typed and chose. Every line, check and tool is the server's.
/// A key is held only until the server took it, and shows nowhere. Closed before it is saved, the connection is given up on the server, a sign-in with it.
/// </summary>
public sealed class StewardConnect : Observable
{
    /// <summary>The other side is reached before the server answers.</summary>
    internal static readonly TimeSpan Reaching = TimeSpan.FromSeconds(60);
    private static readonly TimeSpan Looking = TimeSpan.FromSeconds(120);
    private const string Path = "/api/steward/connect";

    private readonly StewardStore store;
    /// <summary>The sheet closed; it was saved.</summary>
    private bool left, saved;
    /// <summary>What the person chose is filled from the connection once, its tools once it is signed in.</summary>
    private bool chose, choseTools;
    /// <summary>The address or the config the connection was begun with.</summary>
    private string begun = "";

    public StewardConnect(StewardStore store, StewardPreset preset) => (this.store, Preset) = (store, preset);

    /// <summary>One that was connected before, opened at <paramref name="at"/>; at what follows the first step when its kind has no such step.</summary>
    public StewardConnect(StewardStore store, StewardPreset preset, StewardConnection flow, ConnectStep at) : this(store, preset)
    {
        Take(flow);
        // Which step signs in depends on the kind.
        Many<ConnectStep> wanted = at == ConnectStep.Login ? [ConnectStep.Password, ConnectStep.Login, ConnectStep.Check] : [at];
        Step = Math.Max(1, preset.Steps.ToList().FindIndex(s => wanted.Contains(s.Step)));
    }

    public StewardPreset Preset { get; }
    public StewardConnection? Flow { get; private set => Set(ref field, value); }
    public ConnectPreview? Preview { get; private set => Set(ref field, value); }
    public int Step { get; private set => Set(ref field, value); }
    /// <summary>A request of its is under way.</summary>
    public bool Busy { get; private set => Set(ref field, value); }

    public string Url { get; set => Set(ref field, value); } = "";
    public string Config { get; set => Set(ref field, value); } = "";
    /// <summary>The server is given by a config pasted, not by its address.</summary>
    public bool Pasting { get; set => Set(ref field, value); }
    public string Header { get; set => Set(ref field, value); } = "";
    public string Token { get; set => Set(ref field, value); } = "";
    public string Address { get; set => Set(ref field, value); } = "";
    public string Password { get; set => Set(ref field, value); } = "";
    public string Name { get; set => Set(ref field, value); } = "";
    public string Want { get; set => Set(ref field, value); } = "";
    /// <summary>A server of the person's own is collected from, not only looked into.</summary>
    public bool Collects { get; set => Set(ref field, value); }
    public ImmutableHashSet<string> Tools { get; private set => Set(ref field, value); } = [];

    public ConnectStep At => Preset.Steps[Step].Step;
    public bool Last => Step == Preset.Steps.Count - 1;
    public bool Signed => Flow?.Signed == true;
    public bool Custom => Preset.Id == StewardPreset.Custom;

    /// <summary>The step has what going on needs. Whether what is typed is right is the server's to say.</summary>
    public bool Ready => At switch
    {
        ConnectStep.Login or ConnectStep.Check => Signed,
        ConnectStep.Password => Signed || !string.IsNullOrWhiteSpace(Address) && Password.Length > 0,
        ConnectStep.Address => !string.IsNullOrWhiteSpace(Given),
        ConnectStep.Preview => Preview is not null,
        _ => true,
    };

    private string Given => Pasting ? Config : Url;

    public void Use(string tool, bool on) => Tools = on ? Tools.Add(tool) : Tools.Remove(tool);

    public void Show()
    {
        store.Root.Show(new ConnectSheet(this));
        store.Root.Changed += Heard;
    }

    private void Heard(string property)
    {
        if (property != nameof(AppStore.Sheet) || store.Connecting == this) return;
        store.Root.Changed -= Heard;
        (left, Password, Token, Config) = (true, "", "", "");
        if (!saved && Flow is { } flow) _ = Drop(flow.Id);
    }

    private Task Drop(string flow) => Drop(store.Root.Api, flow);

    /// <summary>Give up connection <paramref name="flow"/> on the server.</summary>
    internal static async Task Drop(Api api, string flow)
    {
        try { await api.Delete($"{Path}/{Api.Q(flow)}"); }
        catch (ApiException)
        {
            // It is gone by itself after a while.
        }
    }

    /// <summary>One request of the sheet's. The connection it answers with is taken; a refusal shows in the sheet. The answer, or null when there is none for the sheet.</summary>
    private async Task<Json?> Ask(Func<Api, Task<Json>> ask)
    {
        if (Busy || left) return null;
        Busy = true;
        store.Root.ClearSheetProblems();
        try
        {
            var answer = await ask(store.Root.Api);
            var flow = answer["flow"].String;
            if (!left)
            {
                if (flow is not null) Take(new(answer));
                return answer;
            }
            // Begun as the sheet closed: nothing else gives it up.
            if (flow is not null && Flow is null) await Drop(flow);
        }
        catch (ApiException e)
        {
            if (!left) store.Root.Fail(e);
        }
        finally { Busy = false; }
        return null;
    }

    private void Take(StewardConnection flow)
    {
        Flow = flow;
        if (!chose) (chose, Name, Want, Collects) = (true, flow.Name, flow.Want is { Text.Length: > 0 } want ? want.Text : flow.Want?.Default ?? "", flow.Collects);
        if (!choseTools && flow.Signed) (choseTools, Tools) = (true, [.. flow.Tools.Where(t => t.On).Select(t => t.Name)]);
    }

    /// <summary>The main button: begin once the person read what it does or gave the address, hand over the password, go on, look at what would come in on the way there, and save at the end.</summary>
    public async Task Next()
    {
        if (!Ready) return;
        switch (At)
        {
            case ConnectStep.About when Flow is null:
            case ConnectStep.Address when Flow is null || begun != Given:
                if (!await Begin()) return;
                break;
            case ConnectStep.Password when !Signed:
                await Tell(("address", Address), ("password", Password));
                if (!Signed) return;
                Password = "";
                break;
        }
        if (Last)
        {
            await Finish();
            return;
        }
        Step++;
        if (At == ConnectStep.Preview) await Look();
    }

    public void Back()
    {
        if (Step > 0) Step--;
    }

    private async Task<bool> Begin()
    {
        if (Flow is { } other)
        {
            // Another server: what was found and chosen of the one before is not its.
            _ = Drop(other.Id);
            (Flow, chose, choseTools, Tools) = (null, false, false, []);
        }
        var given = Given;
        var body = Custom ? Json.Of(("preset", Preset.Id), Pasting ? ("config", Config) : ("url", Url.Trim())) : Json.Of(("preset", Preset.Id));
        if (await Ask(api => api.Post(Path, body, Reaching)) is null) return false;
        begun = given;
        return true;
    }

    private Task<Json?> Tell(params (string, Json)[] what) => Flow is not { } flow ? Task.FromResult<Json?>(null) : Ask(api => api.Put($"{Path}/{Api.Q(flow.Id)}", Json.Of(what)));

    /// <summary>Give the server the token it asks for.</summary>
    public async Task Verify()
    {
        await Tell(("token", Token), ("header", Header.Trim()));
        if (Signed) Token = "";
    }

    /// <summary>Open the sign-in's page in the browser; the stream says when it came back.</summary>
    public async Task Login()
    {
        if (Flow is not { } flow || await Ask(api => api.Post($"{Path}/{Api.Q(flow.Id)}/login", Json.Of())) is not { } answer) return;
        // The address is that server's to say, which may be anyone's.
        if (answer["url"].WebPage() is { } page) store.Root.Services.Effects.Open(page);
        else store.Root.Fail(new Problem(L.Text("登录页的地址不是网页，没有打开")) { Owner = Problem.Party.User });
        await Reload();
    }

    /// <summary>What collecting would bring in, as set now.</summary>
    public async Task Look()
    {
        Preview = null;
        if (Flow is { } flow && await Ask(api => api.Post($"{Path}/{Api.Q(flow.Id)}/preview", Choice, Looking)) is { } answer) Preview = new(answer);
    }

    private async Task Finish()
    {
        if (Flow is not { } flow || await Ask(api => api.Post($"{Path}/{Api.Q(flow.Id)}/finish", Choice)) is null) return;
        saved = true;
        store.Root.CloseSheet();
        store.Root.Show(L.Text($"{Name} 连上了"));
        await store.Load();
    }

    /// <summary>Read the connection again: the browser may have come back.</summary>
    public async Task Reload()
    {
        if (Flow is not { } flow) return;
        try
        {
            var now = await store.Root.Api.Get($"{Path}/{Api.Q(flow.Id)}");
            // What a request meanwhile answers is newer.
            if (!left && !Busy && Flow?.Id == flow.Id) Take(new(now));
        }
        catch (ApiException)
        {
            // The next request of the sheet says it.
        }
    }

    /// <summary>What the person chose, as the server takes it.</summary>
    private Json Choice
    {
        get
        {
            List<(string, Json)> choice = [("name", Name)];
            if (Flow?.Want is not null) choice.Add(("want", Want));
            if (Custom) choice.Add(("uses", Collects ? "collect" : "lookup"));
            if (choseTools) choice.Add(("tools", Json.List(Flow!.Tools.Where(t => Tools.Contains(t.Name)).Select(t => (Json)t.Name))));
            return Json.Of([.. choice]);
        }
    }
}
