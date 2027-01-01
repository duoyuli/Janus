using Janus.Base;
using Janus.Wire;

namespace Janus.State;

/// <summary>One conversation of a record as the page shows it: its rows, what the session writes right now, and the person's own draft and clicks.</summary>
public sealed class Conversation(SessionTarget target) : Observable
{
    /// <summary>Rows made at a time, the newest first: a long conversation opens at its end, and what is older comes when it is asked for.</summary>
    public const int Batch = 60;

    private readonly Dictionary<int, bool> hand = [];
    /// <summary>The turns that ran in view while the person read further up, and the replies that were the newest: each stays as it is once it is over, or there is a newer one, so
    /// that what they read does not move, until they are back.</summary>
    private readonly HashSet<int> held = [];
    /// <summary>The person reads further up.</summary>
    private bool away;
    private RecordView view = RecordView.Empty;
    private readonly Stretch<Row, int> made = new(Batch, r => r.Id);
    /// <summary>A preview of what the view shown does not cover yet: it goes in with the one that does.</summary>
    private (int Seq, LivePreview? Preview)? next;

    public SessionTarget Target { get; } = target;
    public SessionView Session { get; private set; } = RecordView.Empty.Session(target);

    /// <summary>It was read at least once.</summary>
    public bool Loaded { get; private set; }

    /// <summary>Everything that happened to the subtask it is about, from its hand-out on: only the view read for its conversation has it.</summary>
    public Many<Trace> Trace => Target.What == SessionTarget.Kind.Subtask ? view.Team.Page(Target.Id).Trace : [];

    /// <summary>Every row there is.</summary>
    public IReadOnlyList<Row> Rows { get; private set; } = [];

    /// <summary>The newest event in its rows, those a folded one stands for included: what others in the record do leaves it as it is.</summary>
    public int Newest => Session.Rows.Array.SelectMany(r => r["events"].Array.Append(r["seq"]).Append(r["step"]).Append(r["id"])).Max(seq => seq.Int) ?? 0;

    /// <summary>What the session writes and runs, before it is on record.</summary>
    public LivePreview? Preview { get; private set => Set(ref field, value); }

    /// <summary>What the person has written and not sent.</summary>
    public string Draft
    {
        get;
        set
        {
            if (Set(ref field, value)) Suggestions.For(value);
        }
    } = "";

    /// <summary>The pictures that go with it.</summary>
    public Many<Attachment> Images { get; set => Set(ref field, value); } = [];

    /// <summary>There is nothing to send.</summary>
    public bool Empty => string.IsNullOrWhiteSpace(Draft) && Images.Count == 0;

    /// <summary>What the composer offers for the draft.</summary>
    public SuggestionList Suggestions => field ??= new(Pick);

    /// <summary><paramref name="row"/> of what is offered was taken.</summary>
    private void Pick(Suggestions.Row row)
    {
        if (row.Janus is { } command) (Draft, Asked) = ("", command);
        else
        {
            Suggestions.Stand(new(row.Completion, row.Caret));
            Draft = row.Completion;
        }
    }

    /// <summary>What of the session Janus shows over the composer, as the person asked with a command of its own.</summary>
    public JanusCommand? Asked { get; set => Set(ref field, value); }

    /// <summary>What reached the session from the resource library.</summary>
    public Loadable<Json> Resources { get; internal set => Set(ref field, value); } = new Loadable<Json>.Idle();

    /// <summary>The newest message is there to take back, and nothing is written that it would come before.</summary>
    public bool CanTakeBack => Session.Retract is not null && Session.Mode.Enabled && Empty;

    /// <summary>What was asked of a message that waits, and is not seen yet in what the server shows: a button clicked twice asks once.</summary>
    private readonly HashSet<string> changing = [];
    /// <summary>Those taken out of the queue: out of view at once, not when the view is next read.</summary>
    private readonly HashSet<string> gone = [];

