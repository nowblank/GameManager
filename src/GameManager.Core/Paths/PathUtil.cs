namespace GameManager.Core.Paths;

public static class PathUtil
{
    public static readonly StringComparer Comparer = StringComparer.OrdinalIgnoreCase;

    public static string Trim(string path)
    {
        var root = Path.GetPathRoot(path) ?? "";
        while (path.Length > root.Length && (path[^1] == Path.DirectorySeparatorChar || path[^1] == Path.AltDirectorySeparatorChar))
            path = path[..^1];
        return path;
    }

    public static bool Same(string a, string b) => Comparer.Equals(Trim(a), Trim(b));

    /// <summary>True when <paramref name="child"/> is strictly inside <paramref name="parent"/>.</summary>
    public static bool IsInside(string child, string parent)
    {
        child = Trim(child);
        parent = Trim(parent);
        if (parent.Length == 0 || child.Length <= parent.Length) return false;
        if (!child.StartsWith(parent, StringComparison.OrdinalIgnoreCase)) return false;
        return parent[^1] == Path.DirectorySeparatorChar || child[parent.Length] == Path.DirectorySeparatorChar;
    }

    public static bool IsSameOrInside(string child, string parent) => Same(child, parent) || IsInside(child, parent);

    public static string[] Segments(string relative) =>
        relative.Split(['/', '\\'], StringSplitOptions.RemoveEmptyEntries);

    /// <summary>True for symbolic links and junctions. Cloud placeholders (OneDrive) are not links.</summary>
    public static bool IsLink(FileSystemInfo info)
    {
        try { return (info.Attributes & FileAttributes.ReparsePoint) != 0 && info.LinkTarget != null; }
        catch (IOException) { return true; }
        catch (UnauthorizedAccessException) { return true; }
    }

    /// <summary>First link found between the anchor (not itself checked) and the path (checked), or null.</summary>
    public static string? FindLink(string anchorRoot, string path)
    {
        var current = Trim(anchorRoot);
        foreach (var segment in Segments(Path.GetRelativePath(current, path)))
        {
            current = Path.Combine(current, segment);
            FileSystemInfo info = Directory.Exists(current) ? new DirectoryInfo(current) : new FileInfo(current);
            // A dangling link reports Exists = false, so look at LinkTarget too.
            if (info.Exists ? IsLink(info) : info.LinkTarget != null) return current;
        }
        return null;
    }

    private static readonly HashSet<string> Reserved = new(StringComparer.OrdinalIgnoreCase)
    {
        "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8", "COM9",
        "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9", "CONIN$", "CONOUT$",
    };

    /// <summary>True when one folder or file name is plain: no "..", drive letters, streams or device names.</summary>
    public static bool IsPlainName(string name)
    {
        if (string.IsNullOrWhiteSpace(name) || name is "." or "..") return false;
        if (name[^1] is '.' or ' ') return false;
        foreach (var c in name)
            if (c < 32 || c is '<' or '>' or ':' or '"' or '/' or '\\' or '|' or '?' or '*') return false;
        return !Reserved.Contains(name.Split('.')[0].TrimEnd());
    }

    public static string FormatSize(long bytes)
    {
        string[] units = ["bytes", "KB", "MB", "GB", "TB"];
        double v = bytes;
        var i = 0;
        while (v >= 1024 && i < units.Length - 1) { v /= 1024; i++; }
        return i == 0 ? $"{bytes} bytes" : $"{v:0.#} {units[i]}";
    }
}
