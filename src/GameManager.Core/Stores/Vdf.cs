using System.Text;

namespace GameManager.Core.Stores;

/// <summary>Reads Steam's simple text files.</summary>
public sealed class Vdf
{
    public string? Value { get; private init; }
    private readonly List<(string Key, Vdf Node)> _children = [];

    public IEnumerable<(string Key, Vdf Node)> Children => _children;
    public Vdf? this[string key] => _children.FirstOrDefault(c => c.Key.Equals(key, StringComparison.OrdinalIgnoreCase)).Node;

    public static Vdf Parse(string text)
    {
        var pos = 0;
        return ParseBlock(text, ref pos, 0);
    }

    private static Vdf ParseBlock(string text, ref int pos, int depth)
    {
        if (depth > 64) throw new FormatException("Too many nested blocks.");
        var node = new Vdf();
        while (Next(text, ref pos) is { } key)
        {
            if (key.Text == "}" && !key.Quoted) break;
            if (Next(text, ref pos) is not { } value) break;
            node._children.Add((key.Text, value is { Text: "{", Quoted: false }
                ? ParseBlock(text, ref pos, depth + 1) : new Vdf { Value = value.Text }));
        }
        return node;
    }

    private static (string Text, bool Quoted)? Next(string text, ref int pos)
    {
        while (pos < text.Length)
        {
            if (char.IsWhiteSpace(text[pos])) pos++;
            else if (text[pos] == '/' && pos + 1 < text.Length && text[pos + 1] == '/')
                while (pos < text.Length && text[pos] != '\n') pos++;
            else break;
        }
        if (pos >= text.Length) return null;
        if (text[pos] is '{' or '}') return (text[pos++].ToString(), false);
        var sb = new StringBuilder();
        if (text[pos] != '"')
        {
            while (pos < text.Length && !char.IsWhiteSpace(text[pos]) && text[pos] is not ('{' or '}' or '"')) sb.Append(text[pos++]);
            return (sb.ToString(), false);
        }
        for (pos++; pos < text.Length && text[pos] != '"'; pos++)
        {
            if (text[pos] == '\\' && pos + 1 < text.Length && text[pos + 1] is '\\' or '"') pos++;
            else if (text[pos] == '\\' && pos + 1 < text.Length && text[pos + 1] is 'n' or 't') { sb.Append(text[++pos] == 'n' ? '\n' : '\t'); continue; }
            sb.Append(text[pos]);
        }
        pos++;
        return (sb.ToString(), true);
    }
}
