namespace GameManager.Core.Data;

[Flags]
public enum Tags { None = 0, Settings = 1, Save = 2 }

/// <summary>One file, folder or registry key from the list, with the store it applies to (null means all).</summary>
public sealed record LocationEntry(string Path, Tags Tags, string[]? Stores);

/// <summary>What the location list knows about one game. Only the Windows parts are kept.</summary>
public sealed record GameData
{
    public required string Name { get; init; }
    public LocationEntry[] Files { get; init; } = [];
    public LocationEntry[] Registry { get; init; } = [];
    public string[] InstallDirs { get; init; } = [];
    public long[] SteamIds { get; init; } = [];
    public long[] GogIds { get; init; } = [];
    public string[] CloudStores { get; init; } = [];

    public bool HasLocations => Files.Length + Registry.Length > 0;

    /// <summary>The article this came from, for credit and for the user to check.</summary>
    public string WikiUrl => "https://www.pcgamingwiki.com/wiki/" + Uri.EscapeDataString(Name.Replace(' ', '_')).Replace("%3A", ":").Replace("%2F", "/");
}
