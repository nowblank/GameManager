using System.IO.Compression;
using System.Net;
using System.Net.Http.Headers;
using System.Text.Json;

namespace GameManager.Core.Data;

/// <summary>Keeps a copy of the location list on this PC and refreshes it from the Ludusavi project.</summary>
public sealed class CatalogStore(string folder, HttpClient http)
{
    public const string SourceUrl = "https://raw.githubusercontent.com/mtkennerly/ludusavi-manifest/data/data/manifest.yaml";
    private const long MaxDownload = 200L * 1024 * 1024;
    private const int FormatVersion = 1;

    private sealed record Saved(int Version, string? ETag, DateTimeOffset Checked, List<GameData> Games, Dictionary<string, string> Aliases);
    private sealed record Info(int Version, string? ETag, DateTimeOffset Checked);

    private string DataFile => Path.Combine(folder, "locations.json.gz");
    private string InfoFile => Path.Combine(folder, "locations-info.json");

    public DateTimeOffset? LastChecked => ReadInfo()?.Checked;

    private Info? ReadInfo()
    {
        try
        {
            if (!File.Exists(InfoFile) || !File.Exists(DataFile)) return null;
            var info = JsonSerializer.Deserialize<Info>(File.ReadAllText(InfoFile));
            return info?.Version == FormatVersion ? info : null;
        }
        catch (Exception e) when (e is IOException or JsonException or UnauthorizedAccessException) { return null; }
    }

    public GameCatalog? Load()
    {
        if (ReadInfo() == null) return null;
        try
        {
            using var file = File.OpenRead(DataFile);
            using var gz = new GZipStream(file, CompressionMode.Decompress);
            var saved = JsonSerializer.Deserialize<Saved>(gz);
            return saved is { Version: FormatVersion } ? new GameCatalog(saved.Games, saved.Aliases) : null;
        }
        catch (Exception e) when (e is IOException or JsonException or InvalidDataException or UnauthorizedAccessException) { return null; }
    }

    /// <summary>Asks for a newer list. Returns null when the one on this PC is already the newest.</summary>
    public async Task<GameCatalog?> RefreshAsync(CancellationToken cancel = default)
    {
        Directory.CreateDirectory(folder);
        var info = ReadInfo();
        using var request = new HttpRequestMessage(HttpMethod.Get, SourceUrl);
        if (info?.ETag is { } tag && EntityTagHeaderValue.TryParse(tag, out var etag)) request.Headers.IfNoneMatch.Add(etag);
        using var response = await http.SendAsync(request, HttpCompletionOption.ResponseHeadersRead, cancel).ConfigureAwait(false);
        if (response.StatusCode == HttpStatusCode.NotModified && info != null)
        {
            WriteInfo(info with { Checked = DateTimeOffset.UtcNow });
            return null;
        }
        response.EnsureSuccessStatusCode();
        if (response.Content.Headers.ContentLength > MaxDownload) throw new InvalidDataException("The location list is far larger than expected.");

        var temp = Path.Combine(folder, "download.tmp");
        try
        {
            await using (var from = await response.Content.ReadAsStreamAsync(cancel).ConfigureAwait(false))
            await using (var to = File.Create(temp))
            {
                var buffer = new byte[81920];
                long total = 0;
                int n;
                while ((n = await from.ReadAsync(buffer, cancel).ConfigureAwait(false)) > 0)
                {
                    if ((total += n) > MaxDownload) throw new InvalidDataException("The location list is far larger than expected.");
                    await to.WriteAsync(buffer.AsMemory(0, n), cancel).ConfigureAwait(false);
                }
            }
            ManifestParser.Result result;
            using (var reader = new StreamReader(temp)) result = await Task.Run(() => ManifestParser.Parse(reader), cancel).ConfigureAwait(false);
            // A cut-off or wrong page must not replace a good list.
            if (result.Games.Count < 1000) throw new InvalidDataException("The downloaded location list looks incomplete.");
            Save(result, response.Headers.ETag?.ToString());
            return new GameCatalog(result.Games, result.Aliases);
        }
        finally { File.Delete(temp); }
    }

    private void Save(ManifestParser.Result result, string? etag)
    {
        // Games with neither locations nor another way to use them are still kept: they make matching honest.
        var temp = DataFile + ".new";
        using (var file = File.Create(temp))
        using (var gz = new GZipStream(file, CompressionLevel.Fastest))
            JsonSerializer.Serialize(gz, new Saved(FormatVersion, etag, DateTimeOffset.UtcNow, result.Games, result.Aliases));
        File.Move(temp, DataFile, true);
        WriteInfo(new Info(FormatVersion, etag, DateTimeOffset.UtcNow));
    }

    private void WriteInfo(Info info)
    {
        File.WriteAllText(InfoFile + ".new", JsonSerializer.Serialize(info));
        File.Move(InfoFile + ".new", InfoFile, true);
    }
}
