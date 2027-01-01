using Janus.Base;
using Janus.Wire;

namespace Janus.State;

/// <summary>The chat apps the person can talk to the steward in, each connected to a bot of theirs. The server says each step; the stream brings it.</summary>
public sealed partial class StewardStore
{
    /// <summary>The person went to where the chat channels are set; false once that is in view.</summary>
    public bool ChannelsSought { get; set => Set(ref field, value); }

    /// <summary>Go to where the chat channels are connected, in the settings.</summary>
    public void OpenChannels()
    {
        ChannelsSought = true;
        Root.OpenSettings(SettingsTab.Steward);
    }

    private static string At(StewardChannel channel) => $"/api/steward/channels/{channel.Id}";

    /// <summary>Connect it the way the person chose (the server's first when none), with what they filled in for it.</summary>
    public Task ConnectChannel(StewardChannel channel, ChannelWay? way = null, IReadOnlyDictionary<string, string>? given = null) => Change(api => api.Post(At(channel) + "/connect",
        Json.Of(("way", way?.Id), ("given", Json.Of([.. (given ?? new Dictionary<string, string>()).Select(g => (g.Key, (Json)g.Value))])))), L.Text("没开始连接"));

    /// <summary>The account that answered is the person's.</summary>
    public Task ConfirmChannel(StewardChannel channel) => Change(api => api.Post(At(channel) + "/confirm", Json.Of()), L.Text("没提交上"));

    /// <summary>The number the chat app shows on the phone.</summary>
    public Task ChannelNumber(StewardChannel channel, string number) => Change(api => api.Post(At(channel) + "/pin", Json.Of(("code", number))), L.Text("没提交上"));

    public Task CancelChannel(StewardChannel channel) => Change(api => api.Post(At(channel) + "/cancel", Json.Of()), L.Text("没取消"));

    /// <summary>Disconnect it, once the person said so.</summary>
    public async Task DisconnectChannel(StewardChannel channel)
    {
        if (await Root.Services.Effects.Ask(new(channel.Asks.Title, channel.Asks.Text, channel.Asks.Ok))) await Change(api => api.Delete(At(channel)), L.Text("没断开"));
    }
}