    /// <summary>The messages on their way, newest last.</summary>
    public IReadOnlyList<Pending> OnTheirWay => [.. Session.Pending.Where(p => !gone.Contains(p.Id))];

    public bool Changing(Pending message) => changing.Contains(message.Id);

    /// <summary>Whether <paramref name="message"/> was free to be changed; from now on it is not.</summary>
    internal bool Change(Pending message)
    {
        if (!changing.Add(message.Id)) return false;
        Tell(nameof(OnTheirWay));
        return true;
    }

    /// <summary>What was asked of it was done, or it can be asked again.</summary>
    internal void Settled(Pending message, bool free, bool left)
    {
        if (free) changing.Remove(message.Id);
        if (left) gone.Add(message.Id);
        Tell(nameof(OnTheirWay));
    }

    /// <summary>The requests over the composer, oldest first, each with the row it is about.</summary>
    public IReadOnlyList<(AskCard Card, int? Row)> Waiting { get; private set; } = [];

    private readonly HashSet<string> asked = [];

    /// <summary>The request <paramref name="key"/> was over the composer here, whether it still is or not.</summary>
    internal bool WasAsked(string key) => asked.Contains(key);

    private string? turned;

    /// <summary>Which of <see cref="Waiting"/> shows: the one turned to while it waits, else the oldest.</summary>
    public int Showing
    {
        get
        {
            for (var i = 0; i < Waiting.Count; i++)
                if (Waiting[i].Card.Key == turned) return i;
            return 0;
        }
    }

    public void Turn(int to)
    {
        turned = Waiting[to].Card.Key;
        Tell(nameof(Waiting));
    }

    /// <summary>The row to bring into view, counted: the same one can be asked for again.</summary>
    public (int Row, int Times)? Jump { get; private set => Set(ref field, value); }

    /// <summary>Bring row <paramref name="id"/> into view, made if it was not.</summary>
    public void Show(int id)
    {
        for (var i = 0; i < Rows.Count; i++)
        {
            if (Rows[i].Id != id) continue;
            if (!made.Held || i < Start)
            {
                made.Reach(Rows, i);
                Tell(nameof(Rows));
            }
            Jump = (id, (Jump?.Times ?? 0) + 1);
            return;
        }
    }

    /// <summary>Counts the times something led the person here to write: each gives the field the focus.</summary>
    public int Called { get; private set => Set(ref field, value); }

    public void Write() => Called++;

    /// <summary>Counts the messages sent: each brings the page to the newest.</summary>
    public int Sent { get; private set => Set(ref field, value); }

    /// <summary>The rows opened by hand or held open, which the view has to bring whole.</summary>
    public IEnumerable<int> Opened => Hand.Where(h => h.Value).Select(h => h.Key).Order();

    /// <summary>Whether the turn <paramref name="id"/> ran while the person read further up: its line stays, also where it did nothing to fold.</summary>
    public bool Holds(int id) => held.Contains(id);

    /// <summary>The rows open or folded otherwise than they start: as the person left them, and those held open.</summary>
    private Dictionary<int, bool> Hand
    {
        get
        {
            if (held.Count == 0) return hand;
            var all = held.ToDictionary(id => id, _ => true);
            foreach (var (id, open) in hand) all[id] = open;
            return all;
        }
    }

    /// <summary>The place in <see cref="Rows"/> of the first one the page makes.</summary>
    public int Start => made.Start(Rows);

    /// <summary>How many are older than that, those the view leaves out included.</summary>
    public int Before => Rows.Take(Start).Sum(r => r is Row.Older older ? older.Count : 1);

    /// <summary>How far up the person asked for more of a long turn's work (<see cref="Row.Older"/>).</summary>
    private readonly List<int> reached = [];

    /// <summary>The rows the long turns are read from besides their newest: with these in the next view, nothing goes from under who reads further up.</summary>
    public Many<int> From => away || reached.Count > 0 ? [.. reached, .. Session.Rows.Array.Select(r => r["kept"].Int).OfType<int>()] : [];

