using System.Diagnostics;
using System.Runtime.InteropServices;
using System.Text;
using GameManager.Core.Paths;
using GameManager.Core.Stores;

namespace GameManager.Core.Operations;

public interface IRunningPrograms
{
    /// <summary>The name of a running program that belongs to this game, or null.</summary>
    string? FindFor(InstalledGame game);
}

public sealed class RunningPrograms(Func<IEnumerable<(string Name, string? Path)>> list) : IRunningPrograms
{
    public RunningPrograms() : this(FromWindows) { }

    public string? FindFor(InstalledGame game)
    {
        if (game.InstallDir is not { } dir) return null;
        HashSet<string>? own = null;
        foreach (var (name, path) in list())
        {
            if (path != null)
            {
                if (PathUtil.IsInside(path, dir)) return Path.GetFileName(path);
                continue;
            }
            // Protected games hide their path, so compare the program's name with what is in the game's folder.
            own ??= ProgramsIn(dir);
            if (own.Contains(name)) return name;
        }
        return null;
    }

    private static HashSet<string> ProgramsIn(string dir)
    {
        var options = new EnumerationOptions { RecurseSubdirectories = true, MaxRecursionDepth = 5, IgnoreInaccessible = true };
        try { return Directory.EnumerateFiles(dir, "*.exe", options).Take(500).Select(f => Path.GetFileNameWithoutExtension(f)).ToHashSet(PathUtil.Comparer); }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException) { return []; }
    }

    private static IEnumerable<(string, string?)> FromWindows()
    {
        var result = new List<(string, string?)>();
        foreach (var p in Process.GetProcesses())
        {
            using (p)
            {
                try { result.Add((p.ProcessName, p.Id is 0 or 4 ? "" : PathOf(p.Id))); }
                catch (InvalidOperationException) { }
            }
        }
        return result;
    }

    private static string? PathOf(int id)
    {
        if (!OperatingSystem.IsWindows()) return null;
        var handle = OpenProcess(0x1000 /* only basic information */, false, id);
        if (handle == IntPtr.Zero) return null;
        try
        {
            var sb = new StringBuilder(32768);
            var size = sb.Capacity;
            return QueryFullProcessImageName(handle, 0, sb, ref size) ? sb.ToString() : null;
        }
        finally { CloseHandle(handle); }
    }

    [DllImport("kernel32.dll", SetLastError = true)]
    private static extern IntPtr OpenProcess(int access, bool inherit, int id);

    [DllImport("kernel32.dll", CharSet = CharSet.Unicode, SetLastError = true)]
    private static extern bool QueryFullProcessImageName(IntPtr process, int flags, StringBuilder name, ref int size);

    [DllImport("kernel32.dll")]
    private static extern bool CloseHandle(IntPtr handle);
}
