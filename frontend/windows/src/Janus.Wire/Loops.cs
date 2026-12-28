using Janus.Base;

namespace Janus.Wire;

/// <summary>Someone who looks at a project on a schedule, as the server words it (`GET /api/loops`, `backend/crates/janus-solos/src/loops/words.rs`). Its times are written
/// there, in Janus's time zone.</summary>
public sealed class Loop(Json j) : Served(j)
{
    public string Id { get; } = j["id"].Str;
    public string Project { get; } = j["project"].Str;
    public string Title { get; } = j["title"].Str;
    /// <summary>Who watches.</summary>
    public Person By { get; } = Person.Of(j["byPerson"]);
    /// <summary>When it looks, and when it does next, or what it is doing instead: 「每小时，今天 05:00 开工」, 「每小时，已暂停」.</summary>
    public string When => L.Text($"{Json["scheduleText"].Str}，{Json["wakes"].String ?? Json["pill"]["text"].Str}");
}
