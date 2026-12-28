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
        if (await Offered(on, draft) is { } offered) on.Suggestions.Take(offered);
    }

    /// <summary>What is offered for <paramref name="draft"/>. Null when the service does not say.</summary>
    private async Task<Suggestions?> Offered(Conversation on, string draft)
    {
        try { return Suggestions.Of(await root.Api.Get($"{path}/suggest?key={Api.Q(on.Target.Key)}&draft={Api.Q(draft)}", stop: closed.Token), draft); }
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

    /// <summary>Pick <paramref name="row"/> of what is offered.</summary>
    public static void Take(Conversation on, Suggestions.Row row)
    {
        if (row.Janus is { } command) (on.Draft, on.Asked) = ("", command);
        else on.Draft = row.Completion;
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
        if (!await Act(on.Target.Action("retract").With("id", message.Id))) return;
        var images = new List<Attachment>();
        foreach (var image in message.Images)
        {
            if (await Stored(image) is { } bytes && Attachment.Of(bytes, System.IO.Path.GetFileName(image)) is { } picture) images.Add(picture);
        }
        on.Draft = on.Draft.Length == 0 ? message.Text : $"{message.Text}\n{on.Draft}";
        on.Images = [.. images.Concat(on.Images).Take(Attachment.Most)];
    }

    /// <summary>Read what reached the session of <paramref name="on"/> from the resource library.</summary>
    public Task LoadResources(Conversation on)
    {
        var from = $"{path}/resources?key={Api.Q(on.Target.Key)}";
        return root.Load(from, from, L.Text("读取会话的资源失败"), () => on.Resources, now => on.Resources = now, j => j);
    }

    /// <summary>The picture the service keeps at <paramref name="at"/>; null when it cannot be read.</summary>
    public async Task<byte[]?> Stored(string at)
    {
        try { return await root.Api.Data($"{path}/image?path={Api.Q(at)}", closed.Token); }
        catch (Exception e) when (e is ApiException or OperationCanceledException) { return null; }
    }
}