    /// <summary>The next of what <paramref name="row"/> stands for comes with the next view.</summary>
    internal void Reach(Row.Older row) => reached.Add(row.From);

    /// <summary>One batch more of what is older.</summary>
    public void Earlier()
    {
        made.Earlier(Rows);
        Tell(nameof(Rows));
    }

    /// <summary>The person reads further up: rows that arrive at the end no longer push the oldest out at the top. Whether a turn is held open now that was not.</summary>
    public bool Hold()
    {
        away = true;
        var more = HoldOpen();
        if (made.Held || Rows.Count == 0) return more;
        made.Reach(Rows, Start);
        Tell(nameof(Rows));
        return more;
    }

    /// <summary>Back at the newest: only the newest batch is made from now on.</summary>
    public void Release()
    {
        away = false;
        var over = held.Count > 0;
        held.Clear();
        reached.Clear();
        if (!made.Held && !over) return;
        if (made.Held) made.Release();
        if (over) Lay();
        else Tell(nameof(Rows));
    }

    /// <summary>Neither a turn that runs in view while the person reads further up folds over what they read, nor the newest reply once there is a newer one. Whether a turn is held
    /// that was not: a reply is whole in every view, and needs no other.</summary>
    private bool HoldOpen()
    {
        if (Rows.LastOrDefault(r => r is Row.Text { Reply: true, Whole: null }) is { } reply) held.Add(reply.Id);
        return Rows.LastOrDefault(r => r is Row.Head { Running: true }) is Row.Head { Open: not false } head && held.Add(head.Id);
    }

    /// <summary>The line of the turn that went on at <paramref name="at"/> (ms); null while there is no turn.</summary>
    public int? TurnAt(double at)
    {
        var turns = Rows.OfType<Row.Head>().ToList();
        // What the timeline has as its beginning and the turn's own are a moment apart.
        return (turns.LastOrDefault(t => t.Start <= at + 2000) ?? turns.FirstOrDefault())?.Id;
    }

    /// <summary>The person opened row <paramref name="id"/> or folded it.</summary>
    public void Set(int id, bool open)
    {
        hand[id] = open;
        Lay();
    }

    /// <summary>The moment it is shown at; null for now.</summary>
    private int? moment;

    /// <summary>What the server says it holds: now, or at event <paramref name="at"/>.</summary>
    internal void Take(RecordView read, int? at = null)
    {
        // Two reads that overlapped: what is newer stays.
        if (at == moment && read.Seq < view.Seq) return;
        moment = at;
        // What is being written now was not then. It is there again when the page is back.
        if (at is not null && Preview is { } writing) (next, Preview) = (next ?? (0, writing), null);
        (view, Loaded) = (read, true);
        Session = read.Session(Target);
        Waiting = [.. Session.Requests.Select(r => (Card: read.Cards.FirstOrDefault(c => c.Key == r.Key), r.Row))
            // A chat the service does not hold asks nothing itself; what it handed out may.
            .Where(w => w.Card is not null && (read.Live || w.Card.Of is not null)).Select(w => (w.Card!, w.Row))];
        asked.UnionWith(Waiting.Select(w => w.Card.Key));
        // In one go with the preview whose words are on record in it: drawn together, a reply would show twice for a moment.
        ShowPreview();
        Lay();
    }

    internal void Take(int seq, LivePreview? preview)
    {
        next = (seq, preview);
        ShowPreview();
    }

    /// <summary>The stream begins again, and sends every preview anew.</summary>
    internal void Forget() => (next, Preview) = (null, null);

    internal void Went()
    {
        (Draft, Images) = ("", []);
        Sent++;
    }

    private void ShowPreview()
    {
        if (moment is not null || next is not var (seq, preview) || seq > view.Seq) return;
        next = null;
        Preview = preview;
    }

    private void Lay()
    {
        Rows = Row.All(Session.Rows, view, Hand, Session.SaidAt);
        if (away) HoldOpen();
        Tell(nameof(Rows));
    }
}
