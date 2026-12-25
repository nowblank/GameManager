using System.IO.Compression;
using System.Security.Cryptography;
using System.Text.Json;
using System.Text.Json.Serialization;
using GameManager.Core.Data;
using GameManager.Core.Paths;
using GameManager.Core.Registry;
using GameManager.Core.Scanning;
using GameManager.Core.Stores;

namespace GameManager.Core.Operations;

/// <summary>What an exported file says about itself. It holds no full path from the PC it came from.</summary>
public sealed record SavePackInfo(int Version, string Game, string Store, DateTimeOffset Created, List<BackedUpFile> Files, List<BackedUpKey> Registry);

/// <summary>A save file that was opened and checked, but not yet put in place.</summary>
public sealed class ImportPreview : IDisposable
{
    public required SavePackInfo Info { get; init; }
    public required IReadOnlyList<FileToWrite> Files { get; init; }
    public required IReadOnlyList<BackedUpKey> Registry { get; init; }
    public required IReadOnlyList<SkippedPlace> LeftOut { get; init; }
    public required IReadOnlyList<string> Replaces { get; init; }
    /// <summary>True when the saves were moved to this PC's account folder.</summary>
    public required bool MovedToThisAccount { get; init; }
    public required string Staging { get; init; }

    public void Dispose()
    {
        try { if (Directory.Exists(Staging)) Directory.Delete(Staging, true); }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException) { }
    }
}

/// <summary>Packs a game's saves into one .zip file, and reads such a file back with care.</summary>
public sealed class SavePack(IRegistry registry, FileOps ops, string stagingFolder)
{
    private const string InfoName = "game-manager-saves.json";
    private const int MaxFiles = 100_000;
    private const long MaxInfoSize = 64L * 1024 * 1024;
    private const long MaxTotal = 50L * 1024 * 1024 * 1024;
    private static readonly JsonSerializerOptions Json = new() { WriteIndented = true, Converters = { new JsonStringEnumConverter() } };

    /// <summary>Programs and scripts never belong in a save, so they are never taken from someone's file.</summary>
    private static readonly HashSet<string> ProgramTypes = new(StringComparer.OrdinalIgnoreCase)
    {
        ".exe", ".dll", ".com", ".scr", ".pif", ".bat", ".cmd", ".ps1", ".psm1", ".vbs", ".vbe", ".js", ".jse", ".wsf", ".wsh", ".hta",
        ".msi", ".msp", ".lnk", ".url", ".reg", ".cpl", ".sys", ".ocx", ".drv", ".jar", ".asi", ".chm", ".inf", ".scf",
    };

