using GameManager.Core.Data;
using GameManager.Core.Operations;
using GameManager.Core.Paths;
using static GameManager.Tests.World;

namespace GameManager.Tests;

public sealed class ChangeTests : IDisposable
{
    private const string Key = "HKEY_CURRENT_USER/Software/Maker/Farm";
    private readonly World _w = new();
    public void Dispose() => _w.Dispose();

    private GameData Farm()
    {
        _w.File(Anchor.Roaming, "Space Farm/options.ini", "volume=1");
        _w.File(Anchor.Roaming, "Space Farm/keys/keys.ini", "jump=space");
        _w.File(Anchor.Roaming, "Space Farm/Slots/one.dat", "level 40");
        _w.File(Anchor.Documents, "Homework.txt", "keep me");
        _w.Registry.Set(Key, "volume", "7");
        return Data(L("<winAppData>/Space Farm", Tags.Settings), L("<winAppData>/Space Farm/Slots", Tags.Save)) with { Registry = [L(Key, Tags.Settings)] };
    }

    [Fact]
    public void Reset_clears_settings_keeps_saves_and_can_be_undone()
    {
        var data = Farm();
        var before = _w.Snapshot();
        var r = _w.Reset(data);
        Assert.Equal(2, r.Files);
        Assert.Equal(["one.dat"], Directory.EnumerateFiles(_w.P(Anchor.Roaming, "Space Farm"), "*", SearchOption.AllDirectories).Select(Path.GetFileName));
        Assert.Null(_w.Registry.Read(Key));
        Assert.False(r.Backup.IncludesSaves);

        // The game made new files since.
        _w.File(Anchor.Roaming, "Space Farm/options.ini", "volume=default");
        _w.Restore(_w.Backups.List().Single(), data);
        Assert.Equal(before, _w.Snapshot());
        Assert.Equal("7", _w.Registry.Get(Key, "volume"));
        // And the restore can be undone as well.
        _w.Restore(_w.Backups.List().Single(b => b.Reason == BackupReason.BeforeRestore), data);
        Assert.Equal("volume=default", File.ReadAllText(_w.P(Anchor.Roaming, "Space Farm/options.ini")));
    }

    [Fact]
    public void Clear_everything_takes_saves_too_and_can_be_undone()
    {
        var data = Farm();
        var before = _w.Snapshot();
        var r = _w.ClearAll(data);
        Assert.True(r.Backup.IncludesSaves);
        Assert.False(Directory.Exists(_w.P(Anchor.Roaming, "Space Farm")));
        Assert.True(File.Exists(_w.P(Anchor.Documents, "Homework.txt")));
        _w.Restore(r.Backup, data);
        Assert.Equal(before, _w.Snapshot());
    }

    [Fact]
    public void Reset_refuses_to_take_a_save()
    {
        var data = Farm();
        var scan = _w.Scan(data);
        Assert.Throws<InvalidOperationException>(() => _w.Changer.Clear(_w.Game, scan, scan.Groups, _w.Scanner(data).GuardFor(_w.Game), BackupReason.ResetSettings));
    }

    [Theory]
    [InlineData(1, false)]
    [InlineData(2, false)]
    [InlineData(3, false)]
    [InlineData(2, true)]
    public void A_failure_partway_puts_everything_back(int at, bool denied)
    {
        var data = Farm();
        var before = _w.Snapshot();
        _w.Ops.FailDeleteAt = at;
        if (denied) _w.Ops.Error = new UnauthorizedAccessException("no");
        var e = Assert.Throws<GameChangeException>(() => _w.ClearAll(data));
        Assert.True(e.NothingChanged);
        Assert.Equal(before, _w.Snapshot());
        Assert.Equal("7", _w.Registry.Get(Key, "volume"));
        Assert.Empty(_w.Backups.List());
    }

