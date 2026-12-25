using System.Net;
using System.Text;
using GameManager.Core.Data;
using GameManager.Core.Paths;
using GameManager.Core.Stores;
using static GameManager.Tests.World;

namespace GameManager.Tests;

public sealed class StoreAndListTests : IDisposable
{
    private readonly World _w = new();
    public void Dispose() => _w.Dispose();

    private string Dir(params string[] p) => Directory.CreateDirectory(Path.Combine([_w.Root, .. p])).FullName;

    [Fact]
    public void Finds_games_from_every_store()
    {
        const string soft = "HKEY_LOCAL_MACHINE/SOFTWARE/WOW6432Node";
        const string un = soft + "/Microsoft/Windows/CurrentVersion/Uninstall";
        var lib = Dir("D", "SteamLibrary");
        Dir("D", "SteamLibrary", "steamapps", "common", "Moon Farm");
        _w.Registry.Set("HKEY_CURRENT_USER/Software/Valve/Steam", "SteamPath", _w.SteamDir.Replace('\\', '/'));
        File.WriteAllText(Path.Combine(_w.SteamDir, "steamapps", "libraryfolders.vdf"), $"\"libraryfolders\"\n{{\n \"0\" {{ \"path\" \"{_w.SteamDir.Replace("\\", "\\\\")}\" }}\n \"1\" {{ \"path\" \"{lib.Replace("\\", "\\\\")}\" \"apps\" {{ \"200\" \"5\" }} }}\n}}");
        File.WriteAllText(Path.Combine(_w.SteamDir, "steamapps", "appmanifest_100.acf"), "\"AppState\" { \"appid\" \"100\" \"name\" \"Space Farm\" \"installdir\" \"Space Farm\" }");
        File.WriteAllText(Path.Combine(lib, "steamapps", "appmanifest_200.acf"), "\"AppState\" { \"appid\" \"200\" \"name\" \"Moon \\\"Farm\\\"\" \"installdir\" \"Moon Farm\" }");
        File.WriteAllText(Path.Combine(lib, "steamapps", "appmanifest_201.acf"), "\"AppState\" { \"appid\" \"201\" \"name\" \"Bad\" \"installdir\" \"../..\" }");
        File.WriteAllText(Path.Combine(lib, "steamapps", "appmanifest_202.acf"), "\"AppState\" {{{ broken");

        var items = Dir("ProgramData", "Epic", "EpicGamesLauncher", "Data", "Manifests");
        string J(string s) => System.Text.Json.JsonSerializer.Serialize(s);
        File.WriteAllText(Path.Combine(items, "a.item"), $"{{\"AppName\":\"Fern\",\"DisplayName\":\"Epic Farm\",\"InstallLocation\":{J(Dir("D", "EpicFarm"))},\"AppCategories\":[\"public\",\"games\"],\"MainGameAppName\":\"Fern\"}}");
        File.WriteAllText(Path.Combine(items, "b.item"), $"{{\"AppName\":\"UE\",\"DisplayName\":\"Unreal Engine\",\"InstallLocation\":{J(Dir("D", "UE"))},\"AppCategories\":[\"public\",\"engines\"]}}");
        File.WriteAllText(Path.Combine(items, "c.item"), "not json");

        void Set(string key, params (string, string)[] v) { foreach (var (n, d) in v) _w.Registry.Set(key, n, d); }
        Set(soft + "/GOG.com/Games/11", ("gameName", "Gog Farm"), ("path", Dir("D", "GogFarm")));
        Set(soft + "/GOG.com/Games/12", ("gameName", "Gog Farm DLC"), ("path", Dir("D", "GogDlc")), ("dependsOn", "11"));
        Set(soft + "/Ubisoft/Launcher/Installs/33", ("InstallDir", Dir("D", "UbiFarm").Replace('\\', '/') + "/"));
        Set(un + "/Uplay Install 33", ("DisplayName", "Ubi Farm"));
        Set(un + "/{EA-1}", ("DisplayName", "EA Farm"), ("InstallLocation", Dir("D", "EaFarm")), ("UninstallString", "\"C:\\Program Files\\Common Files\\EAInstaller\\EA Farm\\Cleanup.exe\" uninstall_game"));
        Set(un + "/Diablo", ("DisplayName", "Blizz Farm"), ("InstallLocation", Dir("D", "BlizzFarm")), ("UninstallString", "\"C:\\ProgramData\\Battle.net\\Agent\\Blizzard Uninstaller.exe\" --lang=enUS --uid=farm_1 --displayname=\"Blizz Farm\""));
        Set(un + "/Battle.net", ("DisplayName", "Battle.net"), ("InstallLocation", Dir("D", "Bnet")), ("UninstallString", "\"C:\\ProgramData\\Battle.net\\Agent\\Blizzard Uninstaller.exe\" --uid=battle.net"));
        Set(un + "/{R-1}", ("DisplayName", "Rock Farm"), ("InstallLocation", Dir("D", "RockFarm")), ("UninstallString", "\"C:\\Program Files\\Rockstar Games\\Launcher\\Launcher.exe\" -enableFullMode -uninstall=rockfarm"));
        Set(un + "/WordThing", ("DisplayName", "Not a game"), ("InstallLocation", Dir("D", "Word")));

        var content = Dir("D", "MyXbox", "Xbox Farm", "Content");
        File.WriteAllText(Path.Combine(content, "MicrosoftGame.config"), "<Game><Identity Name=\"Maker.XboxFarm\"/><ShellVisuals DefaultDisplayName=\"Xbox Farm!\"/></Game>");
        File.WriteAllBytes(Path.Combine(_w.Root, "D", ".GamingRoot"), [(byte)'R', (byte)'G', (byte)'B', (byte)'X', 1, 0, 0, 0, .. Encoding.Unicode.GetBytes("MyXbox\0")]);

        var r = new StoreFinder(_w.Registry, _w.Folders, () => [Path.Combine(_w.Root, "D")]).FindAll();
        Assert.Empty(r.Problems);
        Assert.Equal(["BattleNet:farm_1:Blizz Farm", "Ea:{EA-1}:EA Farm", "Epic:Fern:Epic Farm", "Gog:11:Gog Farm", "Rockstar:rockfarm:Rock Farm",
            "Steam:100:Space Farm", "Steam:200:Moon \"Farm\"", "Ubisoft:33:Ubi Farm", "Xbox:Maker.XboxFarm:Xbox Farm!"],
            r.Games.Select(g => $"{g.Store}:{g.StoreId}:{g.Name}").Order(StringComparer.Ordinal));
    }

