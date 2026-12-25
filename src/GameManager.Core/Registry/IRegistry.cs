namespace GameManager.Core.Registry;

public enum RegValueKind { String = 1, ExpandString = 2, Binary = 3, DWord = 4, MultiString = 7, QWord = 11, None = -1 }

/// <summary>A registry value. Data is text, or Base64 for binary, or lines joined with a zero character.</summary>
public sealed record RegValue(string Name, RegValueKind Kind, string Data);

public sealed record RegKey(string Name, RegValue[] Values, RegKey[] Keys)
{
    public int CountValues() => Values.Length + Keys.Sum(k => k.CountValues());
}

/// <summary>Access to the Windows registry. Paths look like "HKEY_CURRENT_USER/Software/Maker/Game".</summary>
public interface IRegistry
{
    /// <summary>Reads a key with everything in it, or null when it doesn't exist.</summary>
    RegKey? Read(string path);
    /// <summary>Reads only the values and names directly in a key, or null.</summary>
    (IReadOnlyDictionary<string, string> Values, IReadOnlyList<string> Keys)? Peek(string path);
    /// <summary>Creates the key if needed and writes these values. Leaves other values alone.</summary>
    void Write(string path, RegKey key);
    void DeleteTree(string path);
}

/// <summary>A registry that only exists in memory, for tests and for systems without one.</summary>
public sealed class MemoryRegistry : IRegistry
{
    private sealed class Node
    {
        public string Name = "";
        public readonly Dictionary<string, RegValue> Values = new(StringComparer.OrdinalIgnoreCase);
        public readonly Dictionary<string, Node> Keys = new(StringComparer.OrdinalIgnoreCase);
    }

    private readonly Node _root = new();
    public Action<string>? BeforeDelete { get; set; }

    private Node? Find(string path, bool create = false)
    {
        var node = _root;
        foreach (var part in path.Split('/', '\\'))
        {
            if (!node.Keys.TryGetValue(part, out var next))
            {
                if (!create) return null;
                node.Keys[part] = next = new Node { Name = part };
            }
            node = next;
        }
        return node;
    }

    public void Set(string path, string name, string value) =>
        Find(path, true)!.Values[name] = new RegValue(name, RegValueKind.String, value);

    public string? Get(string path, string name) => Find(path)?.Values.GetValueOrDefault(name)?.Data;

    private static RegKey Copy(Node n) => new(n.Name, [.. n.Values.Values], [.. n.Keys.Values.Select(Copy)]);

    public RegKey? Read(string path) => Find(path) is { } n ? Copy(n) : null;

    public (IReadOnlyDictionary<string, string> Values, IReadOnlyList<string> Keys)? Peek(string path) =>
        Find(path) is { } n
            ? (n.Values.ToDictionary(v => v.Key, v => v.Value.Data, StringComparer.OrdinalIgnoreCase), n.Keys.Keys.ToList())
            : null;

    public void Write(string path, RegKey key)
    {
        var node = Find(path, true)!;
        foreach (var v in key.Values) node.Values[v.Name] = v;
        foreach (var k in key.Keys) Write(path + "/" + k.Name, k);
    }

    public void DeleteTree(string path)
    {
        BeforeDelete?.Invoke(path);
        var cut = path.LastIndexOfAny(['/', '\\']);
        Find(path[..cut])?.Keys.Remove(path[(cut + 1)..]);
    }
}
