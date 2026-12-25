using System.IO.Compression;
using System.Security.Cryptography;
using System.Text;
using System.Text.Json;
using GameManager.Core.Data;
using GameManager.Core.Operations;
using GameManager.Core.Paths;
using GameManager.Core.Registry;
using static GameManager.Tests.World;

namespace GameManager.Tests;

public sealed class SavePackTests : IDisposable
{
    private const string Key = "HKEY_CURRENT_USER/Software/Maker/Farm";
    private readonly World _w = new();
    private readonly World _other = new();
    public void Dispose() { _w.Dispose(); _other.Dispose(); }

    private static readonly GameData Farm = Data(
        L("<winAppData>/Space Farm/<storeUserId>", Tags.Save), L("<winAppData>/Space Farm/options.ini", Tags.Settings),
        L("<base>/bin", Tags.Settings), L("<winDocuments>/Farm Saves/*.dat", Tags.Save)) with { Registry = [L(Key, Tags.Save), L("HKEY_CURRENT_USER/Software/Maker/Setup", Tags.Settings)] };

    private static SavePack Pack(World w) => new(w.Registry, w.Ops, Path.Combine(w.AppDir, "Temp"));

    private static ImportPreview Open(World w, string zip) => Pack(w).Open(zip, w.Game, Farm, w.Scanner(Farm));

    private static ChangeResult Import(World w, ImportPreview p) =>
        w.Changer.Write(w.Game, Farm.Name, p.Files, p.Registry, w.Scanner(Farm).RootsFor(w.Game), w.Scanner(Farm).GuardFor(w.Game), BackupReason.BeforeImport);

    private string Exported(string account = "76561190000000001")
    {
        _w.File(Anchor.Roaming, $"Space Farm/{account}/one.dat", "level 40");
        _w.File(Anchor.Roaming, "Space Farm/options.ini", "volume=1");
        _w.File(Anchor.Documents, "Farm Saves/two.dat", "level 2");
        _w.Registry.Set(Key, "progress", "9");
        var zip = Path.Combine(_w.AppDir, "out.zip");
        var scan = _w.Scan(Farm);
        Pack(_w).Export(_w.Game, scan, scan.Saves.ToList(), _w.Scanner(Farm).GuardFor(_w.Game), zip);
        return zip;
    }

    [Fact]
    public void Saves_move_to_another_pc_and_account_and_the_old_ones_can_come_back()
    {
        var zip = Exported();
        var old = _other.File(Anchor.Roaming, "Space Farm/76561190000000002/one.dat", "level 3");
        using var p = Open(_other, zip);
        Assert.True(p.MovedToThisAccount);
        Assert.Equal([old], p.Replaces);
        Assert.Empty(p.LeftOut);
        var before = _other.Snapshot();
        var r = Import(_other, p);
        Assert.Equal("level 40", File.ReadAllText(old));
        Assert.Equal("level 2", File.ReadAllText(_other.P(Anchor.Documents, "Farm Saves/two.dat")));
        Assert.Equal("9", _other.Registry.Get(Key, "progress"));
        Assert.False(File.Exists(_other.P(Anchor.Roaming, "Space Farm/options.ini")));
        _other.Restore(r.Backup, Farm);
        Assert.Equal("level 3", File.ReadAllText(old));
        Assert.Equal(before.Count + 1, _other.Snapshot().Count);
    }

    [Fact]
    public void With_several_accounts_it_does_not_guess()
    {
        var zip = Exported();
        _other.File(Anchor.Roaming, "Space Farm/76561190000000002/one.dat");
        _other.File(Anchor.Roaming, "Space Farm/76561190000000003/one.dat");
        using var p = Open(_other, zip);
        Assert.False(p.MovedToThisAccount);
        Assert.Contains(p.Files, f => f.Path.Relative.Contains("76561190000000001"));
    }

