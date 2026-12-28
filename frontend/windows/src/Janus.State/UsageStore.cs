using Janus.Base;
using Janus.Wire;

namespace Janus.State;

/// <summary>Settings › 用量: what every Agent used over a period. The last one picked comes back.</summary>
public sealed class UsageStore(AppStore root) : Observable
{
    private const string Key = "janus.usagePeriod";

    public UsagePeriod Period { get; private set => Set(ref field, value); } = ((Json)root.Services.Defaults.String(Key)).Named(UsagePeriod.Days30);
    public Loadable<UsageSummary> Summary { get; private set => Set(ref field, value); } = new Loadable<UsageSummary>.Idle();

    private static string Name(UsagePeriod p) => char.ToLowerInvariant($"{p}"[0]) + $"{p}"[1..];

    public Task Pick(UsagePeriod period)
    {
        // The numbers of the last one are not this one's, which may not come.
        (Period, Summary) = (period, new Loadable<UsageSummary>.Idle());
        root.Services.Defaults.Set(Key, Name(period));
        return Load();
    }

    public Task Load() => root.Load("usage", $"/api/usage?period={Name(Period)}", L.Text("读取用量失败"), () => Summary, s => Summary = s, j => new UsageSummary(j));

    /// <summary>Fetch the models' prices again, and what they make of the usage.</summary>
    public Task SyncPrices() => root.Mutate(a => a.Post("/api/prices/sync", Json.Of(), TimeSpan.FromSeconds(60)), L.Text("同步价格失败"), Load);

    public void Copy()
    {
        if (Summary.Value is { } summary) _ = root.Copy(summary.Text, L.Text("已复制用量"));
    }
}
