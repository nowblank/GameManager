using GameManager.Core.Data;
using GameManager.Core.Paths;
using GameManager.Core.Registry;
using GameManager.Core.Scanning;
using GameManager.Core.Stores;
using static GameManager.Tests.World;

namespace GameManager.Tests;

public sealed class ScanTests : IDisposable
{
    private readonly World _w = new();
    public void Dispose() => _w.Dispose();

    private static DataKind? KindOf(GameScan s, string file) => s.Groups.FirstOrDefault(g => g.Files.Any(f => f.FullPath == file))?.Kind;

    [Fact]
    public void A_save_inside_a_settings_folder_is_a_save()
    {
        var ini = _w.File(Anchor.Roaming, "Space Farm/options.ini");
        var save = _w.File(Anchor.Roaming, "Space Farm/Slots/one.dat");
        var s = _w.Scan(Data(L("<winAppData>/Space Farm", Tags.Settings), L("<winAppData>/Space Farm/Slots", Tags.Save)));
        Assert.Equal(DataKind.Settings, KindOf(s, ini));
        Assert.Equal(DataKind.Save, KindOf(s, save));
    }

    [Fact]
    public void A_named_settings_file_inside_a_save_folder_is_settings()
    {
        var ini = _w.File(Anchor.Roaming, "Space Farm/options.ini");
        var save = _w.File(Anchor.Roaming, "Space Farm/one.dat");
        var s = _w.Scan(Data(L("<winAppData>/Space Farm", Tags.Save), L("<winAppData>/Space Farm/options.ini", Tags.Settings)));
        Assert.Equal(DataKind.Settings, KindOf(s, ini));
        Assert.Equal(DataKind.Save, KindOf(s, save));
    }

    [Theory]
    [InlineData(Tags.Settings | Tags.Save, DataKind.Mixed)]
    [InlineData(Tags.None, DataKind.Unknown)]
    public void Both_or_no_label_is_never_plain_settings(Tags tags, DataKind expected)
    {
        var f = _w.File(Anchor.Local, "Space Farm/a.bin");
        Assert.Equal(expected, KindOf(_w.Scan(Data(L("<winLocalAppData>/Space Farm", tags))), f));
        Assert.Equal(expected, KindOf(_w.Scan(Data(L("<winLocalAppData>/Space Farm", Tags.Settings), L("<home>/AppData/Local/Space Farm", tags))), f));
    }

    [Theory]
    [InlineData("SaveGames/world1.bin")]
    [InlineData("data/slot 3/x.bin")]
    [InlineData("hero.sav")]
    [InlineData("Autosave_2.dat")]
    public void A_settings_folder_with_something_named_like_a_save_keeps_it(string rel)
    {
        var f = _w.File(Anchor.Local, "Space Farm/" + rel);
        var ini = _w.File(Anchor.Local, "Space Farm/Saved/Config/Engine.ini");
        var s = _w.Scan(Data(L("<winLocalAppData>/Space Farm", Tags.Settings)));
        Assert.Equal(DataKind.LooksLikeSave, KindOf(s, f));
        Assert.Equal(DataKind.Settings, KindOf(s, ini));
        Assert.False(s.SaveLocationsKnown);
    }

    [Theory]
    [InlineData("<winDocuments>")]
    [InlineData("<winDocuments>/")]
    [InlineData("<winDocuments>/*")]
    [InlineData("<winDocuments>/**")]
    [InlineData("<winDocuments>/**/*.ini")]
    [InlineData("<winDocuments>/*.sav")]
    [InlineData("<winDocuments>/<storeUserId>")]
    [InlineData("<winDocuments>/My Games")]
    [InlineData("<winDocuments>/../secret")]
    [InlineData("<winDocuments>/Space Farm/../../secret")]
    [InlineData("<winDocuments>/Space Farm/..")]
    [InlineData("<winDocuments>/./.")]
    [InlineData("<winAppData>/Microsoft/Windows")]
    [InlineData("<winLocalAppData>/Packages")]
    [InlineData("<winLocalAppData>/GameManager/Backups")]
    [InlineData("<home>")]
    [InlineData("<home>/AppData")]
    [InlineData("<home>/AppData/Local")]
    [InlineData("<home>/Documents")]
    [InlineData("<home>/Desktop/x.txt")]
    [InlineData("<home>/*")]
    [InlineData("<winDir>/win.ini")]
    [InlineData("<winPublic>/Documents")]
    [InlineData("<base>")]
    [InlineData("<base>/*")]
    [InlineData("<base>/**")]
    [InlineData("<base>/*.*")]
    [InlineData("<base>/..")]
    [InlineData("<root>")]
    [InlineData("<root>/<game>")]
    [InlineData("<root>/userdata")]
    [InlineData("<root>/userdata/<storeUserId>")]
    [InlineData("<root>/userdata/<storeUserId>/999/remote")]
    [InlineData("<root>/steamapps")]
    [InlineData("C:/")]
    [InlineData("C:/Windows")]
    [InlineData("/etc")]
    [InlineData("Windows")]
    [InlineData("")]
    [InlineData("<unknownThing>/x")]
    public void Broad_or_odd_places_are_refused(string path)
    {
        _w.File(Anchor.Documents, "taxes.ini"); _w.File(Anchor.Documents, "other.sav"); _w.File(Anchor.Documents, "My Games/Other/a.ini");
        _w.File(Anchor.Documents, "12345678/x"); _w.File(Anchor.Home, "secret"); _w.File(Anchor.Home, "Desktop/x.txt");
        _w.File(Anchor.Roaming, "Microsoft/Windows/x"); _w.File(Anchor.Local, "Packages/x/y"); _w.File(Anchor.Local, "GameManager/Backups/x");
        _w.File(Anchor.Install, "game.exe"); _w.File(Anchor.Install, "data/pak.bin"); _w.File(Anchor.Public, "Documents/x");
        _w.File(Anchor.Steam, "userdata/12345678/999/remote/x"); _w.File(Anchor.Steam, "userdata/12345678/100/remote/x");
        var s = _w.Scan(Data(L(path, Tags.Settings)));
        Assert.Empty(s.Groups);
    }

