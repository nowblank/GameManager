using System.Security.Cryptography;

namespace GameManager.Core.Operations;

/// <summary>The few ways this app changes files. Kept in one place so tests can make any of them fail.</summary>
public class FileOps
{
    /// <summary>Copies a file to a new place, checks the copy by reading it back, and returns its fingerprint.</summary>
    public virtual string CopyChecked(string from, string to)
    {
        Directory.CreateDirectory(Path.GetDirectoryName(to)!);
        string written;
        using (var source = new FileStream(from, FileMode.Open, FileAccess.Read, FileShare.Read))
        using (var target = new FileStream(to, FileMode.CreateNew, FileAccess.Write, FileShare.None))
        {
            using var sha = IncrementalHash.CreateHash(HashAlgorithmName.SHA256);
            var buffer = new byte[128 * 1024];
            int n;
            while ((n = source.Read(buffer)) > 0)
            {
                sha.AppendData(buffer, 0, n);
                target.Write(buffer, 0, n);
            }
            target.Flush(true);
            written = Convert.ToHexString(sha.GetHashAndReset());
        }
        if (Hash(to) != written) throw new IOException("A copy didn't match its original. Check the drive for errors.");
        File.SetLastWriteTimeUtc(to, File.GetLastWriteTimeUtc(from));
        return written;
    }

    public virtual void Delete(string path)
    {
        var attributes = File.GetAttributes(path);
        if ((attributes & FileAttributes.ReadOnly) != 0) File.SetAttributes(path, attributes & ~FileAttributes.ReadOnly);
        File.Delete(path);
    }

    /// <summary>Puts a finished file in place in one step, so a power cut never leaves half a file there.</summary>
    public virtual void MoveInto(string temp, string target)
    {
        if (File.Exists(target) && (File.GetAttributes(target) & FileAttributes.ReadOnly) != 0)
            File.SetAttributes(target, File.GetAttributes(target) & ~FileAttributes.ReadOnly);
        File.Move(temp, target, true);
    }

    public virtual long FreeSpace(string folder)
    {
        try { return new DriveInfo(Path.GetPathRoot(Path.GetFullPath(folder))!).AvailableFreeSpace; }
        catch (Exception e) when (e is ArgumentException or IOException or UnauthorizedAccessException) { return long.MaxValue; }
    }

    /// <summary>True when another program has the file open.</summary>
    public virtual bool IsInUse(string path)
    {
        try { using var f = new FileStream(path, FileMode.Open, FileAccess.Read, FileShare.None); return false; }
        catch (FileNotFoundException) { return false; }
        catch (DirectoryNotFoundException) { return false; }
        catch (IOException) { return true; }
    }

    public static string Hash(string path)
    {
        using var f = new FileStream(path, FileMode.Open, FileAccess.Read, FileShare.Read);
        return Convert.ToHexString(SHA256.HashData(f));
    }
}
