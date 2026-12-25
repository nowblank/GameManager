using System.Security;
using GameManager.Core.Paths;
using GameManager.Core.Registry;
using GameManager.Core.Scanning;
using GameManager.Core.Stores;

namespace GameManager.Core.Operations;

/// <summary>A step that couldn't be done, in words for the user.</summary>
public sealed class GameChangeException(string message, bool nothingChanged, Exception? inner = null) : Exception(message, inner)
{
    /// <summary>True when everything is as it was before the user pressed the button.</summary>
    public bool NothingChanged { get; } = nothingChanged;
}

public sealed record ChangeResult(Backup Backup, int Files, int RegistryKeys, IReadOnlyList<string> Notes);

/// <summary>A file to put in place, from a checked source outside the game's folders.</summary>
public sealed record FileToWrite(DataPath Path, string Source, string Sha256, DateTime ModifiedUtc, FileAttributes Attributes);

/// <summary>
/// Makes every change the app offers, always in the same order: check, copy to a backup, verify the copy, and only
/// then change anything. If a step fails, everything already done is put back.
/// </summary>
public sealed class GameChanger(BackupStore backups, IRegistry registry, FileOps ops, IRunningPrograms running, Func<DateTimeOffset>? clock = null)
{
    private const long SpareSpace = 100L * 1024 * 1024;
    private DateTimeOffset Now => (clock ?? (() => DateTimeOffset.Now))();

    private static bool IsExpected(Exception e) =>
        e is IOException or UnauthorizedAccessException or SecurityException or ArgumentException or NotSupportedException or FormatException;

    // ---- Reset settings and Clear everything ----

    public ChangeResult Clear(InstalledGame game, GameScan scan, IReadOnlyList<DataGroup> chosen, PathGuard guard, BackupReason reason)
    {
        if (reason == BackupReason.ResetSettings && chosen.Any(g => g.Kind != DataKind.Settings))
            throw new InvalidOperationException("Reset settings only ever takes settings.");
        StopIfRunning(game);

        var files = chosen.SelectMany(g => g.Files).DistinctBy(f => f.FullPath, PathUtil.Comparer).ToList();
        var keys = chosen.Where(g => g.IsRegistry).Select(g => g.RegistryPath!).Distinct(StringComparer.OrdinalIgnoreCase).ToList();
        // A key inside another chosen key goes with it.
        keys = keys.Where(k => !keys.Any(o => RegistryGuard.IsInside(k, o))).ToList();
        foreach (var f in files) CheckPlace(guard, f.Path.Anchor, f.FullPath);
        foreach (var k in keys) if (RegistryGuard.Check(k) is { } no) throw Refused(k, no);
        files = files.Where(f => File.Exists(f.FullPath)).ToList();
        StopIfInUse(files.Select(f => f.FullPath));

        var backup = MakeBackup(game, scan.Data.Name, scan.Roots, files.Select(f => f.Path).ToList(), keys, reason,
            chosen.Any(g => g.Kind != DataKind.Settings), out var seen);
        if (backup.IsEmpty) throw new GameChangeException("There was nothing left to clear.", true);

        backup = backup with { State = BackupState.Changing };
        SaveInfo(backup, true);
        var removed = new List<BackedUpFile>();
        var removedKeys = new List<BackedUpKey>();
        try
        {
            StopIfRunning(game);
            foreach (var f in backup.Files)
            {
                var full = scan.Roots.Resolve(f.Path)!;
                CheckPlace(guard, f.Path.Anchor, full);
                if (!File.Exists(full)) continue;
                // The game or a cloud sync wrote to it after it was copied, so the backup is already out of date.
                if (Stamp(full) != seen[f.Path]) throw new IOException($"\"{Path.GetFileName(full)}\" changed while the app was working. Close the game and its launcher, then try again.");
                ops.Delete(full);
                removed.Add(f);
            }
            foreach (var k in backup.Registry)
            {
                removedKeys.Add(k); // Noted first: a half-deleted key has to be put back too.
                registry.DeleteTree(k.Path);
            }
        }
        catch (Exception e) when (IsExpected(e) || e is GameChangeException)
        {
            var failed = PutBack(backup, scan.Roots, removed, removedKeys, []);
            throw AfterFailure(e, backup, failed);
        }
        backup = Finish(backup);
        RemoveEmptyFolders(chosen, removed.Select(f => scan.Roots.Resolve(f.Path)!), guard);
        return new ChangeResult(backup, removed.Count, removedKeys.Count, []);
    }

    // ---- Restore backup and Import saves ----

