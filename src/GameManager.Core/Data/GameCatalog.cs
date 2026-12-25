using System.Text;
using System.Text.RegularExpressions;
using GameManager.Core.Stores;

namespace GameManager.Core.Data;

public enum MatchKind { None, ById, ByName, Chosen, BuiltIn }

public sealed record GameMatch(GameData? Data, MatchKind Kind);

/// <summary>All games in the location list, with quick ways to find the right one.</summary>
public sealed partial class GameCatalog
{
    private readonly Dictionary<long, GameData> _steam = [];
    private readonly Dictionary<long, GameData> _gog = [];
    private readonly Dictionary<string, GameData> _byExactName = new(StringComparer.OrdinalIgnoreCase);
    private readonly Dictionary<string, List<GameData>> _byName = [];
    private readonly Dictionary<string, List<GameData>> _byFolder = [];
    private readonly SortedList<string, List<string>> _places;

    public IReadOnlyList<GameData> Games { get; }

    public static GameCatalog Empty { get; } = new([], new Dictionary<string, string>());

    public GameCatalog(IReadOnlyList<GameData> games, IReadOnlyDictionary<string, string> aliases)
    {
        Games = games;
        var places = new Dictionary<string, List<string>>(StringComparer.OrdinalIgnoreCase);
        foreach (var g in games)
        {
            _byExactName.TryAdd(g.Name, g);
            foreach (var id in g.SteamIds) _steam.TryAdd(id, g);
            foreach (var id in g.GogIds) _gog.TryAdd(id, g);
            AddName(g.Name, g);
            foreach (var d in g.InstallDirs) Add(_byFolder, Normalize(d), g);
            foreach (var l in g.Files.Concat(g.Registry))
                if (PlaceKey(l.Path) is { } key)
                {
                    if (!places.TryGetValue(key, out var names)) places[key] = names = [];
                    if (names.Count == 0 || names[^1] != g.Name) names.Add(g.Name);
                }
        }
        foreach (var (alias, target) in aliases)
            if (_byExactName.TryGetValue(target, out var g)) AddName(alias, g);
        _places = new SortedList<string, List<string>>(places, StringComparer.OrdinalIgnoreCase);
    }

    private void AddName(string name, GameData g)
    {
        Add(_byName, Normalize(name), g);
        // "Need for Speed: Most Wanted (2005)" is also a candidate for the plain title, so that a
        // title shared by two games is never matched to one of them by luck.
        var noYear = YearSuffix().Replace(name, "");
        if (noYear != name) Add(_byName, Normalize(noYear), g);
    }

    private static void Add(Dictionary<string, List<GameData>> into, string key, GameData g)
    {
        if (key.Length == 0) return;
        if (!into.TryGetValue(key, out var list)) into[key] = list = [];
        if (!list.Contains(g)) list.Add(g);
    }

    public GameData? ByExactName(string name) => _byExactName.GetValueOrDefault(name);

    public GameMatch Match(InstalledGame game)
    {
        if (game.Store == Store.Steam && long.TryParse(game.StoreId, out var steamId) && _steam.TryGetValue(steamId, out var s))
            return new(s, MatchKind.ById);
        if (game.Store == Store.Gog && long.TryParse(game.StoreId, out var gogId) && _gog.TryGetValue(gogId, out var g))
            return new(g, MatchKind.ById);
        if (_byName.TryGetValue(Normalize(game.Name), out var named))
            return named.Count == 1 ? new(named[0], MatchKind.ByName) : new(null, MatchKind.None);
        if (game.InstallDir is { } dir && _byFolder.TryGetValue(Normalize(System.IO.Path.GetFileName(Paths.PathUtil.Trim(dir))), out var folder) && folder.Count == 1)
            return new(folder[0], MatchKind.ByName);
        return new(null, MatchKind.None);
    }

    public IReadOnlyList<GameData> Search(string text, int limit = 40)
    {
        var key = Normalize(text);
        if (key.Length < 2) return [];
        return Games.Select(g => (Game: g, Key: Normalize(g.Name)))
            .Where(x => x.Key.Contains(key, StringComparison.Ordinal))
            .OrderBy(x => x.Key == key ? 0 : x.Key.StartsWith(key, StringComparison.Ordinal) ? 1 : 2)
            .ThenBy(x => x.Game.HasLocations ? 0 : 1).ThenBy(x => x.Game.Name.Length).ThenBy(x => x.Game.Name)
            .Take(limit).Select(x => x.Game).ToList();
    }

    /// <summary>Other games whose data sits deeper inside this place, so clearing it would hit them too.</summary>
    public IReadOnlyList<string> OthersInside(string location, string exceptGame)
    {
        if (PlaceKey(location) is not { } key) return [];
        var prefix = key + "/";
        var others = new List<string>();
        for (var i = FirstAtOrAfter(prefix); i < _places.Count && _places.Keys[i].StartsWith(prefix, StringComparison.OrdinalIgnoreCase); i++)
            others.AddRange(_places.Values[i].Where(n => n != exceptGame && !others.Contains(n)));
        return others;
    }

    /// <summary>Other games listed with exactly this place.</summary>
    public IReadOnlyList<string> OthersAt(string location, string exceptGame) =>
        PlaceKey(location) is { } key && _places.TryGetValue(key, out var names) ? names.Where(n => n != exceptGame).ToList() : [];

    private int FirstAtOrAfter(string key)
    {
        int lo = 0, hi = _places.Count;
        while (lo < hi)
        {
            var mid = (lo + hi) / 2;
            if (StringComparer.OrdinalIgnoreCase.Compare(_places.Keys[mid], key) < 0) lo = mid + 1; else hi = mid;
        }
        return lo;
    }

    /// <summary>A comparable form of a location, or null for places inside a game's own install folder.</summary>
    private static string? PlaceKey(string path)
    {
        var p = path.Replace('\\', '/').TrimEnd('/');
        if (p.StartsWith("<base>", StringComparison.OrdinalIgnoreCase) || p.StartsWith("<root>", StringComparison.OrdinalIgnoreCase)) return null;
        foreach (var (from, to) in new[]
                 {
                     ("<home>/AppData/LocalLow", "<winLocalAppDataLow>"), ("<home>/AppData/Local", "<winLocalAppData>"),
                     ("<home>/AppData/Roaming", "<winAppData>"), ("<home>/Documents", "<winDocuments>"),
                 })
            if (p.StartsWith(from + "/", StringComparison.OrdinalIgnoreCase)) return to + p[from.Length..];
        return p;
    }

    public static string Normalize(string name)
    {
        var sb = new StringBuilder(name.Length);
        foreach (var c in name.Replace("&", "and").Normalize(NormalizationForm.FormKC))
            if (char.IsLetterOrDigit(c)) sb.Append(char.ToLowerInvariant(c));
        // The trademark sign turns into the letters "tm" above, so drop it from the source instead.
        return name.Contains('™') || name.Contains('®') || name.Contains('©')
            ? Normalize(name.Replace("™", "").Replace("®", "").Replace("©", "")) : sb.ToString();
    }

    [GeneratedRegex(@"\s*\((19|20)\d\d\)\s*$")]
    private static partial Regex YearSuffix();
}
