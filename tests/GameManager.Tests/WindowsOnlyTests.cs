using GameManager.Core.Data;
using GameManager.Core.Operations;
using GameManager.Core.Paths;
using GameManager.Core.Registry;
using GameManager.Core.Stores;
using static GameManager.Tests.World;

namespace GameManager.Tests;

/// <summary>The parts that talk to Windows itself. They use a registry key of their own and remove it again.</summary>
public sealed class WindowsOnlyTests
{
    [Fact]
    public void The_real_registry_survives_a_clear_and_a_restore()
    {
        Assert.SkipUnless(OperatingSystem.IsWindows(), "Needs Windows");
        var path = "HKEY_CURRENT_USER/Software/GameManagerTests/" + Guid.NewGuid().ToString("N");
        var reg = new WindowsRegistry();
        var key = new RegKey("x",
            [new("text", RegValueKind.String, "hello"), new("path", RegValueKind.ExpandString, "%TEMP%\\x"), new("n", RegValueKind.DWord, "-5"),
             new("big", RegValueKind.QWord, "9000000000"), new("lines", RegValueKind.MultiString, "a\0b"), new("bytes", RegValueKind.Binary, "AQID"), new("", RegValueKind.String, "default")],
            [new RegKey("Slot 1", [new("level", RegValueKind.DWord, "40")], [])]);
        try
        {
            Assert.Null(reg.Read(path));
            reg.Write(path, key);
            using var w = new World();
            var data = Data() with { Registry = [L(path, Tags.Settings)] };
            var scanner = new Core.Scanning.GameScanner(GameCatalog.Empty, w.Folders, reg, null, w.AppDir);
            var changer = new GameChanger(w.Backups, reg, w.Ops, new RunningPrograms(() => []));
            var scan = scanner.Scan(w.Game, data);
            var r = changer.Clear(w.Game, scan, scan.Groups, scanner.GuardFor(w.Game), BackupReason.ResetSettings);
            Assert.Null(reg.Read(path));
            changer.Restore(w.Game, w.Backups.List().Single(b => b.Id == r.Backup.Id), scanner.RootsFor(w.Game), scanner.GuardFor(w.Game));
            static IEnumerable<string> Flat(RegKey k, string at) => k.Values.Select(v => $"{at}|{v.Name}|{v.Kind}|{v.Data}").Concat(k.Keys.SelectMany(s => Flat(s, at + "/" + s.Name)));
            Assert.Equal(Flat(key, "").Order(), Flat(reg.Read(path)!, "").Order());
        }
        finally
        {
            reg.DeleteTree(path);
            if (reg.Peek("HKEY_CURRENT_USER/Software/GameManagerTests") is { Keys.Count: 0 }) reg.DeleteTree("HKEY_CURRENT_USER/Software/GameManagerTests");
        }
    }

    [Fact]
    public void A_running_program_is_found_by_its_folder()
    {
        Assert.SkipUnless(OperatingSystem.IsWindows(), "Needs Windows");
        var me = Path.GetDirectoryName(Environment.ProcessPath)!;
        var game = new InstalledGame { Store = Store.Other, StoreId = "x", Name = "x", InstallDir = me };
        Assert.NotNull(new RunningPrograms().FindFor(game));
        using var w = new World();
        Assert.Null(new RunningPrograms().FindFor(w.Game));
    }

    [Fact]
    public void The_real_folders_are_known_and_protected()
    {
        Assert.SkipUnless(OperatingSystem.IsWindows(), "Needs Windows");
        var f = KnownFolders.FromWindows();
        Assert.All(new[] { f.Home, f.Roaming, f.Local, f.LocalLow, f.Documents, f.SavedGames, f.ProgramData, f.Public }, p => Assert.True(Path.IsPathFullyQualified(p), p));
        var guard = new PathGuard(new GameRoots(f, null, null), []);
        foreach (var a in Enum.GetValues<Anchor>())
            if (f.For(a) is { } root) Assert.NotNull(guard.Check(a, root));
        Assert.Null(guard.Check(Anchor.Local, Path.Combine(f.Local, "Some Game That Is Not Here")));
        new StoreFinder(new WindowsRegistry(), f, StoreFinder.FixedDrives).FindAll();
    }
}
