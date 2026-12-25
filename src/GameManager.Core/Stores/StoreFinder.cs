using System.Text.Json;
using System.Text.RegularExpressions;
using System.Xml;
using System.Xml.Linq;
using GameManager.Core.Paths;
using GameManager.Core.Registry;

namespace GameManager.Core.Stores;

/// <summary>Finds installed games by reading what each store leaves on the PC. It never changes anything.</summary>
public sealed partial class StoreFinder(IRegistry registry, KnownFolders folders, Func<IEnumerable<string>> driveRoots)
{
    private const string Uninstall = "SOFTWARE/Microsoft/Windows/CurrentVersion/Uninstall";
    private const string Uninstall32 = "SOFTWARE/WOW6432Node/Microsoft/Windows/CurrentVersion/Uninstall";
    private static readonly string[] MachineSoftware = ["HKEY_LOCAL_MACHINE/SOFTWARE/WOW6432Node", "HKEY_LOCAL_MACHINE/SOFTWARE"];

    public sealed record Result(IReadOnlyList<InstalledGame> Games, IReadOnlyList<string> Problems, string? SteamDir);

    public Result FindAll()
    {
        var games = new List<InstalledGame>();
        var problems = new List<string>();
        var steamDir = FindSteamDir();
        var programs = ReadInstalledPrograms();
        // One broken store file must not hide the games of the other stores.
        void Try(Store store, Func<IEnumerable<InstalledGame>> find)
        {
            try { games.AddRange(find().ToList()); }
            catch (Exception e) when (e is IOException or UnauthorizedAccessException or FormatException or JsonException or XmlException or ArgumentException)
            { problems.Add($"{store.Display()} games couldn't be read: {e.Message}"); }
        }
        Try(Store.Steam, () => Steam(steamDir));
        Try(Store.Epic, Epic);
        Try(Store.Gog, Gog);
        Try(Store.Ubisoft, () => Ubisoft(programs));
        Try(Store.Ea, () => Ea(programs));
        Try(Store.BattleNet, () => BattleNet(programs));
        Try(Store.Rockstar, () => Rockstar(programs));
        Try(Store.Xbox, Xbox);

        // The same folder can be listed twice, such as an EA game that was bought on Steam.
        var seen = new HashSet<string>(PathUtil.Comparer);
        var unique = games.Where(g => seen.Add(g.InstallDir is { } d ? PathUtil.Trim(d) : g.Key)).ToList();
        return new Result(unique, problems, steamDir);
    }

    private string? Value(string key, string name) =>
        registry.Peek(key) is { } k && k.Values.TryGetValue(name, out var v) && v.Length > 0 ? v : null;

    private static string? ExistingFolder(string? path)
    {
        if (string.IsNullOrWhiteSpace(path)) return null;
        try
        {
            path = PathUtil.Trim(Path.GetFullPath(path.Trim().Trim('"').Replace('/', Path.DirectorySeparatorChar)));
            return Directory.Exists(path) ? path : null;
        }
        catch (Exception e) when (e is ArgumentException or IOException or NotSupportedException) { return null; }
    }

    // ---- Steam ----

    private string? FindSteamDir() =>
        ExistingFolder(Value("HKEY_CURRENT_USER/Software/Valve/Steam", "SteamPath"))
        ?? MachineSoftware.Select(s => ExistingFolder(Value(s + "/Valve/Steam", "InstallPath"))).FirstOrDefault(p => p != null);

    private static readonly HashSet<string> SteamTools = ["228980", "1070560", "1391110", "1628350", "250820", "1493710", "1887720", "2180100", "2348590", "2805730", "3658110", "4183110"];

    private static IEnumerable<InstalledGame> Steam(string? steamDir)
    {
        if (steamDir == null) yield break;
        var libraries = new List<string> { steamDir };
        var list = Path.Combine(steamDir, "steamapps", "libraryfolders.vdf");
        if (File.Exists(list) && Vdf.Parse(File.ReadAllText(list))["libraryfolders"] is { } root)
            foreach (var (key, node) in root.Children)
                if (key.All(char.IsAsciiDigit) && ExistingFolder(node["path"]?.Value ?? node.Value) is { } p) libraries.Add(p);

        foreach (var library in libraries.Distinct(PathUtil.Comparer))
        {
            var apps = Path.Combine(library, "steamapps");
            if (!Directory.Exists(apps)) continue;
            foreach (var file in Directory.EnumerateFiles(apps, "appmanifest_*.acf"))
            {
                Vdf? state;
                try { state = Vdf.Parse(File.ReadAllText(file))["AppState"]; }
                catch (Exception e) when (e is IOException or FormatException or UnauthorizedAccessException) { continue; }
                var id = state?["appid"]?.Value;
                var name = state?["name"]?.Value;
                var dir = state?["installdir"]?.Value;
                if (id == null || !id.All(char.IsAsciiDigit) || string.IsNullOrWhiteSpace(name) || dir == null || !PathUtil.IsPlainName(dir)) continue;
                if (SteamTools.Contains(id) || name.StartsWith("Proton ", StringComparison.Ordinal) || name.StartsWith("Steam Linux Runtime", StringComparison.Ordinal)) continue;
                if (ExistingFolder(Path.Combine(apps, "common", dir)) is { } full)
                    yield return new InstalledGame { Store = Store.Steam, StoreId = id, Name = name, InstallDir = full };
            }
        }
    }

