using GameManager.Core.Data;
using GameManager.Core.Paths;

namespace GameManager.Core.Stores;

/// <summary>A pretend game with made-up files, so every button can be tried with nothing real at stake.</summary>
public static class PracticeGame
{
    private const string FolderName = "Game Manager Practice Game";

    public static InstalledGame Game { get; } = new() { Store = Store.Other, StoreId = "practice-game", Name = "Practice game" };

    public static GameData Data { get; } = new()
    {
        Name = "Practice game",
        Files =
        [
            new($"<winLocalAppData>/{FolderName}/settings.ini", Tags.Settings, null),
            new($"<winLocalAppData>/{FolderName}/Cache", Tags.Settings, null),
            new($"<winLocalAppData>/{FolderName}/Saves", Tags.Save, null),
        ],
    };

    private static string FolderIn(KnownFolders folders) => Path.Combine(folders.Local, FolderName);

    public static bool Exists(KnownFolders folders) => Directory.Exists(FolderIn(folders));

    public static void Create(KnownFolders folders)
    {
        void Put(string name, string text)
        {
            var file = Path.Combine([FolderIn(folders), .. name.Split('/')]);
            Directory.CreateDirectory(Path.GetDirectoryName(file)!);
            if (!File.Exists(file)) File.WriteAllText(file, text);
        }
        Put("settings.ini", "; Pretend settings, broken by a pretend update.\nresolution=BROKEN\nvolume=80\n");
        Put("Cache/shaders.bin", "pretend cache");
        Put("Saves/farm-year-3.sav", "A pretend save. Reset settings must never remove it.");
        Put("Saves/farm-year-4.sav", "Another pretend save.");
    }

    /// <summary>Removes the pretend files. Only ever deletes the files that Create makes.</summary>
    public static void Remove(KnownFolders folders)
    {
        var root = FolderIn(folders);
        if (!Directory.Exists(root) || PathUtil.IsLink(new DirectoryInfo(root))) return;
        foreach (var name in new[] { "settings.ini", "Cache/shaders.bin", "Saves/farm-year-3.sav", "Saves/farm-year-4.sav" })
        {
            var file = Path.Combine([root, .. name.Split('/')]);
            if (File.Exists(file)) File.Delete(file);
        }
        foreach (var dir in new[] { "Cache", "Saves", "" })
        {
            var full = Path.Combine(root, dir);
            if (Directory.Exists(full) && !Directory.EnumerateFileSystemEntries(full).Any()) Directory.Delete(full);
        }
    }
}