    [Theory]
    [InlineData(1)]
    [InlineData(2)]
    public void A_failed_import_leaves_the_old_saves(int at)
    {
        var zip = Exported();
        _other.File(Anchor.Roaming, "Space Farm/76561190000000001/one.dat", "mine");
        _other.Registry.Set(Key, "progress", "1");
        _other.Registry.Set(Key, "extra", "1");
        using var p = Open(_other, zip);
        var before = _other.Snapshot();
        _other.Ops.FailMoveAt = at;
        Assert.True(Assert.Throws<GameChangeException>(() => Import(_other, p)).NothingChanged);
        Assert.Equal(before, _other.Snapshot());
        Assert.Equal("1", _other.Registry.Get(Key, "progress"));
        Assert.Equal("1", _other.Registry.Get(Key, "extra"));
    }

    [Fact]
    public void A_save_the_game_writes_during_the_import_is_not_replaced()
    {
        using var p = Open(_other, Exported());
        var mine = _other.P(Anchor.Documents, "Farm Saves/two.dat");
        _other.Ops.OnCopy = () => { if (!File.Exists(mine)) _other.File(Anchor.Documents, "Farm Saves/two.dat", "just now"); };
        Assert.True(Assert.Throws<GameChangeException>(() => Import(_other, p)).NothingChanged);
        Assert.Equal("just now", File.ReadAllText(mine));
        Assert.Equal(["two.dat"], _other.Snapshot().Keys.Select(Path.GetFileName));
    }

    [Theory]
    [InlineData("{}")]
    [InlineData("null")]
    [InlineData("[]")]
    [InlineData("{\"Version\":1,\"Game\":\"Space Farm\",\"Files\":[null],\"Registry\":[]}")]
    [InlineData("{\"Version\":1,\"Game\":\"Space Farm\",\"Files\":[{\"Path\":{\"Anchor\":\"Roaming\"},\"Size\":1}],\"Registry\":[]}")]
    [InlineData("{\"Version\":1,\"Game\":\"Space Farm\",\"Files\":[],\"Registry\":[{\"Path\":\"HKEY_CURRENT_USER/Software/Maker/Farm\",\"Key\":{\"Values\":null}}]}")]
    public void A_nonsense_description_is_refused_in_plain_words(string json)
    {
        var zip = Path.Combine(_w.AppDir, "x.zip");
        using (var z = ZipFile.Open(zip, ZipArchiveMode.Create))
        using (var s = z.CreateEntry("game-manager-saves.json").Open()) s.Write(Encoding.UTF8.GetBytes(json));
        Assert.Throws<GameChangeException>(() => Open(_other, zip));
    }

    private string Crafted(params (DataPath Path, string Text)[] files) => Crafted("Space Farm", [], files);

    private string Crafted(string game, List<BackedUpKey> keys, params (DataPath Path, string Text)[] files)
    {
        var zip = Path.Combine(_w.AppDir, Guid.NewGuid().ToString("N") + ".zip");
        using var z = ZipFile.Open(zip, ZipArchiveMode.Create);
        var list = new List<BackedUpFile>();
        foreach (var (path, text) in files)
        {
            using (var s = z.CreateEntry($"files/{path.Anchor}/{string.Join('/', path.Segments)}").Open()) s.Write(Encoding.UTF8.GetBytes(text));
            list.Add(new BackedUpFile(path, text.Length, Convert.ToHexString(SHA256.HashData(Encoding.UTF8.GetBytes(text))), DateTime.UtcNow, 0));
        }
        using var i = z.CreateEntry("game-manager-saves.json").Open();
        JsonSerializer.Serialize(i, new SavePackInfo(1, game, "Steam", DateTimeOffset.UtcNow, list, keys), new JsonSerializerOptions { Converters = { new System.Text.Json.Serialization.JsonStringEnumConverter() } });
        return zip;
    }