    [Fact]
    public void A_registry_failure_puts_files_back()
    {
        var data = Farm();
        var before = _w.Snapshot();
        _w.Registry.BeforeDelete = _ => throw new UnauthorizedAccessException("no");
        Assert.True(Assert.Throws<GameChangeException>(() => _w.Reset(data)).NothingChanged);
        Assert.Equal(before, _w.Snapshot());
        Assert.Equal("7", _w.Registry.Get(Key, "volume"));
    }

    [Fact]
    public void When_putting_back_fails_too_the_backup_stays_and_the_user_is_told()
    {
        var data = Farm();
        var before = _w.Snapshot();
        _w.Ops.FailDeleteAt = 2;
        _w.Ops.FailMoveAt = 1;
        var e = Assert.Throws<GameChangeException>(() => _w.Reset(data));
        Assert.False(e.NothingChanged);
        var kept = Assert.Single(_w.Changer.FindInterrupted());
        _w.Changer.UndoInterrupted(_w.Game, kept, _w.Scanner(data).RootsFor(_w.Game), _w.Scanner(data).GuardFor(_w.Game));
        Assert.Equal(before, _w.Snapshot());
        Assert.Empty(_w.Changer.FindInterrupted());
    }

    [Fact]
    public void A_failed_backup_changes_nothing()
    {
        var data = Farm();
        var before = _w.Snapshot();
        _w.Ops.FailCopyAt = 2;
        Assert.True(Assert.Throws<GameChangeException>(() => _w.ClearAll(data)).NothingChanged);
        Assert.Equal(before, _w.Snapshot());
        Assert.Empty(_w.Backups.List());
    }

    [Fact]
    public void No_space_changes_nothing()
    {
        var data = Farm();
        var before = _w.Snapshot();
        _w.Ops.Free = 1000;
        Assert.Contains("free space", Assert.Throws<GameChangeException>(() => _w.ClearAll(data)).Message);
        Assert.Equal(before, _w.Snapshot());
    }

    [Fact]
    public void A_file_another_program_has_open_stops_it()
    {
        var data = Farm();
        var before = _w.Snapshot();
        using (new FileStream(_w.P(Anchor.Roaming, "Space Farm/options.ini"), FileMode.Open, FileAccess.Read, FileShare.Read))
            Assert.Contains("options.ini", Assert.Throws<GameChangeException>(() => _w.Reset(data)).Message);
        Assert.Equal(before, _w.Snapshot());
    }

    [Fact]
    public void A_file_that_changes_during_the_work_stops_it_and_keeps_the_new_one()
    {
        var data = Farm();
        var last = _w.Scan(data).Groups.SelectMany(g => g.Files).Last().FullPath;
        _w.Ops.OnFirstDelete = () => File.WriteAllText(last, "written by the game just now");
        Assert.True(Assert.Throws<GameChangeException>(() => _w.ClearAll(data)).NothingChanged);
        Assert.Equal("written by the game just now", File.ReadAllText(last));
    }

    [Fact]
    public void A_running_game_stops_it()
    {
        var data = Farm();
        var before = _w.Snapshot();
        _w.Programs.Add(("farm", _w.P(Anchor.Install, "bin/farm.exe")));
        Assert.Contains("running", Assert.Throws<GameChangeException>(() => _w.Reset(data)).Message);
        _w.Programs.Clear();
        _w.File(Anchor.Install, "bin/farm.exe");
        _w.Programs.Add(("farm", null)); // Its path is hidden, but the name is one of the game's.
        Assert.Contains("running", Assert.Throws<GameChangeException>(() => _w.Reset(data)).Message);
        Assert.Equal(before.Count + 1, _w.Snapshot().Count);
        _w.Programs.Clear();
        _w.Programs.Add(("notepad", null));
        _w.Programs.Add(("other", _w.P(Anchor.Install, "").TrimEnd('/', '\\') + " 2/other.exe"));
        _w.Reset(data);
    }