    [Fact]
    public void Works_with_no_stores_at_all() =>
        Assert.Empty(new StoreFinder(_w.Registry, _w.Folders, () => []).FindAll().Games);

    private const string List = """
        ---
        Space Farm:
          cloud: { steam: true, epic: false }
          files:
            <base>/save:
              tags: [save]
              when:
                - os: linux
            <winAppData>/Space Farm:
              tags: [config, save]
              when:
                - os: windows
                  store: steam
                - os: windows
                  store: epic
            <winDocuments>/Farm:
              tags: [config]
            <winDocuments>/Farm 2: {}
            <winDocuments>/Farm 3:
              tags: [config, somethingNew]
          id: { gogExtra: [7, 8], steamExtra: [101] }
          installDir: { SpaceFarm: {} }
          registry:
            HKEY_CURRENT_USER/Software/Maker/Farm:
              tags: [config]
          steam: { id: 100 }
          somethingNew: [1, { a: 2 }]
        Prey (2006): {}
        Prey (2017): {}
        Old Name:
          alias: Space Farm
        """;

    [Fact]
    public void Reads_the_location_list()
    {
        var r = ManifestParser.Parse(new StringReader(List));
        Assert.Equal(3, r.Games.Count);
        var g = r.Games[0];
        Assert.Equal([("<winAppData>/Space Farm", Tags.Settings | Tags.Save), ("<winDocuments>/Farm", Tags.Settings), ("<winDocuments>/Farm 2", Tags.None), ("<winDocuments>/Farm 3", Tags.None)],
            g.Files.Select(f => (f.Path, f.Tags)));
        Assert.Equal(["steam", "epic"], g.Files[0].Stores!);
        Assert.Equal([101, 100], g.SteamIds);
        Assert.Equal(["steam"], g.CloudStores);

        var c = new GameCatalog(r.Games, r.Aliases);
        GameMatch M(Store s, string id, string name, string? dir = null) => c.Match(new InstalledGame { Store = s, StoreId = id, Name = name, InstallDir = dir });
        Assert.Equal(MatchKind.ById, M(Store.Steam, "101", "?").Kind);
        Assert.Equal(MatchKind.ById, M(Store.Gog, "8", "?").Kind);
        Assert.Equal("Space Farm", M(Store.Epic, "x", "SPACE FARM™").Data?.Name);
        Assert.Equal("Space Farm", M(Store.Epic, "x", "Old name").Data?.Name);
        Assert.Equal("Space Farm", M(Store.Epic, "x", "Unknown", "/games/SpaceFarm").Data?.Name);
        Assert.Equal(MatchKind.None, M(Store.Epic, "x", "Prey").Kind); // Two games share the title, so it isn't guessed.
        Assert.Equal("Prey (2017)", M(Store.Epic, "x", "Prey (2017)").Data?.Name);
        Assert.Equal(["Space Farm"], c.Search("ace far").Select(x => x.Name));
    }

    private sealed class Web(Func<HttpRequestMessage, HttpResponseMessage> answer) : HttpMessageHandler
    {
        protected override Task<HttpResponseMessage> SendAsync(HttpRequestMessage r, CancellationToken c) => Task.FromResult(answer(r));
    }

    [Fact]
    public async Task Downloads_once_then_only_asks_for_changes_and_never_keeps_a_broken_list()
    {
        var body = new StringBuilder(List + "\n");
        for (var i = 0; i < 1200; i++) body.Append($"Game {i}: {{}}\n");
        var text = body.ToString();
        var asked = 0;
        var http = new HttpClient(new Web(r =>
        {
            asked++;
            if (r.Headers.IfNoneMatch.Any(t => t.Tag == "\"v1\"") && text.Length > 100) return new(HttpStatusCode.NotModified);
            var ok = new HttpResponseMessage(HttpStatusCode.OK) { Content = new StringContent(text) };
            ok.Headers.ETag = new("\"v1\"");
            return ok;
        }));
        var store = new CatalogStore(Path.Combine(_w.AppDir, "List"), http);
        Assert.Null(store.Load());
        Assert.Equal(1203, (await store.RefreshAsync())!.Games.Count);
        Assert.Null(await store.RefreshAsync());
        Assert.Equal(1203, store.Load()!.Games.Count);
        text = "Only: {}";
        await Assert.ThrowsAsync<InvalidDataException>(() => store.RefreshAsync());
        Assert.Equal(1203, store.Load()!.Games.Count);
        Assert.Equal(3, asked);
    }
}
