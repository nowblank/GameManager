using System.Text.RegularExpressions;
using GameManager.Core.Data;
using GameManager.Core.Paths;
using GameManager.Core.Registry;
using GameManager.Core.Stores;

namespace GameManager.Core.Scanning;

/// <summary>Looks up what one game has on this PC. It only reads.</summary>
public sealed partial class GameScanner(GameCatalog catalog, KnownFolders folders, IRegistry registry, string? steamDir, string appDataDir)
{
    private const int MaxFiles = 100_000;

    /// <summary>All installed games, so one game's folder is never taken for another's.</summary>
    public IReadOnlyList<InstalledGame> InstalledGames { get; set; } = [];
    public IReadOnlySet<string> InstalledDataNames { get; set; } = new HashSet<string>();

    public GameRoots RootsFor(InstalledGame game) => new(folders, game.InstallDir, steamDir);

    public PathGuard GuardFor(InstalledGame game) => new(RootsFor(game),
        InstalledGames.Where(g => g.InstallDir != null && (game.InstallDir == null || !PathUtil.Same(g.InstallDir, game.InstallDir)))
            .Select(g => g.InstallDir!).Append(appDataDir).ToArray());

    /// <summary>The listed places that apply to this copy of the game.</summary>
    public IEnumerable<(LocationEntry Entry, PathTemplate? Template, string? Refusal)> Templates(InstalledGame game, GameData data)
    {
        var context = ContextFor(game, data);
        foreach (var entry in data.Files)
        {
            if (entry.Stores != null && !entry.Stores.Any(s => game.Store.Matches(s))) continue;
            var template = PathTemplate.Parse(entry.Path, context, out var refusal);
            yield return (entry, template, refusal);
        }
    }

    private TemplateContext ContextFor(InstalledGame game, GameData data) =>
        new(SteamIdFor(game, data), game.Store is Store.Steam or Store.Other, folders.UserName);

    private static string? SteamIdFor(InstalledGame game, GameData data) =>
        game.Store == Store.Steam ? game.StoreId : data.SteamIds.Length > 0 ? data.SteamIds[0].ToString() : null;

    private sealed record Hit(LocationEntry Entry, TemplateMatch Match, Anchor Anchor, int Depth);

    public GameScan Scan(InstalledGame game, GameData data)
    {
        var roots = RootsFor(game);
        var guard = GuardFor(game);
        var skipped = new List<SkippedPlace>();
        var hits = new List<Hit>();

        foreach (var (entry, template, refusal) in Templates(game, data))
        {
            if (template == null) { skipped.Add(new(entry.Path, refusal!)); continue; }
            if (roots.For(template.Anchor) is not { } root || !Directory.Exists(root)) continue;
            IReadOnlyList<TemplateMatch> found;
            try { found = template.Find(root); }
            catch (TooManyFilesException) { skipped.Add(new(entry.Path, "it holds far more files than settings or saves should")); continue; }
            foreach (var match in found)
            {
                if (IsXboxSaveStore(match.FullPath)) { skipped.Add(new(entry.Path, "Xbox app saves use their own format, which this version leaves alone")); continue; }
                if (guard.Check(template.Anchor, match.FullPath) is { } reason) skipped.Add(new(entry.Path, reason));
                else hits.Add(new(entry, match, template.Anchor, PathUtil.Segments(match.FullPath).Length));
            }
        }

        // A file can be listed more than once. The most exact mention wins; on a tie, the one that keeps it safe.
        var files = new Dictionary<string, (FoundFile File, Hit Hit, DataKind Kind)>(PathUtil.Comparer);
        var tooMany = new HashSet<Hit>();
        // Saves listed for another store's copy still count as saves when they turn up in a settings folder.
        var context = ContextFor(game, data);
        var otherStoreSaves = data.Files.Where(e => e.Tags != Tags.Settings && e.Stores != null && !e.Stores.Any(s => game.Store.Matches(s)))
            .Select(e => PathTemplate.Parse(e.Path, context, out _)).OfType<PathTemplate>().ToList();
        foreach (var hit in hits)
        {
            var root = roots.For(hit.Anchor)!;
            var count = 0;
            foreach (var info in FilesOf(hit.Match, skipped, hit.Entry.Path))
            {
                if (++count > MaxFiles) { tooMany.Add(hit); break; }
                var kind = KindOf(hit.Entry.Tags);
                if (kind == DataKind.Settings && hit.Match.IsDirectory
                    && (NameLooksLikeSave(Path.GetRelativePath(hit.Match.FullPath, info.FullName))
                        || otherStoreSaves.Any(t => t.Covers(DataPath.From(hit.Anchor, root, info.FullName)))))
                    kind = DataKind.LooksLikeSave;
                if (files.TryGetValue(info.FullName, out var old)
                    && (old.Hit.Depth > hit.Depth || (old.Hit.Depth == hit.Depth && Caution(old.Kind) >= Caution(kind)))) continue;
                files[info.FullName] = (new FoundFile(DataPath.From(hit.Anchor, root, info.FullName), info.FullName, info.Length, info.LastWriteTimeUtc), hit, kind);
            }
        }
        foreach (var hit in tooMany) skipped.Add(new(hit.Entry.Path, "it holds far more files than settings or saves should"));

        var groups = new List<DataGroup>();
        foreach (var g in files.Values.Where(f => !tooMany.Contains(f.Hit)).GroupBy(f => (f.Hit.Entry, f.Hit.Anchor, f.Kind)))
        {
            var folder = CommonFolder(g.Select(f => f.Hit.Match));
            groups.Add(new DataGroup
            {
                Kind = g.Key.Kind,
                Location = g.Key.Entry.Path,
                Anchor = g.Key.Anchor,
                Folder = folder,
                Files = g.Select(f => f.File).OrderBy(f => f.FullPath, PathUtil.Comparer).ToList(),
                SharedWith = SharedWith(g.Key.Entry.Path, data.Name),
            });
        }
        groups.AddRange(ScanRegistry(game, data, skipped));

        var saveKnown = Templates(game, data).Any(t => t.Entry.Tags.HasFlag(Tags.Save)) || data.Registry.Any(r => r.Tags.HasFlag(Tags.Save));
        return new GameScan(data, roots,
            groups.OrderBy(g => g.InInstallFolder).ThenBy(g => g.IsRegistry).ThenBy(g => g.Location, StringComparer.OrdinalIgnoreCase).ToList(),
            skipped.Distinct().ToList(), saveKnown, data.CloudStores.Any(s => game.Store.Matches(s)));
    }

