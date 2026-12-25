namespace GameManager.Core.Registry;

public static class RegistryGuard
{
    private static readonly HashSet<string> NotGames = new(StringComparer.OrdinalIgnoreCase)
    {
        "Microsoft", "Classes", "Policies", "Clients", "RegisteredApplications", "ODBC", "Google", "Mozilla", "BraveSoftware",
        "NVIDIA Corporation", "AMD", "ATI Technologies", "Intel", "Khronos", "Adobe", "Macromedia", "GameManager", "AppDataLow",
        "Discord", "7-Zip", "WinRAR", "Python", "Oracle", "JavaSoft", "Apple Inc.", "Apple Computer, Inc.",
    };

    /// <summary>Makers and engines whose key holds many games. A key inside is fine, the key itself isn't.</summary>
    private static readonly HashSet<string> Shared = new(StringComparer.OrdinalIgnoreCase)
    {
        "Wow6432Node", "Valve", "Steam", "Unity", "Unity Technologies", "Epic Games", "EpicGames", "GOG.com", "Ubisoft", "Electronic Arts", "EA Games",
        "EA Sports", "Rockstar Games", "Blizzard Entertainment", "Bethesda Softworks", "Square Enix", "SquareEnix", "SEGA", "CAPCOM", "KONAMI",
        "KoeiTecmo", "Koei Tecmo", "Activision", "THQ", "2K Games", "Telltale Games", "Bandai Namco", "Warner Bros. Interactive Entertainment",
    };

    /// <summary>Returns null when this key may be used, or a plain reason why it may not.</summary>
    public static string? Check(string path)
    {
        var parts = path.Split('/', '\\');
        if (parts.Any(p => p.Length == 0 || p.Contains('*') || p.Contains('<') || p.Any(char.IsControl))) return "it's written in a way this app doesn't use";
        if (!parts[0].Equals("HKEY_CURRENT_USER", StringComparison.OrdinalIgnoreCase)) return "it's shared by everyone on this PC";
        if (parts.Length < 3 || !parts[1].Equals("Software", StringComparison.OrdinalIgnoreCase)) return "it isn't one game's own registry key";
        var i = 2;
        while (i < parts.Length && Shared.Contains(parts[i])) i++;
        if (i == parts.Length) return "many games or programs share this registry key";
        return NotGames.Contains(parts[2]) || NotGames.Contains(parts[i]) ? "it belongs to Windows or to other programs" : null;
    }

    public static bool IsInside(string child, string parent) =>
        child.Replace('\\', '/').StartsWith(parent.Replace('\\', '/').TrimEnd('/') + "/", StringComparison.OrdinalIgnoreCase);

    public static bool Same(string a, string b) =>
        a.Replace('\\', '/').TrimEnd('/').Equals(b.Replace('\\', '/').TrimEnd('/'), StringComparison.OrdinalIgnoreCase);
}
