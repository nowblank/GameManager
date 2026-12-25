using System.Diagnostics;
using System.Text.Json;
using Avalonia.Controls;
using Avalonia.Platform.Storage;
using GameManager.Core.Data;
using GameManager.Core.Operations;
using GameManager.Core.Paths;
using GameManager.Core.Registry;
using GameManager.Core.Stores;

namespace GameManager.App;

public sealed record ManualGame(string Id, string Name, string Folder);

public sealed record AppSettings
{
    /// <summary>Games the user matched by hand, from the game's key to its name in the location list.</summary>
    public Dictionary<string, string> Matches { get; init; } = [];
    public List<ManualGame> Added { get; init; } = [];
}

/// <summary>Everything the windows need from the PC. Tests build one around a made-up PC.</summary>
public sealed class AppHost
{
    public required KnownFolders Folders { get; init; }
    public required IRegistry Registry { get; init; }
    public required IRunningPrograms Running { get; init; }
    public required Func<IEnumerable<string>> Drives { get; init; }
    public required string DataDir { get; init; }
    public required CatalogStore Lists { get; init; }
    public FileOps Ops { get; init; } = new();
    public IPicker Picker { get; set; } = new NoPicker();

    public BackupStore Backups => field ??= new BackupStore(Path.Combine(DataDir, "Backups"));
    public GameChanger Changer => field ??= new GameChanger(Backups, Registry, Ops, Running);
    public SavePack Packs => field ??= new SavePack(Registry, Ops, Path.Combine(DataDir, "Temp"));

    public static AppHost ForThisPc()
    {
        var folders = KnownFolders.FromWindows();
        var data = Path.Combine(folders.Local, "GameManager");
        var http = new HttpClient { Timeout = TimeSpan.FromMinutes(5) };
        http.DefaultRequestHeaders.UserAgent.ParseAdd("GameManager/0.1");
        return new AppHost
        {
            Folders = folders,
            Registry = OperatingSystem.IsWindows() ? new WindowsRegistry() : new MemoryRegistry(),
            Running = new RunningPrograms(),
            Drives = StoreFinder.FixedDrives,
            DataDir = data,
            Lists = new CatalogStore(Path.Combine(data, "Locations"), http),
        };
    }

    private string SettingsFile => Path.Combine(DataDir, "settings.json");

    public AppSettings LoadSettings()
    {
        try { return File.Exists(SettingsFile) ? JsonSerializer.Deserialize<AppSettings>(File.ReadAllText(SettingsFile)) ?? new() : new(); }
        catch (Exception e) when (e is IOException or JsonException or UnauthorizedAccessException) { return new(); }
    }

    public void SaveSettings(AppSettings settings)
    {
        Directory.CreateDirectory(DataDir);
        File.WriteAllText(SettingsFile + ".new", JsonSerializer.Serialize(settings, new JsonSerializerOptions { WriteIndented = true }));
        File.Move(SettingsFile + ".new", SettingsFile, true);
    }

    public static void OpenFolder(string folder)
    {
        if (OperatingSystem.IsWindows() && Directory.Exists(folder))
            Process.Start(new ProcessStartInfo("explorer.exe", $"\"{folder}\"") { UseShellExecute = false })?.Dispose();
    }

    public static void OpenWeb(string url)
    {
        if (OperatingSystem.IsWindows() && url.StartsWith("https://", StringComparison.Ordinal))
            Process.Start(new ProcessStartInfo(url) { UseShellExecute = true })?.Dispose();
    }
}

public interface IPicker
{
    Task<string?> PickFolder(string title);
    Task<string?> PickSaveFile(string title, string suggestedName);
    Task<string?> PickOpenFile(string title);
}

public sealed class NoPicker : IPicker
{
    public Task<string?> PickFolder(string title) => Task.FromResult<string?>(null);
    public Task<string?> PickSaveFile(string title, string suggestedName) => Task.FromResult<string?>(null);
    public Task<string?> PickOpenFile(string title) => Task.FromResult<string?>(null);
}

public sealed class WindowPicker(TopLevel window) : IPicker
{
    private static readonly FilePickerFileType Zip = new("Exported saves") { Patterns = ["*.zip"] };

    public async Task<string?> PickFolder(string title) =>
        (await window.StorageProvider.OpenFolderPickerAsync(new FolderPickerOpenOptions { Title = title })).FirstOrDefault()?.TryGetLocalPath();

    public async Task<string?> PickSaveFile(string title, string suggestedName) =>
        (await window.StorageProvider.SaveFilePickerAsync(new FilePickerSaveOptions
        { Title = title, SuggestedFileName = suggestedName, DefaultExtension = "zip", FileTypeChoices = [Zip], ShowOverwritePrompt = true }))?.TryGetLocalPath();

    public async Task<string?> PickOpenFile(string title) =>
        (await window.StorageProvider.OpenFilePickerAsync(new FilePickerOpenOptions { Title = title, FileTypeFilter = [Zip] })).FirstOrDefault()?.TryGetLocalPath();
}
