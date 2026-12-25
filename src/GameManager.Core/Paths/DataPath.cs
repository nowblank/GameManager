namespace GameManager.Core.Paths;

/// <summary>
/// A place written as "starting folder + the rest", so a backup or an exported save still points to the
/// right place when the user name or the install folder is different.
/// </summary>
public sealed record DataPath(Anchor Anchor, string Relative)
{
    public string[] Segments => PathUtil.Segments(Relative);

    public bool IsPlain => Segments.Length > 0 && Segments.All(PathUtil.IsPlainName) && !Path.IsPathRooted(Relative);

    public static DataPath From(Anchor anchor, string anchorRoot, string fullPath) =>
        new(anchor, Path.GetRelativePath(PathUtil.Trim(anchorRoot), fullPath).Replace('\\', '/'));
}

/// <summary>Turns starting folders into real folders for one game on this PC.</summary>
public sealed record GameRoots(KnownFolders Folders, string? InstallDir, string? SteamDir)
{
    public string? For(Anchor anchor) => anchor switch
    {
        Anchor.Install => InstallDir,
        Anchor.Steam => SteamDir,
        _ => Folders.For(anchor) is { Length: > 0 } p ? p : null,
    };

    public string? Resolve(DataPath path) =>
        For(path.Anchor) is { } root && path.IsPlain ? Path.Combine([PathUtil.Trim(root), .. path.Segments]) : null;
}