    [Fact]
    public void Real_places_are_accepted()
    {
        string[] wanted =
        [
            _w.File(Anchor.Documents, "My Games/Space Farm/a.ini"), _w.File(Anchor.LocalLow, "Maker/Space Farm/a.ini"),
            _w.File(Anchor.SavedGames, "Space Farm/a.ini"), _w.File(Anchor.Home, ".spacefarm/a.ini"), _w.File(Anchor.ProgramData, "Space Farm/a.ini"),
            _w.File(Anchor.Steam, "userdata/12345678/100/remote/a.ini"), _w.File(Anchor.Install, "cfg/a.ini"),
            _w.File(Anchor.Documents, "SpaceFarm_1.ini"), _w.File(Anchor.Local, "Packages/Maker.SpaceFarm_x1/LocalState/a.ini"),
        ];
        var s = _w.Scan(Data(L("<winDocuments>/My Games/Space Farm", Tags.Settings), L("<home>/AppData/LocalLow/Maker/Space Farm/*.ini", Tags.Settings),
            L("<home>/Saved Games/Space Farm", Tags.Settings), L("<home>/.spacefarm", Tags.Settings), L("<winProgramData>/Space Farm/**/*.ini", Tags.Settings),
            L("<root>/userdata/<storeUserId>/100/remote", Tags.Settings), L("<base>/cfg", Tags.Settings), L("<winDocuments>/SpaceFarm_*.ini", Tags.Settings),
            L("<winLocalAppData>/Packages/Maker.SpaceFarm_x1/LocalState", Tags.Settings)));
        Assert.Equal(wanted.Order(), s.Groups.SelectMany(g => g.Files).Select(f => f.FullPath).Order());
        Assert.Empty(s.Skipped);
    }

    [Fact]
    public void Links_are_not_followed_or_taken()
    {
        var outside = _w.File(Anchor.Documents, "Family/photo.ini");
        _w.File(Anchor.Roaming, "Space Farm/a.ini");
        Link(_w.P(Anchor.Roaming, "Space Farm/linked"), Path.GetDirectoryName(outside)!);
        Link(_w.P(Anchor.Roaming, "Other Farm"), Path.GetDirectoryName(outside)!);
        var s = _w.Scan(Data(L("<winAppData>/Space Farm", Tags.Settings), L("<winAppData>/Space Farm/**/*.ini", Tags.Settings),
            L("<winAppData>/Other Farm", Tags.Settings), L("<winAppData>/Other Farm/photo.ini", Tags.Settings)));
        var file = Assert.Single(s.Groups.SelectMany(g => g.Files));
        Assert.EndsWith("a.ini", file.FullPath);
        Assert.Contains(s.Skipped, x => x.Reason.Contains("link"));
    }

    internal static void Link(string link, string target)
    {
        try { Directory.CreateSymbolicLink(link, target); }
        catch (IOException) when (OperatingSystem.IsWindows())
        {
            // Without developer mode Windows only allows junctions, which matter just as much here.
            using var p = System.Diagnostics.Process.Start(new System.Diagnostics.ProcessStartInfo("cmd.exe", $"/c mklink /J \"{link}\" \"{target}\"") { CreateNoWindow = true, RedirectStandardOutput = true })!;
            p.WaitForExit();
        }
        Assert.True(PathUtil.IsLink(new DirectoryInfo(link)));
    }