    public int Export(InstalledGame game, GameScan scan, IReadOnlyList<DataGroup> chosen, PathGuard guard, string targetZip)
    {
        var temp = targetZip + ".part";
        try
        {
            var info = new SavePackInfo(1, scan.Data.Name, game.Store.ToString(), DateTimeOffset.UtcNow, [], []);
            using (var stream = new FileStream(temp, FileMode.Create, FileAccess.ReadWrite))
            using (var zip = new ZipArchive(stream, ZipArchiveMode.Create))
            {
                foreach (var f in chosen.SelectMany(g => g.Files).DistinctBy(f => f.Path))
                {
                    if (guard.Check(f.Path.Anchor, f.FullPath) is { } no) throw new GameChangeException($"The app won't read {f.FullPath}, because {no}.", true);
                    if (!File.Exists(f.FullPath)) continue;
                    var (sha, size) = AddFile(zip, f);
                    info.Files.Add(new BackedUpFile(f.Path, size, sha, File.GetLastWriteTimeUtc(f.FullPath), 0));
                }
                foreach (var g in chosen.Where(g => g.IsRegistry))
                    if (registry.Read(g.RegistryPath!) is { } key) info.Registry.Add(new BackedUpKey(g.RegistryPath!, key));
                if (info.Files.Count + info.Registry.Count == 0) throw new GameChangeException("There are no saves to export.", true);
                using var s = zip.CreateEntry(InfoName).Open();
                JsonSerializer.Serialize(s, info, Json);
            }
            File.Move(temp, targetZip, true);
            return info.Files.Count + info.Registry.Count;
        }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException)
        {
            throw new GameChangeException($"The saves couldn't be exported. If the game is open, close it and try again. ({e.Message})", true, e);
        }
        finally { try { File.Delete(temp); } catch (Exception e) when (e is IOException or UnauthorizedAccessException) { } }
    }

    /// <summary>Removes unpacked files that a crash left behind.</summary>
    public void CleanUp()
    {
        if (!Directory.Exists(stagingFolder)) return;
        foreach (var d in Directory.EnumerateDirectories(stagingFolder, "import-*"))
            try { Directory.Delete(d, true); } catch (Exception e) when (e is IOException or UnauthorizedAccessException) { }
    }

    private static string EntryName(DataPath path) => $"files/{path.Anchor}/{string.Join('/', path.Segments)}";

    private static (string Sha, long Size) AddFile(ZipArchive zip, FoundFile file)
    {
        var entry = zip.CreateEntry(EntryName(file.Path), CompressionLevel.Optimal);
        using var from = new FileStream(file.FullPath, FileMode.Open, FileAccess.Read, FileShare.Read);
        using var to = entry.Open();
        return CopyHashed(from, to, long.MaxValue);
    }

    private static (string, long) CopyHashed(Stream from, Stream to, long limit)
    {
        using var sha = IncrementalHash.CreateHash(HashAlgorithmName.SHA256);
        var buffer = new byte[128 * 1024];
        long total = 0;
        int n;
        while ((n = from.Read(buffer)) > 0)
        {
            if ((total += n) > limit) throw new InvalidDataException("A file inside is larger than it says it is.");
            sha.AppendData(buffer, 0, n);
            to.Write(buffer, 0, n);
        }
        return (Convert.ToHexString(sha.GetHashAndReset()), total);
    }

    /// <summary>Opens and checks a save file. Changes nothing in the game's folders.</summary>
    public ImportPreview Open(string zipFile, InstalledGame game, GameData data, GameScanner scanner)
    {
        var staging = Path.Combine(stagingFolder, "import-" + Guid.NewGuid().ToString("N"));
        try { return OpenInto(staging, zipFile, game, data, scanner); }
        catch (Exception e)
        {
            try { if (Directory.Exists(staging)) Directory.Delete(staging, true); } catch (Exception x) when (x is IOException or UnauthorizedAccessException) { }
            if (e is InvalidDataException or JsonException or NotSupportedException or ArgumentException or FormatException)
                throw new GameChangeException($"This file can't be used. Pick a .zip that was made with Export saves. ({e.Message})", true, e);
            if (e is IOException or UnauthorizedAccessException)
                throw new GameChangeException($"The file couldn't be read. ({e.Message})", true, e);
            throw;
        }
    }

    private ImportPreview OpenInto(string staging, string zipFile, InstalledGame game, GameData data, GameScanner scanner)
    {
        using var zip = ZipFile.OpenRead(zipFile);
        if (zip.Entries.Count > MaxFiles) throw new InvalidDataException("It holds far too many files.");
        var infoEntry = zip.GetEntry(InfoName) ?? throw new InvalidDataException("It wasn't made by Game Manager.");
        if (infoEntry.Length > MaxInfoSize) throw new InvalidDataException("Its description is too large.");
        SavePackInfo info;
        using (var s = infoEntry.Open())
        using (var limited = new MemoryStream())
        {
            CopyHashed(s, limited, MaxInfoSize);
            limited.Position = 0;
            info = JsonSerializer.Deserialize<SavePackInfo>(limited, Json) ?? throw new InvalidDataException("Its description is empty.");
        }
        if (info.Version != 1) throw new GameChangeException("This file was made by a newer version of Game Manager. Update the app first.", true);
        if (info.Files == null || info.Registry == null || info.Game == null) throw new InvalidDataException("Its description is incomplete.");
        if (info.Game != data.Name) throw new GameChangeException($"This file holds saves for \"{info.Game}\", not for \"{data.Name}\". Open that game's page to import it.", true);

        var entries = zip.Entries.GroupBy(e => e.FullName, StringComparer.OrdinalIgnoreCase).ToDictionary(g => g.Key, g => g.Count() == 1 ? g.First() : null, StringComparer.OrdinalIgnoreCase);
        var roots = scanner.RootsFor(game);
        var guard = scanner.GuardFor(game);
        var templates = scanner.Templates(game, data).Where(t => t.Template != null).Select(t => (t.Entry, Template: t.Template!)).ToList();
        var leftOut = new List<SkippedPlace>();
        var files = new List<FileToWrite>();
        var replaces = new List<string>();
        var targets = new HashSet<string>(PathUtil.Comparer);
        var moved = false;
        long total = 0;
        Directory.CreateDirectory(staging);
        if (info.Files.Any(f => f?.Path?.Relative == null || f.Sha256 == null || f.Size < 0) || info.Files.Sum(f => (decimal)f.Size) > MaxTotal) throw new InvalidDataException("Its sizes don't add up.");
        if (ops.FreeSpace(staging) < info.Files.Sum(f => f.Size) + 100L * 1024 * 1024) throw new GameChangeException("There isn't enough free space to unpack these saves.", true);

        foreach (var f in info.Files)
        {
            var shown = f.Path.Relative;
            void Skip(string why) => leftOut.Add(new(shown, why));
            if (!Enum.IsDefined(f.Path.Anchor) || !f.Path.IsPlain) { Skip("its path isn't a plain one"); continue; }
            if (ProgramTypes.Contains(Path.GetExtension(f.Path.Segments[^1]))) { Skip("it's a program or script, not a save"); continue; }
            var cover = templates.Where(t => t.Template.Covers(f.Path) && (t.Entry.Tags != Tags.Settings || f.Path.Anchor != Anchor.Install)).ToList();
            if (cover.Count == 0) { Skip("this game doesn't keep saves there"); continue; }

            var path = f.Path;
            foreach (var (_, template) in cover)
                if (ToThisAccount(template, path, roots) is { } mine) { path = mine; moved = true; break; }
            if (roots.Resolve(path) is not { } full) { Skip("the folder it belongs in isn't on this PC"); continue; }
            if (guard.Check(path.Anchor, full) is { } no) { Skip(no); continue; }
            if (!targets.Add(full)) { Skip("it's in there twice"); continue; }

            if (!entries.TryGetValue(EntryName(f.Path), out var entry) || entry == null || entry.Length != f.Size) throw new InvalidDataException("A save inside is missing or damaged.");
            var stored = Path.Combine(staging, files.Count.ToString());
            using (var from = entry.Open())
            using (var to = new FileStream(stored, FileMode.CreateNew, FileAccess.Write))
            {
                var (sha, size) = CopyHashed(from, to, f.Size);
                if (sha != f.Sha256 || size != f.Size) throw new InvalidDataException("A save inside is damaged.");
                total += size;
            }
            files.Add(new FileToWrite(path, stored, f.Sha256, Sensible(f.ModifiedUtc), 0));
            if (File.Exists(full)) replaces.Add(full);
        }

        var keys = new List<BackedUpKey>();
        foreach (var k in info.Registry)
        {
            if (k?.Path == null || k.Key == null) throw new InvalidDataException("Its description is incomplete.");
            var allowed = data.Registry.Any(r => r.Tags != Tags.Settings && (r.Stores == null || r.Stores.Any(s => game.Store.Matches(s))) && RegistryGuard.Same(r.Path, k.Path));
            if (!allowed) leftOut.Add(new(k.Path, "this game doesn't keep saves there"));
            else if (RegistryGuard.Check(k.Path) is { } no) leftOut.Add(new(k.Path, no));
            else if (!IsPlainKey(k.Key, 0)) leftOut.Add(new(k.Path, "it's written in a way this app doesn't use"));
            else keys.Add(k);
        }
        if (files.Count + keys.Count == 0) throw new GameChangeException("Nothing in this file can be used for this game." + (leftOut.Count > 0 ? $" ({leftOut[0].Reason}.)" : ""), true);
        return new ImportPreview { Info = info, Files = files, Registry = keys, LeftOut = leftOut, Replaces = replaces, MovedToThisAccount = moved, Staging = staging };
    }

    private static DateTime Sensible(DateTime t) => t.Year is >= 1990 and < 2200 ? DateTime.SpecifyKind(t, DateTimeKind.Utc) : DateTime.UtcNow;

    private static bool IsPlainKey(RegKey key, int depth) =>
        depth < 32 && key.Values != null && key.Keys != null
        && key.Values.All(v => v is { Name: not null, Data: not null } && Enum.IsDefined(v.Kind))
        && key.Keys.All(k => k is { Name.Length: > 0 } && k.Name.IndexOfAny(['/', '\\', '\0']) < 0 && IsPlainKey(k, depth + 1));

    /// <summary>
    /// Many games keep saves in a folder named after the account number. If the number in the file isn't on this
    /// PC and exactly one other is, the save goes there. With several, it isn't guessed.
    /// </summary>
    private static DataPath? ToThisAccount(PathTemplate template, DataPath path, GameRoots roots)
    {
        var at = template.UserIdSegment(path);
        if (at < 0 || at >= path.Segments.Length - 1 || roots.For(path.Anchor) is not { } root) return null;
        var parent = Path.Combine([PathUtil.Trim(root), .. path.Segments[..at]]);
        if (!Directory.Exists(parent) || Directory.Exists(Path.Combine(parent, path.Segments[at]))) return null;
        var mine = new DirectoryInfo(parent).EnumerateDirectories()
            .Where(d => !PathUtil.IsLink(d) && d.Name.Length >= 5 && d.Name.Count(char.IsAsciiDigit) >= 5).Select(d => d.Name)
            .Where(n => template.UserIdSegment(With(n)) == at).Take(2).ToList();
        return mine.Count == 1 ? With(mine[0]) : null;

        DataPath With(string id)
        {
            var parts = path.Segments;
            parts[at] = id;
            return path with { Relative = string.Join('/', parts) };
        }
    }
}
