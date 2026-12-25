using System.Runtime.Versioning;
using System.Security;
using Microsoft.Win32;

namespace GameManager.Core.Registry;

[SupportedOSPlatform("windows")]
public sealed class WindowsRegistry : IRegistry
{
    private static (RegistryKey? Hive, string Sub) Split(string path)
    {
        var parts = path.Replace('/', '\\').Split('\\', 2);
        var hive = parts[0].ToUpperInvariant() switch
        {
            "HKEY_CURRENT_USER" => Microsoft.Win32.Registry.CurrentUser,
            "HKEY_LOCAL_MACHINE" => Microsoft.Win32.Registry.LocalMachine,
            _ => null,
        };
        return (hive, parts.Length > 1 ? parts[1] : "");
    }

    private static RegistryKey? Open(string path)
    {
        var (hive, sub) = Split(path);
        try { return hive?.OpenSubKey(sub); }
        catch (Exception e) when (e is SecurityException or UnauthorizedAccessException or IOException) { return null; }
    }

    public RegKey? Read(string path)
    {
        using var key = Open(path);
        return key == null ? null : ReadKey(key, path[(path.LastIndexOfAny(['/', '\\']) + 1)..]);
    }

    // Not caught here: a key that can't be read in full can't be backed up, so the caller has to stop.
    private static RegKey ReadKey(RegistryKey key, string name)
    {
        var values = new List<RegValue>();
        foreach (var v in key.GetValueNames())
        {
            var data = key.GetValue(v, null, RegistryValueOptions.DoNotExpandEnvironmentNames);
            var kind = key.GetValueKind(v);
            values.Add(kind switch
            {
                RegistryValueKind.String => new(v, RegValueKind.String, (string)data!),
                RegistryValueKind.ExpandString => new(v, RegValueKind.ExpandString, (string)data!),
                RegistryValueKind.DWord => new(v, RegValueKind.DWord, ((int)data!).ToString()),
                RegistryValueKind.QWord => new(v, RegValueKind.QWord, ((long)data!).ToString()),
                RegistryValueKind.MultiString => new(v, RegValueKind.MultiString, string.Join('\0', (string[])data!)),
                RegistryValueKind.Binary => new(v, RegValueKind.Binary, Convert.ToBase64String((byte[])data!)),
                RegistryValueKind.None => new(v, RegValueKind.None, Convert.ToBase64String(data as byte[] ?? [])),
                _ => throw new IOException($"The registry value \"{v}\" is of a kind this app can't back up."),
            });
        }
        var keys = new List<RegKey>();
        foreach (var k in key.GetSubKeyNames())
        {
            using var sub = key.OpenSubKey(k) ?? throw new IOException($"The registry key \"{k}\" couldn't be read.");
            keys.Add(ReadKey(sub, k));
        }
        return new RegKey(name, [.. values], [.. keys]);
    }

    public (IReadOnlyDictionary<string, string> Values, IReadOnlyList<string> Keys)? Peek(string path)
    {
        using var key = Open(path);
        if (key == null) return null;
        try
        {
            var values = new Dictionary<string, string>(StringComparer.OrdinalIgnoreCase);
            foreach (var v in key.GetValueNames())
                if (key.GetValue(v)?.ToString() is { } text) values[v] = text;
            return (values, key.GetSubKeyNames());
        }
        catch (Exception e) when (e is SecurityException or UnauthorizedAccessException or IOException) { return null; }
    }

    public void Write(string path, RegKey key)
    {
        var (hive, sub) = Split(path);
        using var target = (hive ?? throw new IOException("Unknown registry area.")).CreateSubKey(sub, true);
        WriteKey(target, key);
    }

    private static void WriteKey(RegistryKey target, RegKey key)
    {
        foreach (var v in key.Values)
        {
            object data = v.Kind switch
            {
                RegValueKind.DWord => int.Parse(v.Data),
                RegValueKind.QWord => long.Parse(v.Data),
                RegValueKind.MultiString => v.Data.Length == 0 ? Array.Empty<string>() : v.Data.Split('\0'),
                RegValueKind.Binary or RegValueKind.None => Convert.FromBase64String(v.Data),
                _ => v.Data,
            };
            target.SetValue(v.Name, data, (RegistryValueKind)(int)v.Kind);
        }
        foreach (var k in key.Keys)
        {
            using var sub = target.CreateSubKey(k.Name, true);
            WriteKey(sub, k);
        }
    }

    public void DeleteTree(string path)
    {
        var (hive, sub) = Split(path);
        hive?.DeleteSubKeyTree(sub, false);
    }
}
