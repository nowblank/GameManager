using GameManager.Core.Data;
using GameManager.Core.Paths;
using GameManager.Core.Registry;

namespace GameManager.Core.Scanning;

public enum DataKind
{
    /// <summary>The list says this is settings, and nothing says it's a save.</summary>
    Settings,
    Save,
    /// <summary>Settings and saves in the same file or key.</summary>
    Mixed,
    /// <summary>The list doesn't say what it is.</summary>
    Unknown,
    /// <summary>Listed as settings, but the name looks like a save.</summary>
    LooksLikeSave,
}

public sealed record FoundFile(DataPath Path, string FullPath, long Size, DateTime ModifiedUtc);

/// <summary>Everything found at one location that has the same kind. This is one line in the app.</summary>
public sealed class DataGroup
{
    public required DataKind Kind { get; init; }
    public required string Location { get; init; }
    public required Anchor Anchor { get; init; }
    /// <summary>The folder to open or tidy up afterwards, or null for a registry key.</summary>
    public string? Folder { get; init; }
    public IReadOnlyList<FoundFile> Files { get; init; } = [];
    public string? RegistryPath { get; init; }
    public int RegistryValues { get; init; }
    /// <summary>Other games that also use this place.</summary>
    public IReadOnlyList<string> SharedWith { get; init; } = [];

    public bool IsRegistry => RegistryPath != null;
    public bool InInstallFolder => Anchor == Anchor.Install;
    public long Size => Files.Sum(f => f.Size);
}

/// <summary>A listed place the app refused to use, with the reason in plain words.</summary>
public sealed record SkippedPlace(string Location, string Reason);

public sealed record GameScan(GameData Data, GameRoots Roots, IReadOnlyList<DataGroup> Groups, IReadOnlyList<SkippedPlace> Skipped, bool SaveLocationsKnown, bool CloudSaves)
{
    public IEnumerable<DataGroup> Saves => Groups.Where(g => g.Kind != DataKind.Settings);
    public IEnumerable<DataGroup> Settings => Groups.Where(g => g.Kind == DataKind.Settings);
}
