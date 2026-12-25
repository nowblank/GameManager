using GameManager.Core.Data;
using GameManager.Core.Operations;
using GameManager.Core.Paths;
using GameManager.Core.Registry;
using GameManager.Core.Scanning;
using GameManager.Core.Stores;

namespace GameManager.Tests;

/// <summary>A made-up PC in a temporary folder. Nothing outside that folder is ever used.</summary>
public sealed class World : IDisposable
{
    public string Root { get; } = Directory.CreateDirectory(Path.Combine(Path.GetTempPath(), "gm-test-" + Guid.NewGuid().ToString("N"))).FullName;
    public KnownFolders Folders { get; }
    public MemoryRegistry Registry { get; } = new();
    public FaultyOps Ops { get; } = new();
    public string AppDir { get; }
    public string SteamDir { get; }
    public BackupStore Backups { get; }
    public List<(string, string?)> Programs { get; } = [];
    public InstalledGame Game { get; set; }

    public World()
    {
        string D(params string[] p) => Directory.CreateDirectory(Path.Combine([Root, .. p])).FullName;
        var home = D("Users", "Tester");
        Folders = new KnownFolders
        {
            Home = home, Roaming = D("Users", "Tester", "AppData", "Roaming"), Local = D("Users", "Tester", "AppData", "Local"),
            LocalLow = D("Users", "Tester", "AppData", "LocalLow"), Documents = D("Users", "Tester", "Documents"),
            SavedGames = D("Users", "Tester", "Saved Games"), ProgramData = D("ProgramData"), Public = D("Users", "Public"),
            UserName = "Tester", SystemFolders = [D("Windows"), D("Program Files")],
        };
        AppDir = D("Users", "Tester", "AppData", "Local", "GameManager");
        SteamDir = D("Program Files", "Steam");
        Backups = new BackupStore(Path.Combine(AppDir, "Backups"));
        Game = new InstalledGame { Store = Store.Steam, StoreId = "100", Name = "Space Farm", InstallDir = D("Program Files", "Steam", "steamapps", "common", "Space Farm") };
    }

    public string P(Anchor a, string rel) => Path.Combine([a switch { Anchor.Install => Game.InstallDir!, Anchor.Steam => SteamDir, _ => Folders.For(a)! }, .. rel.Split('/')]);

    public string File(Anchor a, string rel, string text = "x")
    {
        var p = P(a, rel);
        Directory.CreateDirectory(Path.GetDirectoryName(p)!);
        System.IO.File.WriteAllText(p, text);
        return p;
    }

    public static LocationEntry L(string path, Tags tags = Tags.None, params string[] stores) => new(path, tags, stores.Length == 0 ? null : stores);

    public static GameData Data(params LocationEntry[] files) => new() { Name = "Space Farm", Files = files, SteamIds = [100] };

    public GameScanner Scanner(params GameData[] games) =>
        new(new GameCatalog(games, new Dictionary<string, string>()), Folders, Registry, SteamDir, AppDir);

    public GameScan Scan(GameData data) => Scanner(data).Scan(Game, data);

    public GameChanger Changer => new(Backups, Registry, Ops, new RunningPrograms(() => Programs));

    public ChangeResult Reset(GameData data)
    {
        var scan = Scan(data);
        return Changer.Clear(Game, scan, scan.Settings.ToList(), Scanner(data).GuardFor(Game), BackupReason.ResetSettings);
    }

    public ChangeResult ClearAll(GameData data)
    {
        var scan = Scan(data);
        return Changer.Clear(Game, scan, scan.Groups, Scanner(data).GuardFor(Game), BackupReason.ClearEverything);
    }

    public ChangeResult Restore(Backup b, GameData data) => Changer.Restore(Game, b, Scanner(data).RootsFor(Game), Scanner(data).GuardFor(Game));

    /// <summary>Every file outside the app's own folder, with its text, to prove that nothing changed.</summary>
    public SortedDictionary<string, string> Snapshot()
    {
        var all = new SortedDictionary<string, string>(StringComparer.Ordinal);
        foreach (var f in Directory.EnumerateFiles(Root, "*", SearchOption.AllDirectories))
            if (!f.StartsWith(AppDir, StringComparison.Ordinal)) all[Path.GetRelativePath(Root, f)] = System.IO.File.ReadAllText(f);
        return all;
    }

    public void Dispose()
    {
        foreach (var f in Directory.EnumerateFiles(Root, "*", SearchOption.AllDirectories))
            try { System.IO.File.SetAttributes(f, FileAttributes.Normal); } catch (IOException) { }
        Directory.Delete(Root, true);
    }
}

/// <summary>Real file work that can be told to fail at a chosen moment.</summary>
public sealed class FaultyOps : FileOps
{
    public int? FailDeleteAt, FailMoveAt, FailCopyAt;
    public long? Free;
    public Exception Error = new IOException("made-up failure");
    public Action? OnFirstDelete, OnCopy;
    private int _deletes, _moves, _copies;

    public override void Delete(string path)
    {
        if (++_deletes == 1) OnFirstDelete?.Invoke();
        if (_deletes == FailDeleteAt) throw Error;
        base.Delete(path);
    }
    public override void MoveInto(string temp, string target)
    {
        if (++_moves == FailMoveAt) throw Error;
        base.MoveInto(temp, target);
    }
    public override string CopyChecked(string from, string to)
    {
        if (++_copies == FailCopyAt) throw Error;
        OnCopy?.Invoke();
        return base.CopyChecked(from, to);
    }
    public override long FreeSpace(string folder) => Free ?? base.FreeSpace(folder);
}