    public ChangeResult Restore(InstalledGame game, Backup backup, GameRoots roots, PathGuard guard)
    {
        var files = new List<FileToWrite>();
        foreach (var f in backup.Files)
        {
            if (!f.Path.IsPlain) throw new GameChangeException("This backup's list of files is damaged, so nothing was restored.", true);
            var stored = backups.StoredFile(backup.Id, f.Path);
            if (!File.Exists(stored) || new FileInfo(stored).Length != f.Size || Guarded(() => FileOps.Hash(stored)) != f.Sha256)
                throw new GameChangeException($"The backup copy of \"{f.Path.Segments[^1]}\" is missing or damaged, so nothing was restored.", true);
            files.Add(new FileToWrite(f.Path, stored, f.Sha256, f.ModifiedUtc, f.Attributes));
        }
        var result = Write(game, backup.DataName, files, backup.Registry, roots, guard, BackupReason.BeforeRestore);
        if (backup.State == BackupState.Changing) backups.Save(backup with { State = BackupState.Done });
        return result;
    }

    /// <summary>Puts files and registry values in place. Files that aren't mentioned are left alone.</summary>
    public ChangeResult Write(InstalledGame game, string dataName, IReadOnlyList<FileToWrite> files, IReadOnlyList<BackedUpKey> keys,
        GameRoots roots, PathGuard guard, BackupReason reason)
    {
        StopIfRunning(game);
        var targets = new Dictionary<string, FileToWrite>(PathUtil.Comparer);
        foreach (var f in files)
        {
            var full = roots.Resolve(f.Path) ?? throw new GameChangeException(
                f.Path.Anchor == Anchor.Install ? "The game's install folder can't be found. Install the game first, then try again." : "One of the files points to a folder that isn't on this PC.", true);
            CheckPlace(guard, f.Path.Anchor, full);
            if (Directory.Exists(full)) throw new GameChangeException($"There's a folder where the file \"{Path.GetFileName(full)}\" should go, so nothing was changed.", true);
            if (!targets.TryAdd(full, f)) throw new GameChangeException("The same file is listed twice, so nothing was changed.", true);
        }
        foreach (var k in keys) if (RegistryGuard.Check(k.Path) is { } no) throw Refused(k.Path, no);
        StopIfInUse(targets.Keys);

        var existing = targets.Where(t => File.Exists(t.Key)).Select(t => t.Value.Path).ToList();
        var oldKeys = keys.Select(k => k.Path).ToList();
        CheckSpace(roots, targets);
        var backup = MakeBackup(game, dataName, roots, existing, oldKeys, reason, true, out var seen) with
        {
            State = BackupState.Changing,
            Added = [.. targets.Where(t => !File.Exists(t.Key)).Select(t => t.Value.Path)],
            AddedKeys = [.. oldKeys.Where(k => registry.Peek(k) == null)],
        };
        SaveInfo(backup, true);

        var replaced = new List<BackedUpFile>();
        var added = new List<string>();
        var touchedKeys = new List<BackedUpKey>();
        var addedKeys = new List<string>();
        try
        {
            foreach (var (full, f) in targets)
            {
                CheckPlace(guard, f.Path.Anchor, full);
                Directory.CreateDirectory(Path.GetDirectoryName(full)!);
                CheckPlace(guard, f.Path.Anchor, full);
                var temp = full + ".gm-" + Guid.NewGuid().ToString("N")[..8];
                try
                {
                    if (ops.CopyChecked(f.Source, temp) != f.Sha256) throw new IOException("A file changed while it was being copied.");
                    File.SetLastWriteTimeUtc(temp, f.ModifiedUtc);
                    var old = backup.Files.FirstOrDefault(b => b.Path == f.Path);
                    // A file that is new or different since the backup isn't in the backup, so it must not be replaced.
                    if (File.Exists(full) && (old == null || Stamp(full) != seen[f.Path]))
                        throw new IOException($"\"{Path.GetFileName(full)}\" changed while the app was working. Close the game and its launcher, then try again.");
                    ops.MoveInto(temp, full);
                    if (old != null) replaced.Add(old); else added.Add(full);
                    SetAttributes(full, f.Attributes);
                }
                finally { if (File.Exists(temp)) File.Delete(temp); }
            }
            foreach (var k in keys)
            {
                if (backup.Registry.FirstOrDefault(b => RegistryGuard.Same(b.Path, k.Path)) is { } old) touchedKeys.Add(old);
                else addedKeys.Add(k.Path);
                registry.Write(k.Path, k.Key);
            }
        }
        catch (Exception e) when (IsExpected(e) || e is GameChangeException)
        {
            foreach (var k in addedKeys.Concat(touchedKeys.Select(t => t.Path))) try { registry.DeleteTree(k); } catch (Exception x) when (IsExpected(x)) { }
            var failed = PutBack(backup, roots, replaced, touchedKeys, added);
            throw AfterFailure(e, backup, failed);
        }
        backup = Finish(backup);
        // Nothing was there before, so there is nothing this backup could bring back.
        if (backup.IsEmpty) try { backups.Delete(backup.Id); } catch (Exception e) when (IsExpected(e)) { }
        return new ChangeResult(backup, targets.Count, keys.Count, []);
    }