    private IEnumerable<DataGroup> ScanRegistry(InstalledGame game, GameData data, List<SkippedPlace> skipped)
    {
        var entries = data.Registry.Where(r => r.Stores == null || r.Stores.Any(s => game.Store.Matches(s))).ToList();
        foreach (var entry in entries)
        {
            if (RegistryGuard.Check(entry.Path) is { } reason)
            {
                if (!entry.Path.Contains('<') && registry.Peek(entry.Path) != null) skipped.Add(new(entry.Path, reason));
                continue;
            }
            RegKey? key;
            try { key = registry.Read(entry.Path); }
            catch (Exception e) when (e is IOException or UnauthorizedAccessException or System.Security.SecurityException)
            { skipped.Add(new(entry.Path, "Windows didn't let the app read it")); continue; }
            if (key == null) continue;

            var kind = KindOf(entry.Tags);
            foreach (var other in entries)
            {
                if (ReferenceEquals(other, entry)) continue;
                var related = RegistryGuard.IsInside(other.Path, entry.Path) || RegistryGuard.Same(other.Path, entry.Path);
                if (related && other.Tags != Tags.Settings && kind == DataKind.Settings) kind = DataKind.Mixed;
            }
            yield return new DataGroup
            {
                Kind = kind, Location = entry.Path, Anchor = Anchor.Home, RegistryPath = entry.Path,
                RegistryValues = key.CountValues(), SharedWith = SharedWith(entry.Path, data.Name),
            };
        }
    }

    private IReadOnlyList<string> SharedWith(string location, string name) =>
        catalog.OthersInside(location, name)
            .Concat(catalog.OthersAt(location, name).Where(InstalledDataNames.Contains)).Distinct().ToList();

    private static DataKind KindOf(Tags tags) => tags switch
    {
        Tags.Settings => DataKind.Settings,
        Tags.Save => DataKind.Save,
        Tags.Settings | Tags.Save => DataKind.Mixed,
        _ => DataKind.Unknown,
    };

    private static int Caution(DataKind kind) => kind switch
    {
        DataKind.Save => 4, DataKind.Mixed => 3, DataKind.LooksLikeSave => 2, DataKind.Unknown => 1, _ => 0,
    };

    private static bool IsXboxSaveStore(string path) =>
        PathUtil.Segments(path).Any(s => s.Equals("wgs", StringComparison.OrdinalIgnoreCase))
        && path.Contains("SystemAppData", StringComparison.OrdinalIgnoreCase);

    /// <summary>Unreal keeps everything, settings too, in a folder called "Saved", so that word alone says nothing.</summary>
    private static bool NameLooksLikeSave(string relative) =>
        PathUtil.Segments(relative).Any(s => !s.Equals("Saved", StringComparison.OrdinalIgnoreCase) && SaveName().IsMatch(s))
        || PathUtil.Segments(relative).Any(s => s.Equals("wgs", StringComparison.OrdinalIgnoreCase));

    [GeneratedRegex(@"save|slot[ _-]?\d|checkpoint|\.(sav|sl2|ess|fos|lsv|rpgsave|rvdata2?|rxdata|gvas|profile)$", RegexOptions.IgnoreCase | RegexOptions.CultureInvariant)]
    private static partial Regex SaveName();

    private static IEnumerable<FileInfo> FilesOf(TemplateMatch match, List<SkippedPlace> skipped, string location)
    {
        if (!match.IsDirectory) { yield return new FileInfo(match.FullPath); yield break; }
        var waiting = new Stack<DirectoryInfo>();
        waiting.Push(new DirectoryInfo(match.FullPath));
        while (waiting.TryPop(out var dir))
        {
            FileSystemInfo[] entries;
            try { entries = dir.GetFileSystemInfos(); }
            catch (Exception e) when (e is IOException or UnauthorizedAccessException)
            { skipped.Add(new(dir.FullName, "Windows didn't let the app read it")); continue; }
            foreach (var entry in entries)
            {
                if (PathUtil.IsLink(entry)) { skipped.Add(new(entry.FullName, "it's a link to another place")); continue; }
                if (entry is DirectoryInfo d) waiting.Push(d);
                else if (entry is FileInfo f) yield return f;
            }
        }
    }

    private static string? CommonFolder(IEnumerable<TemplateMatch> matches)
    {
        string? common = null;
        foreach (var m in matches)
        {
            var folder = m.IsDirectory ? m.FullPath : Path.GetDirectoryName(m.FullPath)!;
            common ??= folder;
            while (!PathUtil.IsSameOrInside(folder, common)) common = Path.GetDirectoryName(common)!;
        }
        return common;
    }
}
