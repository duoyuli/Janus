using Janus.Base;
using Janus.Wire;

namespace Janus.State;

/// <summary>What the person writes: what is offered for it, sending it, taking it back.</summary>
public sealed partial class RecordModel
{
    /// <summary>How long the person has stopped writing before it is asked what is offered.</summary>
    internal TimeSpan Pause { get; init; } = TimeSpan.FromMilliseconds(120);

    /// <summary>Ask what is offered for the draft of <paramref name="on"/>, once the person stops writing.</summary>
    private async void Suggest(Conversation on)
    {
        var draft = on.Draft;
        if (draft.Length == 0) return;
        await Task.Delay(Pause);
        if (on.Draft != draft || closed.IsCancellationRequested) return;
        var (before, after) = on.Suggestions.Cut;
        if (await Offered(on, before, after) is { } offered) on.Suggestions.Take(offered);
        else if (!closed.IsCancellationRequested) on.Suggestions.Unsaid(draft);
    }

    /// <summary>What is offered with the caret between <paramref name="before"/> and <paramref name="after"/>. Null when the service does not say.</summary>
    private async Task<Suggestions?> Offered(Conversation on, string before, string after = "")
    {
        try { return Suggestions.Of(await root.Api.Get($"{Path}/suggest?key={Api.Q(on.Target.Key)}&draft={Api.Q(before)}&after={Api.Q(after)}", stop: closed.Token), before, after); }
        catch (Exception e) when (e is ApiException or OperationCanceledException) { return null; }
    }

    /// <summary>Send what is written in <paramref name="to"/>. The composer is empty at once; a message that did not go comes back into it, unless the person has begun
    /// another. A command goes once the service has said it is one, however fast it was written; one of Janus's own is shown and not sent.</summary>
    public async Task Send(Conversation to)
    {
        var (words, images) = (to.Draft, to.Images);
        if (to.Empty || !to.Session.Mode.Enabled) return;
        if (words.StartsWith('/'))
        {
            var said = to.Suggestions.Now ?? await Offered(to, words);
            if (to.Draft != words) return;
            if (said?.Janus is { } command)
            {
                (to.Draft, to.Asked) = ("", command);
                return;
            }
            if (said?.Blocked is not null)
            {
                to.Suggestions.Take(said);
                return;
            }
        }
        to.Went();
        var message = to.Target.Action("message").With("text", words);
        if (images.Count > 0) message = message.With("images", Json.List(images.Select(i => i.Json)));
        if (!await Act(message) && to.Empty) (to.Draft, to.Images) = (words, images);
    }

    /// <summary>Take the newest message back: once the service has it, its words and pictures are in the composer again, before what was written meanwhile. False when there is none
    /// to take.</summary>
    public bool TakeBack(Conversation on)
    {
        if (!on.CanTakeBack || on.Session.Retract is not { } message) return false;
        _ = Return(on, message);
        return true;
    }

    private async Task Return(Conversation on, Retract message)
    {
        if (await Pictures(on, message.Images) is { } images && await Act(on.Target.Action("retract").With("id", message.Id))) PutBack(on, message.Text, images);
    }

    /// <summary>Do <paramref name="act"/> to a message that waits. One to be changed is in the composer once the service gave it back. Turned down, because it went in meanwhile, it
    /// stays as the service shows it, which said why.</summary>
    public async Task Do(Conversation on, Pending message, WaitingAct act)
    {
        if (!on.Change(message)) return;
        // Before it leaves the queue: what cannot be had back stays there.
        var images = act == WaitingAct.Edit ? await Pictures(on, message.Images) : [];
        if (images is null)
        {
            on.Settled(message, free: true, left: false);
            return;
        }
        var did = await Act(on.Target.Action(act == WaitingAct.SendNow ? "sendNow" : "unsend").With("id", message.Id));
        on.Settled(message, free: !did, left: did && act != WaitingAct.SendNow);
        if (!did || act != WaitingAct.Edit) return;
        PutBack(on, message.Text, images);
        on.Write();
    }

    /// <summary>The pictures of a message on its way back into the composer of <paramref name="on"/>, read before it is taken back; null, and the person told why, where one of them
    /// would be lost.</summary>
    private async Task<List<Attachment>?> Pictures(Conversation on, Many<string> stored)
    {
        if (stored.Count > 0 && stored.Count + on.Images.Count > Attachment.Most)
        {
            root.Show(L.Text($"输入框里最多放 {Attachment.Most} 张图片，先去掉几张"));
            return null;
        }
        var images = new List<Attachment>();
        foreach (var image in stored)
        {
            // The service keeps it under a name of its own, which would tell the person nothing: by its place.
            if (await Stored(image) is not { } bytes || Attachment.Of(bytes, $"{images.Count + 1}{System.IO.Path.GetExtension(image)}") is not { } picture)
            {
                root.Show(L.Text("这条消息的图片读不出来，它还在原处"));
                return null;
            }
            images.Add(picture);
        }
        return images;
    }

    private static void PutBack(Conversation on, string text, List<Attachment> images)
    {
        on.Draft = on.Draft.Length == 0 ? text : $"{text}\n{on.Draft}";
        on.Images = [.. images, .. on.Images];
    }

    /// <summary>Read what reached the session of <paramref name="on"/> from the resource library.</summary>
    public Task LoadResources(Conversation on)
    {
        var from = $"{Path}/resources?key={Api.Q(on.Target.Key)}";
        return root.Load(from, from, L.Text("读取会话的资源失败"), () => on.Resources, now => on.Resources = now, j => j);
    }

    /// <summary>The picture the service keeps at <paramref name="at"/>; null when it cannot be read.</summary>
    public async Task<byte[]?> Stored(string at)
    {
        try { return await root.Api.Data($"{Path}/image?path={Api.Q(at)}", closed.Token); }
        catch (Exception e) when (e is ApiException or OperationCanceledException) { return null; }
    }
}
