using Janus.Base;
using Janus.Wire;

namespace Janus.State;

/// <summary>How those an Agent out of quota stopped go on, as the person picks it: on another Agent, or on the same one once they dealt with it. The record keeps it, so its card can be made
/// again at any time.</summary>
public sealed class QuotaAnswer : Observable
{
    private readonly RecordModel run;
    private bool swapping, going;
    private string to;
    /// <summary>Where the record was when the answer went.</summary>
    private int sent;

    internal QuotaAnswer(RecordModel run, QuotaWait wait)
    {
        (this.run, Wait, to) = (run, wait, wait.Suggested);
        swapping = to.Length > 0;
    }

    public QuotaWait Wait { get; private set => Set(ref field, value); }

    /// <summary>The Agent to go on on, when it is another one; null when there is none to go to.</summary>
    public QuotaWait.Choice? Other => Wait.Choices.FirstOrDefault(c => c.Agent == to) ?? (Wait.Choices.Count > 0 ? Wait.Choices[0] : null);

    /// <summary>They go on on <see cref="Other"/>, not on the Agent they were on.</summary>
    public bool Swapping => swapping && Other is not null;

    /// <summary>From now on it is always so when this Agent runs out, without asking.</summary>
    public bool Always { get; set => Set(ref field, value); }

    /// <summary>The answer went, and the record does not show yet what came of it.</summary>
    public bool Sending { get; private set => Set(ref field, value); }

    /// <summary>What the button says: who goes on.</summary>
    public string GoOn => Swapping ? Other!.GoOn : Wait.Stay;

    public void Swap(string agent)
    {
        (swapping, to) = (true, agent);
        Tell(nameof(Swapping));
    }

    /// <summary>They stay on the Agent they were on.</summary>
    public void Stay()
    {
        swapping = false;
        Tell(nameof(Swapping));
    }

    /// <summary>What the record says of it at event <paramref name="seq"/>. An Agent it would have gone to can have run out too: the suggestion moved, and what is picked goes with it.</summary>
    internal void Take(QuotaWait now, int seq)
    {
        if (now.Suggested != Wait.Suggested) (swapping, to) = (now.Suggested.Length > 0, now.Suggested);
        Wait = now;
        if (Sending && !going && seq > sent) Sending = false;
    }

    /// <summary>Once: a second click while the first is on its way does nothing. One that did not arrive can be given again.</summary>
    public async Task Send()
    {
        if (Sending) return;
        var body = Json.Of(("type", "quota"), ("key", Wait.Key));
        if (Swapping)
        {
            body = body.With("to", Other!.Agent);
            if (Always) body = body.With("always", true);
        }
        (going, sent) = (true, run.View.Seq);
        Sending = true;
        var arrived = false;
        try { arrived = await run.Act(body); }
        finally
        {
            going = false;
            if (!arrived) Sending = false;
        }
    }
}
