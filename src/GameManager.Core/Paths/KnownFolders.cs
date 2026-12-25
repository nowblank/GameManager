using System.Runtime.InteropServices;

namespace GameManager.Core.Paths;

/// <summary>The starting folders that every game location is measured from.</summary>
public enum Anchor
{
    Home,
    Roaming,
    Local,
    LocalLow,
    Documents,
    SavedGames,
    ProgramData,
    Public,
    /// <summary>The folder the game itself is installed in.</summary>
    Install,
    /// <summary>The Steam folder, used only for userdata\(user)\(game).</summary>
    Steam,
}

/// <summary>Where Windows keeps the user's folders on this PC. Tests pass in made-up ones.</summary>
public sealed record KnownFolders
{
    public required string Home { get; init; }
    public required string Roaming { get; init; }
    public required string Local { get; init; }
    public required string LocalLow { get; init; }
    public required string Documents { get; init; }
    public required string SavedGames { get; init; }
    public required string ProgramData { get; init; }
    public required string Public { get; init; }
    public string UserName { get; init; } = "";

    /// <summary>Other folders that must never be touched as a whole, such as Windows and Program Files.</summary>
    public IReadOnlyList<string> SystemFolders { get; init; } = [];

    public string? For(Anchor anchor) => anchor switch
    {
        Anchor.Home => Home,
        Anchor.Roaming => Roaming,
        Anchor.Local => Local,
        Anchor.LocalLow => LocalLow,
        Anchor.Documents => Documents,
        Anchor.SavedGames => SavedGames,
        Anchor.ProgramData => ProgramData,
        Anchor.Public => Public,
        _ => null,
    };

    public IEnumerable<string> All() =>
        new[] { Home, Roaming, Local, LocalLow, Documents, SavedGames, ProgramData, Public }
            .Concat(SystemFolders).Where(p => p.Length > 0);

    public static KnownFolders FromWindows()
    {
        static string Get(Environment.SpecialFolder f) => Environment.GetFolderPath(f);
        var home = Get(Environment.SpecialFolder.UserProfile);
        var system = new[]
        {
            Get(Environment.SpecialFolder.Windows), Get(Environment.SpecialFolder.System),
            Get(Environment.SpecialFolder.ProgramFiles), Get(Environment.SpecialFolder.ProgramFilesX86),
            Get(Environment.SpecialFolder.CommonProgramFiles), Get(Environment.SpecialFolder.CommonProgramFilesX86),
            Get(Environment.SpecialFolder.DesktopDirectory), Get(Environment.SpecialFolder.MyPictures),
            Get(Environment.SpecialFolder.MyMusic), Get(Environment.SpecialFolder.MyVideos),
            Get(Environment.SpecialFolder.Startup), Get(Environment.SpecialFolder.StartMenu),
        };
        return new KnownFolders
        {
            Home = home,
            Roaming = Get(Environment.SpecialFolder.ApplicationData),
            Local = Get(Environment.SpecialFolder.LocalApplicationData),
            LocalLow = Shell(new Guid("A520A1A4-1780-4FF6-BD18-167343C5AF16")) ?? Path.Combine(home, "AppData", "LocalLow"),
            Documents = Get(Environment.SpecialFolder.MyDocuments),
            SavedGames = Shell(new Guid("4C5C32FF-BB9D-43B0-B5B4-2D72E54EAAA4")) ?? Path.Combine(home, "Saved Games"),
            ProgramData = Get(Environment.SpecialFolder.CommonApplicationData),
            Public = Environment.GetEnvironmentVariable("PUBLIC") ?? "",
            UserName = Environment.UserName,
            SystemFolders = system.Where(s => !string.IsNullOrEmpty(s)).Distinct(StringComparer.OrdinalIgnoreCase).ToArray(),
        };
    }

    private static string? Shell(Guid id)
    {
        if (!OperatingSystem.IsWindows()) return null;
        try
        {
            if (SHGetKnownFolderPath(id, 0, IntPtr.Zero, out var p) != 0) return null;
            var s = Marshal.PtrToStringUni(p);
            Marshal.FreeCoTaskMem(p);
            return string.IsNullOrEmpty(s) ? null : s;
        }
        catch (Exception e) when (e is DllNotFoundException or EntryPointNotFoundException) { return null; }
    }

    [DllImport("shell32.dll", ExactSpelling = true)]
    private static extern int SHGetKnownFolderPath([MarshalAs(UnmanagedType.LPStruct)] Guid id, uint flags, IntPtr token, out IntPtr path);
}