    [Fact]
    public void A_folder_swapped_for_a_link_after_the_scan_is_refused()
    {
        var data = Farm();
        var family = _w.File(Anchor.Documents, "Family/options.ini", "photo");
        var scan = _w.Scan(data);
        var dir = _w.P(Anchor.Roaming, "Space Farm");
        Directory.Move(dir, dir + " old");
        ScanTests.Link(dir, Path.GetDirectoryName(family)!);
        Assert.Throws<GameChangeException>(() => _w.Changer.Clear(_w.Game, scan, scan.Settings.ToList(), _w.Scanner(data).GuardFor(_w.Game), BackupReason.ResetSettings));
        Assert.Equal("photo", File.ReadAllText(family));
        Directory.Delete(dir);
    }

    [Fact]
    public void Read_only_files_work_both_ways()
    {
        var data = Farm();
        var ini = _w.P(Anchor.Roaming, "Space Farm/options.ini");
        File.SetAttributes(ini, FileAttributes.ReadOnly);
        var r = _w.Reset(data);
        Assert.False(File.Exists(ini));
        _w.Restore(r.Backup, data);
        Assert.True(File.GetAttributes(ini).HasFlag(FileAttributes.ReadOnly));
        _w.Restore(r.Backup, data);
        _w.Backups.Delete(r.Backup.Id);
    }

    [Fact]
    public void A_damaged_backup_is_not_restored()
    {
        var data = Farm();
        var r = _w.Reset(data);
        var after = _w.Snapshot();
        var stored = _w.Backups.StoredFile(r.Backup.Id, r.Backup.Files[0].Path);
        File.WriteAllText(stored, new string('?', (int)r.Backup.Files[0].Size));
        Assert.Contains("damaged", Assert.Throws<GameChangeException>(() => _w.Restore(r.Backup, data)).Message);
        Assert.Equal(after, _w.Snapshot());
    }

    [Theory]
    [InlineData(1)]
    [InlineData(2)]
    public void A_failed_restore_puts_the_newer_files_back(int at)
    {
        var data = Farm();
        var r = _w.Reset(data);
        _w.File(Anchor.Roaming, "Space Farm/options.ini", "new");
        var before = _w.Snapshot();
        _w.Ops.FailMoveAt = at;
        Assert.True(Assert.Throws<GameChangeException>(() => _w.Restore(r.Backup, data)).NothingChanged);
        Assert.Equal(before, _w.Snapshot());
        Assert.Single(_w.Backups.List());
    }

    [Fact]
    public void A_backup_file_edited_to_point_elsewhere_is_refused()
    {
        var data = Farm();
        var r = _w.Reset(data);
        foreach (var bad in new[] { new DataPath(Anchor.Roaming, "../../evil.txt"), new DataPath(Anchor.Roaming, "Microsoft/Windows/Start Menu/Programs/Startup/evil.ini"), new DataPath(Anchor.Documents, "/evil") })
        {
            var b = r.Backup with { Files = [r.Backup.Files[0] with { Path = bad }] };
            var stored = Path.GetFullPath(_w.Backups.StoredFile(b.Id, bad));
            Directory.CreateDirectory(Path.GetDirectoryName(stored)!);
            File.Copy(_w.Backups.StoredFile(b.Id, r.Backup.Files[0].Path), stored, true);
            var before = _w.Snapshot();
            Assert.Throws<GameChangeException>(() => _w.Restore(b, data));
            Assert.Equal(before, _w.Snapshot());
        }
    }

    [Theory]
    [InlineData("..")]
    [InlineData("../..")]
    [InlineData("")]
    [InlineData("a/b")]
    public void Deleting_a_backup_only_takes_a_backup(string id)
    {
        Assert.ThrowsAny<Exception>(() => _w.Backups.Delete(id));
        Assert.True(Directory.Exists(_w.AppDir));
    }

    [Fact]
    public void Half_made_copies_are_cleaned_up_at_the_next_start()
    {
        var data = Farm();
        var b = _w.Reset(data).Backup with { State = BackupState.Copying };
        _w.Backups.Save(b);
        Assert.Empty(_w.Changer.FindInterrupted());
        Assert.Empty(_w.Backups.List());
    }
}
