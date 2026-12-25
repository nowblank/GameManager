using System.Text.Json;
using System.Text.Json.Serialization;
using GameManager.Core.Paths;
using GameManager.Core.Registry;

namespace GameManager.Core.Operations;

public enum BackupReason { ResetSettings, ClearEverything, BeforeImport, BeforeRestore }

/// <summary>How far the work behind a backup got, so an interruption can be noticed and undone.</summary>
public enum BackupState
{
    /// <summary>Still copying. Nothing on the PC has been changed yet.</summary>
    Copying,
    /// <summary>The copy is complete and the app was changing files. If the app starts and finds this, it was interrupted.</summary>
    Changing,
    Done,
}

public sealed record BackedUpFile(DataPath Path, long Size, string Sha256, DateTime ModifiedUtc, FileAttributes Attributes);

public sealed record BackedUpKey(string Path, RegKey Key);

public sealed record Backup
{
    public int Version { get; init; } = 1;
    public required string Id { get; init; }
    public required string GameKey { get; init; }
    public required string GameName { get; init; }
    public required string DataName { get; init; }
    public string? InstallDir { get; init; }
    public required BackupReason Reason { get; init; }
    public required DateTimeOffset Created { get; init; }
    public BackupState State { get; init; }
    public bool IncludesSaves { get; init; }
    public List<BackedUpFile> Files { get; init; } = [];
    public List<BackedUpKey> Registry { get; init; } = [];
    /// <summary>Files an import or restore was adding that weren't there before.</summary>
    public List<DataPath> Added { get; init; } = [];
    public List<string> AddedKeys { get; init; } = [];

    [JsonIgnore] public long Size => Files.Sum(f => f.Size);
    [JsonIgnore] public bool IsEmpty => Files.Count == 0 && Registry.Count == 0;
}

/// <summary>The backups folder. Each backup is an ordinary folder that can be opened and read without this app.</summary>
public sealed class BackupStore(string folder)
{
    private static readonly JsonSerializerOptions Json = new() { WriteIndented = true, Converters = { new JsonStringEnumConverter() } };

    public string Folder => folder;
    public string FolderOf(string id) => Path.Combine(folder, id);
    private string InfoOf(string id) => Path.Combine(FolderOf(id), "backup.json");

    public string StoredFile(string id, DataPath path) => Path.Combine([FolderOf(id), "files", path.Anchor.ToString(), .. path.Segments]);

    public static string NewId(string gameName, BackupReason reason, DateTimeOffset now)
    {
        var name = new string([.. gameName.Select(c => char.IsAsciiLetterOrDigit(c) ? c : '-')]);
        while (name.Contains("--")) name = name.Replace("--", "-");
        name = name.Trim('-');
        if (name.Length > 40) name = name[..40].Trim('-');
        return $"{now.ToLocalTime():yyyy-MM-dd_HH-mm-ss}_{(name.Length == 0 ? "game" : name)}_{reason}_{Guid.NewGuid().ToString("N")[..4]}";
    }

    public void Save(Backup backup)
    {
        Directory.CreateDirectory(FolderOf(backup.Id));
        var temp = InfoOf(backup.Id) + ".new";
        using (var f = new FileStream(temp, FileMode.Create, FileAccess.Write))
        {
            JsonSerializer.Serialize(f, backup, Json);
            f.Flush(true);
        }
        File.Move(temp, InfoOf(backup.Id), true);
    }

    public IReadOnlyList<Backup> List()
    {
        var list = new List<Backup>();
        if (!Directory.Exists(folder)) return list;
        foreach (var dir in Directory.EnumerateDirectories(folder))
        {
            try
            {
                var info = Path.Combine(dir, "backup.json");
                if (!File.Exists(info)) continue;
                var b = JsonSerializer.Deserialize<Backup>(File.ReadAllText(info), Json);
                if (b is { Version: 1 } && b.Id == Path.GetFileName(dir)) list.Add(b);
            }
            catch (Exception e) when (e is IOException or JsonException or UnauthorizedAccessException) { }
        }
        return [.. list.OrderByDescending(b => b.Created)];
    }

    /// <summary>Removes one backup for good. Only ever deletes a folder directly inside the backups folder.</summary>
    public void Delete(string id)
    {
        if (!PathUtil.IsPlainName(id)) throw new ArgumentException("Not a backup.", nameof(id));
        var dir = new DirectoryInfo(FolderOf(id));
        if (!dir.Exists) return;
        if (PathUtil.IsLink(dir) || !File.Exists(InfoOf(id))) throw new IOException("This isn't a backup made by the app.");
        foreach (var f in dir.EnumerateFiles("*", SearchOption.AllDirectories))
            if (f.IsReadOnly) f.IsReadOnly = false;
        dir.Delete(true);
    }
}