    [Theory]
    [InlineData(Anchor.Roaming, "../../../evil.dat")]
    [InlineData(Anchor.Roaming, "Space Farm/76561190000000001/../../../../evil.dat")]
    [InlineData(Anchor.Documents, "Farm Saves/..\\..\\evil.dat")]
    [InlineData(Anchor.Documents, "/evil.dat")]
    [InlineData(Anchor.Documents, "C:/evil.dat")]
    [InlineData(Anchor.Documents, "Farm Saves/a.dat:hidden.dat")]
    [InlineData(Anchor.Documents, "Farm Saves/CON.dat")]
    [InlineData(Anchor.Documents, "Farm Saves/evil.dat.")]
    [InlineData(Anchor.Documents, "Other Game/evil.dat")]
    [InlineData(Anchor.Roaming, "Microsoft/Windows/Start Menu/Programs/Startup/evil.dat")]
    [InlineData(Anchor.Roaming, "Space Farm/76561190000000001/evil.exe")]
    [InlineData(Anchor.Roaming, "Space Farm/76561190000000001/evil.LNK")]
    [InlineData(Anchor.Install, "bin/evil.dat")]
    [InlineData((Anchor)99, "evil.dat")]
    public void Files_that_try_to_go_elsewhere_are_left_out(Anchor anchor, string rel)
    {
        var zip = Crafted((new DataPath(anchor, rel), "bad"), (new DataPath(Anchor.Documents, "Farm Saves/good.dat"), "good"));
        var before = _other.Snapshot();
        using var p = Open(_other, zip);
        Assert.Single(p.LeftOut);
        Assert.Equal(before, _other.Snapshot());
        Import(_other, p);
        Assert.Equal(before.Keys.Append(Path.GetRelativePath(_other.Root, _other.P(Anchor.Documents, "Farm Saves/good.dat"))).Order(StringComparer.Ordinal), _other.Snapshot().Keys);
    }

    [Fact]
    public void Import_does_not_write_through_a_link()
    {
        var family = _other.File(Anchor.Documents, "Family/x.dat", "photo");
        ScanTests.Link(_other.P(Anchor.Documents, "Farm Saves"), Path.GetDirectoryName(family)!);
        Assert.Throws<GameChangeException>(() => Open(_other, Crafted((new DataPath(Anchor.Documents, "Farm Saves/x.dat"), "bad"))));
        Assert.Equal("photo", File.ReadAllText(family));
    }

    [Theory]
    [InlineData("HKEY_CURRENT_USER/Software/Microsoft/Windows/CurrentVersion/Run")]
    [InlineData("HKEY_CURRENT_USER/Software/Maker/Farm/../../Microsoft")]
    [InlineData("HKEY_CURRENT_USER/Software/Maker/Setup")]
    [InlineData("HKEY_CURRENT_USER/Software/Maker")]
    public void Registry_keys_elsewhere_are_left_out(string path)
    {
        var key = new RegKey("k", [new RegValue("a", RegValueKind.String, "evil")], []);
        using var p = Open(_other, Crafted("Space Farm", [new(path, key)], (new DataPath(Anchor.Documents, "Farm Saves/good.dat"), "good")));
        Assert.Empty(p.Registry);
        Assert.Single(p.LeftOut);
    }

    [Fact]
    public void A_registry_key_with_a_path_for_a_name_is_left_out()
    {
        var key = new RegKey("Farm", [], [new RegKey("..\\..\\Microsoft", [], [])]);
        using var p = Open(_other, Crafted("Space Farm", [new(Key, key)], (new DataPath(Anchor.Documents, "Farm Saves/good.dat"), "good")));
        Assert.Empty(p.Registry);
    }

    [Fact]
    public void Another_games_file_a_damaged_file_and_a_random_zip_are_refused()
    {
        Assert.Contains("Moon Farm", Assert.Throws<GameChangeException>(() => Open(_other, Crafted("Moon Farm", []))).Message);
        var plain = Path.Combine(_w.AppDir, "plain.zip");
        using (var z = ZipFile.Open(plain, ZipArchiveMode.Create)) z.CreateEntry("a.txt");
        Assert.Throws<GameChangeException>(() => Open(_other, plain));
        var notZip = _w.File(Anchor.Documents, "not.zip", "hello");
        Assert.Throws<GameChangeException>(() => Open(_other, notZip));
        var zip = Exported();
        using (var z = ZipFile.Open(zip, ZipArchiveMode.Update))
        {
            var e = z.Entries.First(x => x.FullName.EndsWith("one.dat"));
            using var s = e.Open();
            s.Write("LEVEL"u8);
        }
        Assert.Throws<GameChangeException>(() => Open(_other, zip));
        Assert.Empty(Directory.Exists(Path.Combine(_other.AppDir, "Temp")) ? Directory.GetDirectories(Path.Combine(_other.AppDir, "Temp")) : []);
    }
}
