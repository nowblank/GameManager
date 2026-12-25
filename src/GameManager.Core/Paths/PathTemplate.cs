using System.Text;
using System.Text.RegularExpressions;

namespace GameManager.Core.Paths;

/// <summary>What a template needs to know about the game it is used for.</summary>
public sealed record TemplateContext(string? StoreGameId, bool IsSteam, string UserName);

public sealed record TemplateMatch(string FullPath, bool IsDirectory);

/// <summary>
/// One location from the list, such as "&lt;winAppData&gt;/Some Game/*.ini", turned into a starting folder and
/// steps. The app only ever looks inside that starting folder.
/// </summary>
public sealed class PathTemplate
{
    private abstract record Step;
    private sealed record Literal(string Name) : Step;
    private sealed record Wild(Regex Regex, bool HasUserId) : Step
    {
        /// <summary>Real letters or digits in the name, not counting its extension.</summary>
        public int Fixed { get; init; }
        public bool HasAnyFixed { get; init; }
        public bool IsOnlyUserId { get; init; }
    }
    private sealed record AnyDepth : Step;

    private const int MaxDepth = 24;
    private const int MaxVisited = 200_000;

    public Anchor Anchor { get; }
    private readonly Step[] _steps;

    private PathTemplate(Anchor anchor, Step[] steps) => (Anchor, _steps) = (anchor, steps);

    private static readonly (string Prefix, Anchor Anchor)[] Prefixes =
    [
        ("<winAppData>", Anchor.Roaming), ("<winLocalAppDataLow>", Anchor.LocalLow), ("<winLocalAppData>", Anchor.Local),
        ("<winDocuments>", Anchor.Documents), ("<winProgramData>", Anchor.ProgramData), ("<winPublic>", Anchor.Public),
        ("<home>/AppData/LocalLow", Anchor.LocalLow), ("<home>/AppData/Local", Anchor.Local),
        ("<home>/AppData/Roaming", Anchor.Roaming), ("<home>/Documents", Anchor.Documents),
        ("<home>/Saved Games", Anchor.SavedGames), ("<home>", Anchor.Home),
        ("<base>", Anchor.Install), ("<root>/<game>", Anchor.Install), ("<root>/userdata", Anchor.Steam),
    ];

    /// <summary>Reads a location. Returns null and a plain reason when the app won't use it.</summary>
    public static PathTemplate? Parse(string raw, TemplateContext context, out string? refusal)
    {
        refusal = null;
        var path = raw.Replace('\\', '/').TrimEnd('/');
        foreach (var (prefix, anchor) in Prefixes)
        {
            if (!path.StartsWith(prefix, StringComparison.OrdinalIgnoreCase)) continue;
            if (path.Length == prefix.Length) { refusal = "it points at a whole main folder"; return null; }
            if (path[prefix.Length] != '/') continue;
            if (anchor == Anchor.Steam && !context.IsSteam) { refusal = "it's for the Steam version"; return null; }

            var rest = path[(prefix.Length + 1)..];
            if (anchor == Anchor.Steam) rest = "userdata/" + rest;
            var names = rest.Split('/', StringSplitOptions.RemoveEmptyEntries);
            if (names.Length == 0) { refusal = "it points at a whole main folder"; return null; }

            var steps = new List<Step>();
            foreach (var name in names)
            {
                if (MakeStep(name, context) is not { } step) { refusal = "it's written in a way this app doesn't use"; return null; }
                if (step is AnyDepth && steps.LastOrDefault() is AnyDepth) continue;
                steps.Add(step);
            }
            if (TooBroad(anchor, steps, context)) { refusal = "it's too broad and could match other things"; return null; }
            return new PathTemplate(anchor, [.. steps]);
        }
        refusal = "it's outside the folders this app works in";
        return null;
    }

    private static Step? MakeStep(string name, TemplateContext context)
    {
        if (name == "**") return new AnyDepth();
        if (name.Contains("<osUserName>", StringComparison.OrdinalIgnoreCase))
        {
            if (context.UserName.Length == 0) return null;
            name = name.Replace("<osUserName>", context.UserName, StringComparison.OrdinalIgnoreCase);
        }
        if (name.Contains("<storeGameId>", StringComparison.OrdinalIgnoreCase))
        {
            if (string.IsNullOrEmpty(context.StoreGameId)) return null;
            name = name.Replace("<storeGameId>", context.StoreGameId, StringComparison.OrdinalIgnoreCase);
        }

        const string userId = "<storeUserId>";
        var hasUserId = name.Contains(userId, StringComparison.OrdinalIgnoreCase);
        var plain = name.Replace(userId, "", StringComparison.OrdinalIgnoreCase);
        if (plain.Contains('<') || plain.Contains('>')) return null;
        if (!hasUserId && !name.Contains('*') && !name.Contains('?'))
            return PathUtil.IsPlainName(name) ? new Literal(name) : null;
        if (plain.Replace("*", "").Replace("?", "") is { Length: > 0 } fixedPart && fixedPart.IndexOfAny([':', '"', '|']) >= 0) return null;

        var pattern = new StringBuilder("^");
        for (var i = 0; i < name.Length; i++)
        {
            if (string.Compare(name, i, userId, 0, userId.Length, StringComparison.OrdinalIgnoreCase) == 0)
            {
                pattern.Append("[A-Za-z0-9_-]*[0-9][A-Za-z0-9_-]*");
                i += userId.Length - 1;
            }
            else pattern.Append(name[i] switch { '*' => "[^/\\\\]*", '?' => "[^/\\\\]", var c => Regex.Escape(c.ToString()) });
        }
        return new Wild(new Regex(pattern.Append('$').ToString(), RegexOptions.IgnoreCase | RegexOptions.CultureInvariant | RegexOptions.NonBacktracking),
            hasUserId) 
        {
            Fixed = FixedStem(plain),
            HasAnyFixed = plain.Any(char.IsLetterOrDigit),
            IsOnlyUserId = hasUserId && plain.Length == 0,
        };
    }

