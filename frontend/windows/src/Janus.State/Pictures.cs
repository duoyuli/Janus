using Janus.Base;
using Janus.Wire;

namespace Janus.State;

/// <summary>The digital employees' own pictures, by employee id: each is read once per version (the record holds its hash), whenever the employees are read. A change says whose it was in place
/// of a property's name. One without a picture is a silhouette in its color.</summary>
public sealed class Pictures : Observable
{
    private readonly Dictionary<string, (string Hash, byte[] Bytes)> read = [];
    private Dictionary<string, string> wanted = [];

    /// <summary>The image file of <paramref name="employee"/>'s picture; null while there is none.</summary>
    public byte[]? Of(string employee) => read.TryGetValue(employee, out var picture) ? picture.Bytes : null;

    /// <summary>Follow the employees as read: load new and changed pictures, forget removed ones.</summary>
    internal async Task Follow(IEnumerable<Employee> employees, Api api, CancellationToken stop)
    {
        wanted = employees.Where(e => e.Avatar.Length > 0).ToDictionary(e => e.Id, e => e.Avatar);
        foreach (var gone in read.Keys.Where(id => !wanted.ContainsKey(id)).ToList())
        {
            read.Remove(gone);
            Tell(gone);
        }
        foreach (var (id, hash) in wanted.Where(w => !read.TryGetValue(w.Key, out var had) || had.Hash != w.Value).ToList())
        {
            try
            {
                var bytes = await api.Data($"/api/employees/{Api.Q(id)}/avatar", stop);
                // Another picture was given, or this one taken away, meanwhile.
                if (wanted.GetValueOrDefault(id) != hash) continue;
                read[id] = (hash, bytes);
                Tell(id);
            }
            catch (ApiException)
            {
                // The silhouette stands in; it is asked for again with the next read of the employees.
            }
            catch (OperationCanceledException)
            {
                return;
            }
        }
    }
}