    // ---- Epic ----

    private IEnumerable<InstalledGame> Epic()
    {
        var dir = Path.Combine(folders.ProgramData, "Epic", "EpicGamesLauncher", "Data", "Manifests");
        if (!Directory.Exists(dir)) yield break;
        foreach (var file in Directory.EnumerateFiles(dir, "*.item"))
        {
            InstalledGame? game = null;
            try
            {
                using var doc = JsonDocument.Parse(File.ReadAllText(file));
                var r = doc.RootElement;
                string? S(string n) => r.TryGetProperty(n, out var v) && v.ValueKind == JsonValueKind.String ? v.GetString() : null;
                var isGame = !r.TryGetProperty("AppCategories", out var cats) || cats.ValueKind != JsonValueKind.Array
                    || cats.GetArrayLength() == 0 || cats.EnumerateArray().Any(c => c.ValueKind == JsonValueKind.String && c.GetString() == "games");
                var isAddon = S("MainGameAppName") is { Length: > 0 } main && main != S("AppName");
                if (isGame && !isAddon && S("AppName") is { Length: > 0 } id && S("DisplayName") is { Length: > 0 } name && ExistingFolder(S("InstallLocation")) is { } full)
                    game = new InstalledGame { Store = Store.Epic, StoreId = id, Name = name, InstallDir = full };
            }
            catch (Exception e) when (e is IOException or JsonException or UnauthorizedAccessException or InvalidOperationException) { }
            if (game != null) yield return game;
        }
    }

    // ---- GOG ----

    private IEnumerable<InstalledGame> Gog()
    {
        foreach (var software in MachineSoftware)
        {
            var root = software + "/GOG.com/Games";
            foreach (var id in registry.Peek(root)?.Keys ?? [])
            {
                if (Value($"{root}/{id}", "dependsOn") != null) continue; // An add-on, not a game.
                if (Value($"{root}/{id}", "gameName") is { } name && ExistingFolder(Value($"{root}/{id}", "path")) is { } full)
                    yield return new InstalledGame { Store = Store.Gog, StoreId = id, Name = name, InstallDir = full };
            }
        }
    }

    // ---- Stores that show up in Windows' own list of installed programs ----

    private sealed record Program(string Key, string? Name, string? Folder, string Uninstall, string Publisher);

    private List<Program> ReadInstalledPrograms()
    {
        var list = new List<Program>();
        foreach (var root in new[] { "HKEY_LOCAL_MACHINE/" + Uninstall32, "HKEY_LOCAL_MACHINE/" + Uninstall, "HKEY_CURRENT_USER/" + Uninstall })
            foreach (var key in registry.Peek(root)?.Keys ?? [])
            {
                if (registry.Peek($"{root}/{key}") is not { } k) continue;
                string? V(string n) => k.Values.TryGetValue(n, out var v) && !string.IsNullOrWhiteSpace(v) ? v : null;
                list.Add(new Program(key, V("DisplayName"), ExistingFolder(V("InstallLocation")), V("UninstallString") ?? "", V("Publisher") ?? ""));
            }
        return list;
    }

    private IEnumerable<InstalledGame> Ubisoft(List<Program> programs)
    {
        foreach (var software in MachineSoftware)
        {
            var root = software + "/Ubisoft/Launcher/Installs";
            foreach (var id in registry.Peek(root)?.Keys ?? [])
            {
                if (ExistingFolder(Value($"{root}/{id}", "InstallDir")) is not { } full) continue;
                var name = programs.FirstOrDefault(p => p.Key.Equals("Uplay Install " + id, StringComparison.OrdinalIgnoreCase))?.Name ?? Path.GetFileName(full);
                yield return new InstalledGame { Store = Store.Ubisoft, StoreId = id, Name = name, InstallDir = full };
            }
        }
    }

