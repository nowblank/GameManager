using GameManager.Core.Operations;
using GameManager.Core.Paths;
using GameManager.Core.Scanning;

namespace GameManager.App.ViewModels;

/// <summary>How things are called on screen.</summary>
public static class Words
{
    public static string Files(int n) => n == 1 ? "1 file" : $"{n:N0} files";

    public static string Amount(int files, int values, long size)
    {
        var parts = new List<string>();
        if (files > 0) parts.Add($"{Files(files)}, {PathUtil.FormatSize(size)}");
        if (values > 0) parts.Add(values == 1 ? "1 registry value" : $"{values:N0} registry values");
        return parts.Count == 0 ? "nothing" : string.Join(" and ", parts);
    }

    public static string Amount(IEnumerable<DataGroup> groups)
    {
        var list = groups.ToList();
        return Amount(list.Sum(g => g.Files.Count), list.Sum(g => g.RegistryValues), list.Sum(g => g.Size));
    }

    public static string Kind(DataKind kind) => kind switch
    {
        DataKind.Settings => "Settings",
        DataKind.Save => "Saves",
        DataKind.Mixed => "Settings and saves together",
        DataKind.Unknown => "Not labelled",
        _ => "Looks like a save",
    };

    public static string Date(DateTimeOffset d) => d.ToLocalTime().ToString("d MMM yyyy, HH:mm");

    public static string Reason(Backup b) => b.Reason switch
    {
        BackupReason.ResetSettings => "Before Reset settings",
        BackupReason.ClearEverything => "Before Clear everything",
        BackupReason.BeforeImport => "Before importing saves",
        _ => "Before restoring a backup",
    };

    /// <summary>The place as people know it from File Explorer.</summary>
    public static string Place(DataGroup g) => g.RegistryPath?.Replace('/', '\\') ?? (g.Files.Count == 1 ? g.Files[0].FullPath : g.Folder) ?? g.Location;
}
