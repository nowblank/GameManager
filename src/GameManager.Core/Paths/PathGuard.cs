namespace GameManager.Core.Paths;

/// <summary>
/// The last word on what the app may touch. Anything that isn't clearly one game's own folder is refused,
/// however it got there: a mistake in the location list, a wildcard, a link or an imported file.
/// </summary>
public sealed class PathGuard(GameRoots roots, IEnumerable<string> alsoProtected)
{
    private readonly string[] _protected = roots.Folders.All().Concat(alsoProtected)
        .Append(roots.InstallDir ?? "").Append(roots.SteamDir ?? "")
        .Where(p => p.Length > 0).Select(PathUtil.Trim).Distinct(PathUtil.Comparer).ToArray();

    /// <summary>Trees that belong to Windows or to other programs, by first folder name.</summary>
    private static readonly HashSet<string> ForbiddenTrees = new(StringComparer.OrdinalIgnoreCase)
    {
        "Microsoft", "Google", "Mozilla", "BraveSoftware", "Programs", "ConnectedDevicesPlatform", "D3DSCache",
        "VirtualStore", "GameManager", "Package Cache", "Application Data", "Local Settings", "Start Menu",
        "1Password", "Bitwarden", "Discord", "OneDrive",
    };

    /// <summary>Folders that many games or programs share. Things inside are fine, the folder itself isn't.</summary>
    private static readonly HashSet<string> SharedFolders = new(StringComparer.OrdinalIgnoreCase)
    {
        "My Games", "Saved Games", "SavedGames", "Games", "Packages", "Temp", "Electronic Arts", "EA Games", "Ubisoft",
        "Ubisoft Game Launcher", "Rockstar Games", "WB Games", "Square Enix", "SquareEnix", "Bethesda", "Bethesda Softworks",
        "Steam", "Epic", "EpicGamesLauncher", "GOG.com", "Battle.net", "Blizzard Entertainment", "Unity", "UnrealEngine",
        "Unreal Engine", "Godot", "app_userdata", "NVIDIA", "NVIDIA Corporation", "AMD", "Intel", "Goldberg SteamEmu Saves",
        "CD Projekt Red", "2K Games", "Capcom", "SEGA", "Telltale Games", "Paradox Interactive", "Macromedia", "Adobe", "My Mods",
        "Documents", "Public Documents",
    };

    private static readonly HashSet<string> ForbiddenInHome = new(StringComparer.OrdinalIgnoreCase)
    {
        "AppData", "Desktop", "Documents", "Downloads", "Pictures", "Music", "Videos", "Favorites", "Contacts", "Links",
        "Searches", "3D Objects", "OneDrive", "Saved Games", "Dropbox", "Google Drive", "iCloudDrive", ".ssh", ".gnupg", ".aws",
        ".azure", ".kube", ".docker", ".vscode", ".nuget", ".cargo", ".gitconfig", "source", ".config", ".local", ".cache",
    };

    /// <summary>Returns null when the path may be used, or a plain reason why it may not.</summary>
    public string? Check(Anchor anchor, string fullPath)
    {
        if (roots.For(anchor) is not { } anchorRoot) return "the starting folder isn't known on this PC";
        anchorRoot = PathUtil.Trim(anchorRoot);
        if (!Path.IsPathFullyQualified(fullPath) || !Path.IsPathFullyQualified(anchorRoot)) return "the path isn't complete";

        string clean;
        try { clean = PathUtil.Trim(Path.GetFullPath(fullPath)); }
        catch (Exception e) when (e is ArgumentException or IOException or NotSupportedException) { return "the path isn't valid"; }
        if (!PathUtil.Same(clean, fullPath)) return "the path isn't written plainly";
        if (!PathUtil.IsInside(clean, anchorRoot)) return "it's outside the folders games use";
        if (PathUtil.Same(anchorRoot, Path.GetPathRoot(anchorRoot) ?? "")) return "the game folder is a whole drive";

        foreach (var p in _protected)
            if (PathUtil.IsSameOrInside(p, clean)) return "it's a main folder that holds other things too";

        var parts = PathUtil.Segments(Path.GetRelativePath(anchorRoot, clean));
        if (parts.Any(p => !PathUtil.IsPlainName(p))) return "the path has a name Windows treats specially";
        var reason = anchor switch
        {
            Anchor.Install => null,
            Anchor.Steam => CheckSteam(parts),
            Anchor.Home => ForbiddenInHome.Contains(parts[0]) || parts[0].StartsWith("NTUSER", StringComparison.OrdinalIgnoreCase)
                ? "it belongs to Windows or to other programs" : null,
            _ => CheckShared(parts),
        };
        if (reason != null) return reason;

        // Never reach into another folder that this app was told to protect, such as its own backups.
        foreach (var p in alsoProtected)
            if (PathUtil.IsSameOrInside(clean, p)) return "it belongs to another game or to this app";

        return PathUtil.FindLink(anchorRoot, clean) != null ? "it's a link to another place" : null;
    }

    private static string? CheckSteam(string[] parts) =>
        parts.Length >= 3 && parts[0].Equals("userdata", StringComparison.OrdinalIgnoreCase)
        && parts[1].All(char.IsAsciiDigit) && parts[2].All(char.IsAsciiDigit)
            ? null : "it isn't one game's own Steam folder";

    private static string? CheckShared(string[] parts)
    {
        if (ForbiddenTrees.Contains(parts[0])) return "it belongs to Windows or to other programs";
        for (var i = 0; i < parts.Length; i++)
        {
            if (!SharedFolders.Contains(parts[i])) return null;
        }
        return "many games or programs share this folder";
    }
}