    private IEnumerable<InstalledGame> Ea(List<Program> programs)
    {
        foreach (var p in programs)
            if (p is { Name: { } name, Folder: { } full } && p.Uninstall.Contains("EAInstaller", StringComparison.OrdinalIgnoreCase))
                yield return new InstalledGame { Store = Store.Ea, StoreId = p.Key, Name = name, InstallDir = full };
        foreach (var software in MachineSoftware)
            foreach (var maker in new[] { "EA Games", "EA Sports", "Origin Games" })
                foreach (var id in registry.Peek($"{software}/{maker}")?.Keys ?? [])
                {
                    var key = $"{software}/{maker}/{id}";
                    if (ExistingFolder(Value(key, "Install Dir") ?? Value(key, "InstallDir")) is { } full)
                        yield return new InstalledGame { Store = Store.Ea, StoreId = id, Name = Value(key, "DisplayName") ?? id, InstallDir = full };
                }
    }

    private static IEnumerable<InstalledGame> BattleNet(List<Program> programs)
    {
        foreach (var p in programs)
        {
            if (p is not { Name: { } name, Folder: { } full } || name is "Battle.net") continue;
            var uid = BlizzardUid().Match(p.Uninstall);
            if (uid.Success && !uid.Groups[1].Value.StartsWith("battle.net", StringComparison.OrdinalIgnoreCase))
                yield return new InstalledGame { Store = Store.BattleNet, StoreId = uid.Groups[1].Value, Name = name, InstallDir = full };
        }
    }

    private static IEnumerable<InstalledGame> Rockstar(List<Program> programs)
    {
        foreach (var p in programs)
        {
            if (p is not { Name: { } name, Folder: { } full }) continue;
            var uid = RockstarUid().Match(p.Uninstall);
            if (uid.Success && !name.Contains("Launcher", StringComparison.OrdinalIgnoreCase) && !name.Contains("Social Club", StringComparison.OrdinalIgnoreCase))
                yield return new InstalledGame { Store = Store.Rockstar, StoreId = uid.Groups[1].Value, Name = name, InstallDir = full };
        }
    }

    // ---- Xbox app / Game Pass ----

    private IEnumerable<InstalledGame> Xbox()
    {
        foreach (var drive in driveRoots())
        {
            var library = XboxLibrary(drive);
            if (library == null) continue;
            foreach (var dir in Directory.EnumerateDirectories(library))
            {
                var content = Path.Combine(dir, "Content");
                var config = Path.Combine(content, "MicrosoftGame.config");
                if (!File.Exists(config)) continue;
                var name = Path.GetFileName(dir);
                var id = name;
                try
                {
                    using var reader = XmlReader.Create(config, new XmlReaderSettings { DtdProcessing = DtdProcessing.Prohibit });
                    var root = XDocument.Load(reader).Root;
                    XElement? E(string n) => root?.Elements().FirstOrDefault(e => e.Name.LocalName == n);
                    if (E("ShellVisuals")?.Attribute("DefaultDisplayName")?.Value is { Length: > 0 } title && !title.StartsWith("ms-resource", StringComparison.OrdinalIgnoreCase)) name = title;
                    if (E("Identity")?.Attribute("Name")?.Value is { Length: > 0 } identity) id = identity;
                }
                catch (Exception e) when (e is IOException or XmlException or UnauthorizedAccessException) { }
                yield return new InstalledGame { Store = Store.Xbox, StoreId = id, Name = name, InstallDir = content };
            }
        }
    }

    /// <summary>The Xbox app writes a small ".GamingRoot" file on each drive that names its games folder.</summary>
    private static string? XboxLibrary(string drive)
    {
        try
        {
            var marker = Path.Combine(drive, ".GamingRoot");
            if (File.Exists(marker))
            {
                var bytes = File.ReadAllBytes(marker);
                if (bytes.Length is > 8 and < 4096 && bytes[0] == 'R' && bytes[1] == 'G' && bytes[2] == 'B' && bytes[3] == 'X')
                {
                    var name = System.Text.Encoding.Unicode.GetString(bytes, 8, bytes.Length - 8).Split('\0')[0].Trim('\\', '/');
                    if (PathUtil.Segments(name) is { Length: > 0 } parts && parts.All(PathUtil.IsPlainName))
                        return ExistingFolder(Path.Combine([drive, .. parts]));
                }
            }
            return ExistingFolder(Path.Combine(drive, "XboxGames"));
        }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException) { return null; }
    }

    public static IEnumerable<string> FixedDrives()
    {
        foreach (var d in DriveInfo.GetDrives())
        {
            bool use;
            try { use = d.DriveType == DriveType.Fixed && d.IsReady; }
            catch (IOException) { use = false; }
            if (use) yield return d.RootDirectory.FullName;
        }
    }

    [GeneratedRegex(@"Battle\.net.*--uid=([A-Za-z0-9_\-]+)", RegexOptions.IgnoreCase)]
    private static partial Regex BlizzardUid();

    [GeneratedRegex(@"Rockstar Games.*-uninstall=([A-Za-z0-9_\-]+)", RegexOptions.IgnoreCase)]
    private static partial Regex RockstarUid();
}