    // ---- After a crash or a power cut ----

    /// <summary>Backups whose work never finished. Half-made copies are thrown away: nothing was changed for those.</summary>
    public IReadOnlyList<Backup> FindInterrupted()
    {
        var found = new List<Backup>();
        foreach (var b in backups.List())
        {
            if (b.State == BackupState.Changing) found.Add(b);
            else if (b.State == BackupState.Copying) try { backups.Delete(b.Id); } catch (Exception e) when (IsExpected(e)) { }
        }
        return found;
    }

    /// <summary>Puts everything back to how it was before the interrupted step.</summary>
    public ChangeResult UndoInterrupted(InstalledGame game, Backup backup, GameRoots roots, PathGuard guard)
    {
        StopIfRunning(game);
        // Files the step had added aren't removed: they are whole, and deleting is never the safer guess.
        return Restore(game, backup, roots, guard);
    }

    public void AcceptInterrupted(Backup backup) => backups.Save(backup with { State = BackupState.Done });

    // ---- Parts ----

    private void StopIfRunning(InstalledGame game)
    {
        if (running.FindFor(game) is { } name)
            throw new GameChangeException($"{game.Name} is still running ({name}). Close it, then try again.", true);
    }

    private void StopIfInUse(IEnumerable<string> files)
    {
        foreach (var f in files)
        {
            bool busy;
            try { busy = File.Exists(f) && ops.IsInUse(f); }
            catch (UnauthorizedAccessException) { throw new GameChangeException($"Windows doesn't let the app open \"{Path.GetFileName(f)}\". Nothing was changed.", true); }
            if (busy) throw new GameChangeException($"Another program is using \"{Path.GetFileName(f)}\". Close the game and its launcher, then try again. Nothing was changed.", true);
        }
    }

    private static void CheckPlace(PathGuard guard, Anchor anchor, string full)
    {
        if (guard.Check(anchor, full) is { } no) throw Refused(full, no);
    }

    private static GameChangeException Refused(string place, string reason) => new($"The app won't touch {place}, because {reason}. Nothing was changed.", true);

    private static (long, DateTime) Stamp(string file) => (new FileInfo(file).Length, File.GetLastWriteTimeUtc(file));

    private static T Guarded<T>(Func<T> read)
    {
        try { return read(); }
        catch (Exception e) when (IsExpected(e)) { throw new GameChangeException($"The backup couldn't be read, so nothing was changed. ({e.Message})", true, e); }
    }

    private void CheckSpace(GameRoots roots, Dictionary<string, FileToWrite> targets)
    {
        foreach (var g in targets.GroupBy(t => t.Value.Path.Anchor))
        {
            var need = g.Sum(t => new FileInfo(t.Value.Source).Length);
            if (roots.For(g.Key) is { } root && ops.FreeSpace(root) < need + SpareSpace)
                throw new GameChangeException($"There isn't enough free space. {PathUtil.FormatSize(need)} is needed. Nothing was changed.", true);
        }
    }

    private Backup MakeBackup(InstalledGame game, string dataName, GameRoots roots, List<DataPath> files, List<string> keys, BackupReason reason,
        bool includesSaves, out Dictionary<DataPath, (long, DateTime)> seen)
    {
        seen = [];
        var backup = new Backup
        {
            Id = BackupStore.NewId(game.Name, reason, Now), GameKey = game.Key, GameName = game.Name, DataName = dataName,
            InstallDir = game.InstallDir, Reason = reason, Created = Now, State = BackupState.Copying, IncludesSaves = includesSaves,
        };
        try
        {
            Directory.CreateDirectory(backups.Folder);
            var need = files.Sum(f => new FileInfo(roots.Resolve(f)!).Length);
            if (ops.FreeSpace(backups.Folder) < need + SpareSpace)
                throw new GameChangeException($"There isn't enough free space for the backup, which needs {PathUtil.FormatSize(need)}. Nothing was changed.", true);
            SaveInfo(backup, false);
            foreach (var f in files)
            {
                var full = roots.Resolve(f)!;
                var stamp = Stamp(full);
                var attributes = File.GetAttributes(full) & (FileAttributes.ReadOnly | FileAttributes.Hidden);
                var sha = ops.CopyChecked(full, backups.StoredFile(backup.Id, f));
                if (Stamp(full) != stamp) throw new IOException($"\"{Path.GetFileName(full)}\" changed while it was being copied.");
                seen[f] = stamp;
                backup.Files.Add(new BackedUpFile(f, stamp.Item1, sha, stamp.Item2, attributes));
            }
            foreach (var k in keys)
                if (registry.Read(k) is { } key) backup.Registry.Add(new BackedUpKey(k, key));
            return backup;
        }
        catch (Exception e) when (IsExpected(e) || e is GameChangeException)
        {
            try { if (Directory.Exists(backups.FolderOf(backup.Id))) backups.Delete(backup.Id); } catch (Exception x) when (IsExpected(x)) { }
            if (e is GameChangeException) throw;
            throw new GameChangeException($"The backup couldn't be made, so nothing was changed. ({e.Message})", true, e);
        }
    }

