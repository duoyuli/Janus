using Janus.Base;
using Janus.Wire;

namespace Janus.State;

/// <summary>The person's WeChat, connected to the steward by a code their phone scans. The server says each step; the stream brings it.</summary>
public sealed partial class StewardStore
{
    /// <summary>The person went to where WeChat is set; false once that is in view.</summary>
    public bool WechatSought { get; set => Set(ref field, value); }

    /// <summary>Go to where WeChat is connected, in the settings.</summary>
    public void OpenWechat()
    {
        WechatSought = true;
        Root.OpenSettings(SettingsTab.Steward);
    }

    public Task ConnectWechat() => Change(api => api.Post("/api/steward/wechat/connect", Json.Of()), L.Text("没开始连接"));

    /// <summary>The number WeChat shows on the phone.</summary>
    public Task WechatNumber(string number) => Change(api => api.Post("/api/steward/wechat/pin", Json.Of(("code", number))), L.Text("没提交上"));

    public Task CancelWechat() => Change(api => api.Post("/api/steward/wechat/cancel", Json.Of()), L.Text("没取消"));

    /// <summary>Disconnect it, once the person said so.</summary>
    public async Task DisconnectWechat(StewardWechat wechat)
    {
        if (await Root.Services.Effects.Ask(new(wechat.Asks.Title, wechat.Asks.Text, wechat.Asks.Ok))) await Change(api => api.Delete("/api/steward/wechat"), L.Text("没断开"));
    }
}