    [Fact]
    public void A_folder_that_holds_another_game_is_flagged()
    {
        _w.File(Anchor.Documents, "Maker/a.ini");
        var mine = Data(L("<winDocuments>/Maker", Tags.Settings));
        var other = new GameData { Name = "Sky Farm", Files = [L("<home>/Documents/Maker/Sky Farm", Tags.Save)] };
        var s = _w.Scanner(mine, other).Scan(_w.Game, mine);
        Assert.Equal(["Sky Farm"], Assert.Single(s.Groups).SharedWith);
    }

    [Fact]
    public void Another_games_install_folder_is_refused()
    {
        _w.File(Anchor.Documents, "Farm/Other/game.ini");
        var data = Data(L("<winDocuments>/Farm", Tags.Settings), L("<winDocuments>/Farm/Other/game.ini", Tags.Settings));
        var scanner = _w.Scanner(data);
        scanner.InstalledGames = [_w.Game, new InstalledGame { Store = Store.Other, StoreId = "o", Name = "Other", InstallDir = _w.P(Anchor.Documents, "Farm/Other") }];
        Assert.Empty(scanner.Scan(_w.Game, data).Groups);
    }

    [Fact]
    public void Only_places_for_this_store_are_used()
    {
        _w.File(Anchor.Local, "Farm A/a.ini"); _w.File(Anchor.Local, "Farm B/a.ini");
        var s = _w.Scan(Data(L("<winLocalAppData>/Farm A", Tags.Settings, "steam", "gog"), L("<winLocalAppData>/Farm B", Tags.Settings, "epic")));
        Assert.Equal("<winLocalAppData>/Farm A", Assert.Single(s.Groups).Location);
    }

    [Fact]
    public void Saves_of_another_stores_copy_are_still_kept()
    {
        var f = _w.File(Anchor.Local, "Farm/progress/a.bin");
        var s = _w.Scan(Data(L("<winLocalAppData>/Farm", Tags.Settings), L("<winLocalAppData>/Farm/progress", Tags.Save, "epic")));
        Assert.Equal(DataKind.LooksLikeSave, KindOf(s, f));
    }

    [Fact]
    public void Xbox_save_containers_are_left_alone()
    {
        _w.File(Anchor.Local, "Packages/Maker.Farm_x1/SystemAppData/wgs/0001/container.index");
        _w.File(Anchor.Local, "Packages/Maker.Farm_x1/LocalState/a.ini");
        var s = _w.Scan(Data(L("<winLocalAppData>/Packages/Maker.Farm_x1/SystemAppData/wgs", Tags.Save), L("<winLocalAppData>/Packages/Maker.Farm_x1", Tags.Settings)));
        Assert.DoesNotContain(s.Settings.SelectMany(g => g.Files), f => f.FullPath.Contains("wgs"));
        Assert.Contains(s.Skipped, x => x.Reason.Contains("Xbox"));
    }

    [Theory]
    [InlineData("HKEY_CURRENT_USER/Software")]
    [InlineData("HKEY_CURRENT_USER/Software/")]
    [InlineData("HKEY_CURRENT_USER")]
    [InlineData("HKEY_CURRENT_USER/Software/Microsoft/Windows")]
    [InlineData("HKEY_CURRENT_USER/Software/Valve")]
    [InlineData("HKEY_CURRENT_USER/Software/Wow6432Node")]
    [InlineData("HKEY_CURRENT_USER/Software/Wow6432Node/Microsoft")]
    [InlineData("HKEY_CURRENT_USER/Environment/Farm")]
    [InlineData("HKEY_LOCAL_MACHINE/Software/Farm")]
    public void Broad_registry_keys_are_refused(string key)
    {
        _w.Registry.Set(key.TrimEnd('/'), "a", "1");
        Assert.NotNull(RegistryGuard.Check(key));
        Assert.Empty(_w.Scan(Data() with { Registry = [L(key, Tags.Settings)] }).Groups);
    }

    [Fact]
    public void A_registry_key_with_saves_inside_is_not_plain_settings()
    {
        _w.Registry.Set("HKEY_CURRENT_USER/Software/Maker/Farm", "volume", "1");
        _w.Registry.Set("HKEY_CURRENT_USER/Software/Maker/Farm/Saves", "one", "1");
        var s = _w.Scan(Data() with { Registry = [L("HKEY_CURRENT_USER/Software/Maker/Farm", Tags.Settings), L("HKEY_CURRENT_USER/Software/Maker/Farm/Saves", Tags.Save)] });
        Assert.Empty(s.Settings);
    }
}