    private void SaveInfo(Backup backup, bool nothingChangedYet)
    {
        try { backups.Save(backup); }
        catch (Exception e) when (IsExpected(e) && nothingChangedYet)
        { throw new GameChangeException($"The backup couldn't be finished, so nothing was changed. ({e.Message})", true, e); }
    }

    private Backup Finish(Backup backup)
    {
        backup = backup with { State = BackupState.Done };
        // The work itself is complete. If only this note fails, the app will ask about it at the next start.
        try { backups.Save(backup); } catch (Exception e) when (IsExpected(e)) { }
        return backup;
    }

    /// <summary>Undoes a half-done change. Returns the names of anything that couldn't be put back.</summary>
    private List<string> PutBack(Backup backup, GameRoots roots, List<BackedUpFile> files, List<BackedUpKey> keys, List<string> added)
    {
        var failed = new List<string>();
        foreach (var a in added)
            try { if (File.Exists(a)) ops.Delete(a); }
            catch (Exception e) when (IsExpected(e)) { failed.Add(Path.GetFileName(a)); }
        foreach (var f in files)
        {
            var full = roots.Resolve(f.Path)!;
            var temp = full + ".gm-" + Guid.NewGuid().ToString("N")[..8];
            try
            {
                ops.CopyChecked(backups.StoredFile(backup.Id, f.Path), temp);
                File.SetLastWriteTimeUtc(temp, f.ModifiedUtc);
                ops.MoveInto(temp, full);
                SetAttributes(full, f.Attributes);
            }
            catch (Exception e) when (IsExpected(e))
            {
                failed.Add(Path.GetFileName(full));
                try { File.Delete(temp); } catch (Exception x) when (IsExpected(x)) { }
            }
        }
        foreach (var k in keys)
            try { registry.Write(k.Path, k.Key); }
            catch (Exception e) when (IsExpected(e)) { failed.Add(k.Path); }
        return failed;
    }

    private GameChangeException AfterFailure(Exception cause, Backup backup, List<string> failed)
    {
        var why = cause is UnauthorizedAccessException ? "Windows didn't allow it. The files may need administrator rights." : cause.Message;
        if (failed.Count > 0)
            return new GameChangeException($"It stopped partway: {why} These couldn't be put back: {string.Join(", ", failed.Take(5))}. They are safe in the backup, so press Restore on it to try again.", false, cause);
        try { backups.Delete(backup.Id); } catch (Exception e) when (IsExpected(e)) { AcceptQuietly(backup); }
        return new GameChangeException($"It didn't work, and everything was put back as it was. {why}", true, cause);
    }

    private void AcceptQuietly(Backup backup)
    {
        try { AcceptInterrupted(backup); } catch (Exception e) when (IsExpected(e)) { }
    }

    private static void SetAttributes(string file, FileAttributes wanted)
    {
        if (wanted == 0) return;
        try { File.SetAttributes(file, File.GetAttributes(file) | wanted); }
        catch (Exception e) when (IsExpected(e)) { }
    }

    private static void RemoveEmptyFolders(IReadOnlyList<DataGroup> groups, IEnumerable<string> removed, PathGuard guard)
    {
        // Folders inside the game's own install stay, even empty: the game may count on them being there.
        var tops = groups.Where(g => g.Folder != null && g.Anchor is not (Anchor.Install or Anchor.Steam)).Select(g => (g.Folder!, g.Anchor)).Distinct().ToList();
        foreach (var file in removed)
        {
            var top = tops.Where(t => PathUtil.IsInside(file, t.Item1)).OrderBy(t => t.Item1.Length).FirstOrDefault();
            if (top.Item1 == null) continue;
            var dir = Path.GetDirectoryName(file);
            while (dir != null && PathUtil.IsSameOrInside(dir, top.Item1) && guard.Check(top.Anchor, dir) == null)
            {
                // Directory.Delete without "recursive" refuses a folder that still holds anything.
                try { if (Directory.Exists(dir)) Directory.Delete(dir); }
                catch (Exception e) when (IsExpected(e)) { break; }
                dir = Path.GetDirectoryName(dir);
            }
        }
    }
}