    /// <summary>How many real letters or digits a wildcard name has before its extension ("*.sav" has none).</summary>
    private static int FixedStem(string name)
    {
        var dot = name.LastIndexOf('.');
        return (dot >= 0 ? name[..dot] : name).Count(char.IsLetterOrDigit);
    }

    private static bool TooBroad(Anchor anchor, List<Step> steps, TemplateContext context)
    {
        if (anchor == Anchor.Steam)
            return steps.Count < 3 || steps[1] is not Wild { HasUserId: true } || steps[2] is not Literal id || id.Name != context.StoreGameId;
        if (anchor == Anchor.Install)
            return !steps.Any(s => s is Literal) && steps[^1] is not Wild { HasAnyFixed: true };
        // In a folder shared by every program, the first step has to name the game.
        return steps[0] switch { Literal => false, Wild w => w.Fixed < 3, _ => true };
    }

    /// <summary>Everything on disk that this location points at. Links are never followed.</summary>
    public IReadOnlyList<TemplateMatch> Find(string anchorRoot)
    {
        var found = new Dictionary<string, TemplateMatch>(PathUtil.Comparer);
        var visited = 0;
        Walk(PathUtil.Trim(anchorRoot), 0, 0);
        return [.. found.Values];

        void Walk(string folder, int index, int depth)
        {
            if (depth > MaxDepth) return;
            var last = index == _steps.Length - 1;
            switch (_steps[index])
            {
                case Literal literal:
                    var next = Path.Combine(folder, literal.Name);
                    if (Directory.Exists(next))
                    {
                        if (last) found.TryAdd(next, new(next, true));
                        else if (!PathUtil.IsLink(new DirectoryInfo(next))) Walk(next, index + 1, depth + 1);
                    }
                    else if (last && File.Exists(next)) found.TryAdd(next, new(next, false));
                    break;
                case Wild wild:
                    foreach (var entry in Entries(folder))
                    {
                        if (!wild.Regex.IsMatch(entry.Name)) continue;
                        var isDirectory = entry is DirectoryInfo;
                        // "*.ini" straight inside a shared folder may pick up files, never whole folders.
                        if (isDirectory && index == 0 && last && !IsGameFolder && !wild.HasUserId) continue;
                        if (last) found.TryAdd(entry.FullName, new(entry.FullName, isDirectory));
                        else if (isDirectory) Walk(entry.FullName, index + 1, depth + 1);
                    }
                    break;
                case AnyDepth:
                    if (last) { found.TryAdd(folder, new(folder, true)); break; }
                    Walk(folder, index + 1, depth);
                    foreach (var entry in Entries(folder))
                        if (entry is DirectoryInfo) Walk(entry.FullName, index, depth + 1);
                    break;
            }
        }

        IEnumerable<FileSystemInfo> Entries(string folder)
        {
            FileSystemInfo[] entries;
            try { entries = new DirectoryInfo(folder).GetFileSystemInfos(); }
            catch (Exception e) when (e is IOException or UnauthorizedAccessException) { yield break; }
            foreach (var entry in entries)
            {
                if (++visited > MaxVisited) throw new TooManyFilesException();
                if (!PathUtil.IsLink(entry)) yield return entry;
            }
        }
    }

    private bool IsGameFolder => Anchor is Anchor.Install or Anchor.Steam;

    /// <summary>True when the relative path is this location or something inside it. Doesn't look at the disk.</summary>
    public bool Covers(DataPath path) => path.Anchor == Anchor && path.IsPlain && Match(path.Segments, 0, 0, null);

    /// <summary>
    /// Finds the step that holds the player's account number, so an imported save can go to this PC's account.
    /// Returns -1 when there is none.
    /// </summary>
    public int UserIdSegment(DataPath path)
    {
        var at = new int[1] { -1 };
        return path.Anchor == Anchor && path.IsPlain && Match(path.Segments, 0, 0, at) ? at[0] : -1;
    }

    private bool Match(string[] names, int step, int name, int[]? userId)
    {
        if (step == _steps.Length) return true;
        if (_steps[step] is AnyDepth)
        {
            if (step == _steps.Length - 1) return name > 0;
            for (var skip = name; skip <= names.Length; skip++)
                if (Match(names, step + 1, skip, userId)) return true;
            return false;
        }
        if (name >= names.Length) return false;
        var ok = _steps[step] switch
        {
            Literal l => PathUtil.Comparer.Equals(l.Name, names[name]),
            Wild w => w.Regex.IsMatch(names[name]),
            _ => false,
        };
        if (!ok || !Match(names, step + 1, name + 1, userId)) return false;
        if (userId != null && _steps[step] is Wild { HasUserId: true, IsOnlyUserId: true }) userId[0] = name;
        return true;
    }
}

public sealed class TooManyFilesException() : Exception("This location holds far more files than a game's settings or saves should.");
