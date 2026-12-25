using System.Net;
using System.Text;
using Avalonia;
using Avalonia.Controls;
using Avalonia.Headless;
using Avalonia.Styling;
using Avalonia.Threading;
using Avalonia.VisualTree;
using GameManager.App;
using GameManager.App.ViewModels;
using GameManager.App.Views;
using GameManager.Core.Data;
using GameManager.Core.Operations;
using GameManager.Core.Paths;
using GameManager.Tests;

namespace GameManager.UiTests;

/// <summary>Opens the real window on a made-up PC and presses the real buttons.</summary>
public sealed class WindowTests : IDisposable
{
    private static readonly HeadlessUnitTestSession Session = HeadlessUnitTestSession.StartNew(typeof(TestApp));

    public static class TestApp
    {
        public static AppBuilder BuildAvaloniaApp() => AppBuilder.Configure<App.App>().UseSkia().UseHeadless(new AvaloniaHeadlessPlatformOptions { UseHeadlessDrawing = false });
    }

    private const string List = """
        Space Farm:
          cloud: { steam: true }
          files:
            <winAppData>/Space Farm: { tags: [config] }
            <winAppData>/Space Farm/Slots: { tags: [save] }
            <winAppData>/Space Farm/data.bin: {}
            <base>/config: { tags: [config] }
            <winDir>/farm.ini: { tags: [config] }
          steam: { id: 100 }
        Moon Farm (2005): { files: { <winDocuments>/Moon Farm: { tags: [config, save] } } }
        Moon Farm (2012): {}

        """;

    private sealed class Web : HttpMessageHandler
    {
        public bool Offline;
        protected override Task<HttpResponseMessage> SendAsync(HttpRequestMessage r, CancellationToken c)
        {
            if (Offline) throw new HttpRequestException("offline");
            var body = new StringBuilder(List);
            for (var i = 0; i < 1000; i++) body.Append($"Filler {i}: {{}}\n");
            return Task.FromResult(new HttpResponseMessage(HttpStatusCode.OK) { Content = new StringContent(body.ToString()) });
        }
    }

    private sealed class Picks : IPicker
    {
        public string? Folder, Save, Open;
        public Task<string?> PickFolder(string t) => Task.FromResult(Folder);
        public Task<string?> PickSaveFile(string t, string n) => Task.FromResult(Save);
        public Task<string?> PickOpenFile(string t) => Task.FromResult(Open);
    }

    private readonly World _w = new();
    private readonly Web _web = new();
    private readonly Picks _picks = new();
    public void Dispose() => _w.Dispose();

    private void FillPc()
    {
        _w.Registry.Set("HKEY_CURRENT_USER/Software/Valve/Steam", "SteamPath", _w.SteamDir);
        File.WriteAllText(Path.Combine(_w.SteamDir, "steamapps", "appmanifest_100.acf"), "\"AppState\" { \"appid\" \"100\" \"name\" \"Space Farm\" \"installdir\" \"Space Farm\" }");
        foreach (var (id, name) in new[] { ("11", "Harbor Lights"), ("12", "Tiny Rail Yard"), ("13", "Moon Farm") })
        {
            var dir = Directory.CreateDirectory(Path.Combine(_w.Root, "D", "GOG", name)).FullName;
            _w.Registry.Set($"HKEY_LOCAL_MACHINE/SOFTWARE/WOW6432Node/GOG.com/Games/{id}", "gameName", name);
            _w.Registry.Set($"HKEY_LOCAL_MACHINE/SOFTWARE/WOW6432Node/GOG.com/Games/{id}", "path", dir);
        }
        _w.File(Anchor.Roaming, "Space Farm/options.ini", "volume=1");
        _w.File(Anchor.Roaming, "Space Farm/controls.ini", "jump=space");
        _w.File(Anchor.Roaming, "Space Farm/Slots/one.dat", "level 40");
        _w.File(Anchor.Roaming, "Space Farm/data.bin", "?");
        _w.File(Anchor.Install, "config/default.ini", "came with the game");
    }

    private Task Run(Func<MainWindow, MainViewModel, Task> test, bool dark = false) => Session.Dispatch(async () =>
    {
        Application.Current!.RequestedThemeVariant = dark ? ThemeVariant.Dark : ThemeVariant.Light;
        var host = new AppHost
        {
            Folders = _w.Folders, Registry = _w.Registry, Running = new RunningPrograms(() => _w.Programs), Drives = () => [],
            DataDir = _w.AppDir, Lists = new CatalogStore(Path.Combine(_w.AppDir, "Locations"), new HttpClient(_web)), Ops = _w.Ops, Picker = _picks,
        };
        var vm = new MainViewModel(host);
        var window = new MainWindow { DataContext = vm };
        window.Show();
        await Until(() => vm.Review != null || !vm.IsLoadingList && !vm.IsLooking && vm.ListStatus != "" && vm.Selected?.IsScanning != true);
        try { await test(window, vm); }
        finally { window.Close(); }
        return 0;
    }, CancellationToken.None);

    private static async Task Until(Func<bool> done)
    {
        for (var i = 0; i < 1000; i++)
        {
            Dispatcher.UIThread.RunJobs();
            if (done()) return;
            await Task.Delay(10);
        }
        Assert.Fail("The window never got there.");
    }

    private static Button Find(Window w, string text) =>
        w.GetVisualDescendants().OfType<Button>().LastOrDefault(b => b.IsEffectivelyVisible && b.IsEffectivelyEnabled && Equals(b.Content, text))
        ?? throw new InvalidOperationException($"No button \"{text}\" to press.");

    private static async Task Press(Window w, string text)
    {
        Dispatcher.UIThread.RunJobs();
        var b = Find(w, text);
        b.BringIntoView();
        Dispatcher.UIThread.RunJobs();
        var at = b.TranslatePoint(new Point(b.Bounds.Width / 2, b.Bounds.Height / 2), w)!.Value;
        w.MouseDown(at, Avalonia.Input.MouseButton.Left);
        w.MouseUp(at, Avalonia.Input.MouseButton.Left);
        await Task.Delay(20);
        Dispatcher.UIThread.RunJobs();
    }

    private static bool Shows(Window w, string text) =>
        w.GetVisualDescendants().OfType<TextBlock>().Any(t => t.IsEffectivelyVisible && (t.Text ?? t.Inlines?.Text ?? "").Contains(text));

    private static async Task Picture(Window w, string name)
    {
        if (Environment.GetEnvironmentVariable("GM_PICTURES") is not { Length: > 0 } folder) return;
        for (var i = 0; i < 5; i++) { Dispatcher.UIThread.RunJobs(); AvaloniaHeadlessPlatform.ForceRenderTimerTick(); await Task.Delay(30); }
        Directory.CreateDirectory(folder);
#pragma warning disable CS0618
        w.CaptureRenderedFrame()!.Save(Path.Combine(folder, name + ".png"));
#pragma warning restore CS0618
    }

    private static void Select(MainViewModel vm, string name) => vm.Selected = vm.Games.Single(g => g.Name == name);

    [Theory]
    [InlineData(false)]
    [InlineData(true)]
    public Task Reset_then_restore(bool dark)
    {
        FillPc();
        var before = _w.Snapshot();
        return Run(async (w, vm) =>
        {
            Assert.Equal(["Harbor Lights", "Moon Farm", "Space Farm", "Tiny Rail Yard"], vm.Games.Select(g => g.Name));
            Select(vm, "Space Farm");
            await Until(() => vm.Selected!.IsReady);
            await Picture(w, dark ? "page-dark" : "page");
            await Press(w, "Reset settings");
            await Until(() => vm.Review != null);
            var lines = vm.Review!.Lines;
            Assert.Equal([true, false], lines.Select(l => l.IsTicked)); // The one in the install folder starts unticked.
            Assert.Equal(2, vm.Review.Kept.Count);
            await Picture(w, dark ? "review-dark" : "review");
            Assert.Equal(before, _w.Snapshot()); // Nothing happens before the yes.
            await Press(w, "Reset settings");
            await Until(() => vm.Selected!.Result != null && vm.Selected.HasBackups);
            Assert.False(vm.Selected!.ResultIsProblem, vm.Selected.Result);
            Assert.False(File.Exists(_w.P(Anchor.Roaming, "Space Farm/options.ini")));
            Assert.True(File.Exists(_w.P(Anchor.Roaming, "Space Farm/Slots/one.dat")));
            Assert.True(File.Exists(_w.P(Anchor.Install, "config/default.ini")));
            await Picture(w, dark ? "after-dark" : "after");
            await Press(w, "Restore");
            await Until(() => vm.Review != null);
            await Press(w, "Restore");
            await Until(() => vm.Selected.Result?.Contains("restored") == true && !vm.IsBusy);
            Assert.Equal(before, _w.Snapshot());
        }, dark);
    }

    [Fact]
    public Task Cancel_changes_nothing_and_clear_everything_needs_the_tick()
    {
        FillPc();
        var before = _w.Snapshot();
        return Run(async (w, vm) =>
        {
            Select(vm, "Space Farm");
            await Until(() => vm.Selected!.IsReady);
            await Press(w, "Reset settings");
            await Until(() => vm.Review != null);
            await Press(w, "Cancel");
            await Until(() => vm.Review == null);
            await Press(w, "Clear everything");
            await Until(() => vm.Review != null);
            await Picture(w, "clear");
            Assert.False(vm.Review!.YesCommand.CanExecute(null));
            Assert.Equal(before, _w.Snapshot());
            vm.Review.HasConsent = true;
            await Press(w, "Clear everything");
            await Until(() => vm.Selected!.Result != null);
            Assert.False(Directory.Exists(_w.P(Anchor.Roaming, "Space Farm")));
        });
    }

    [Fact]
    public Task Export_then_import()
    {
        FillPc();
        return Run(async (w, vm) =>
        {
            Select(vm, "Space Farm");
            await Until(() => vm.Selected!.IsReady);
            _picks.Save = _picks.Open = Path.Combine(_w.AppDir, "saves.zip");
            await Press(w, "Export saves");
            await Until(() => vm.Review != null);
            await Press(w, "Choose where to save it");
            await Until(() => vm.Selected!.Result != null && !vm.IsBusy);
            Assert.True(File.Exists(_picks.Save));
            var save = _w.File(Anchor.Roaming, "Space Farm/Slots/one.dat", "level 1");
            await Press(w, "Import saves");
            await Until(() => vm.Review != null);
            await Picture(w, "import");
            await Press(w, "Import saves");
            await Until(() => vm.Selected!.Result?.Contains("imported") == true);
            Assert.Equal("level 40", File.ReadAllText(save));
        });
    }

    [Fact]
    public Task A_running_game_is_explained()
    {
        FillPc();
        return Run(async (w, vm) =>
        {
            Select(vm, "Space Farm");
            await Until(() => vm.Selected!.IsReady);
            _w.Programs.Add(("farm", _w.P(Anchor.Install, "farm.exe")));
            await Press(w, "Reset settings");
            await Until(() => vm.Review != null);
            await Press(w, "Reset settings");
            await Until(() => vm.Selected!.Result != null);
            Assert.True(vm.Selected!.ResultIsProblem);
            Assert.True(Shows(w, "is still running"));
            await Picture(w, "running");
        });
    }

    [Fact]
    public Task A_title_shared_by_two_games_is_asked_about_and_remembered()
    {
        FillPc();
        _w.File(Anchor.Documents, "Moon Farm/all.dat");
        return Run(async (w, vm) =>
        {
            Select(vm, "Moon Farm");
            Assert.True(vm.Selected!.NoData);
            await Press(w, "Pick the game");
            await Until(() => vm.Matching != null);
            await Picture(w, "which-game");
            vm.Matching!.PickCommand.Execute(vm.Matching.Results.Single(r => r.Name == "Moon Farm (2005)"));
            await Until(() => vm.Selected.IsReady);
            Assert.False(vm.Selected.ResetCommand.CanExecute(null)); // Settings and saves are together, so there's no safe reset.
            Assert.Equal("Moon Farm (2005)", vm.Host.LoadSettings().Matches["Gog:13"]);
        });
    }

    [Fact]
    public Task Practice_game_works_with_no_games_and_no_internet()
    {
        _web.Offline = true;
        return Run(async (w, vm) =>
        {
            Assert.Contains("internet", vm.Problem);
            Assert.True(vm.NoGames);
            await Picture(w, "empty");
            await Press(w, "Try a practice game");
            await Until(() => vm.Selected?.IsReady == true);
            await Picture(w, "practice");
            await Press(w, "Reset settings");
            await Until(() => vm.Review != null);
            await Press(w, "Reset settings");
            await Until(() => vm.Selected!.Result != null);
            var saves = _w.P(Anchor.Local, "Game Manager Practice Game/Saves");
            Assert.Equal(2, Directory.GetFiles(saves).Length);
            Assert.False(File.Exists(_w.P(Anchor.Local, "Game Manager Practice Game/settings.ini")));
            await Press(w, "Remove practice game");
            await Until(() => vm.NoGames);
            Assert.False(Directory.Exists(_w.P(Anchor.Local, "Game Manager Practice Game")));
            Assert.Empty(vm.Host.Backups.List());
        });
    }

    [Fact]
    public async Task An_interrupted_step_is_offered_back_at_the_next_start()
    {
        FillPc();
        var before = _w.Snapshot();
        await Run(async (w, vm) =>
        {
            Select(vm, "Space Farm");
            await Until(() => vm.Selected!.IsReady);
            await Press(w, "Reset settings");
            await Until(() => vm.Review != null);
            await Press(w, "Reset settings");
            await Until(() => vm.Selected!.Result != null && !vm.IsBusy);
        });
        // As if the power went out before the last note was written.
        _w.Backups.Save(_w.Backups.List().Single() with { State = BackupState.Changing });
        await Run(async (w, vm) =>
        {
            await Until(() => vm.Review != null);
            await Picture(w, "interrupted");
            await Press(w, "Put everything back");
            await Until(() => vm.Problem?.Contains("back as it was") == true);
            Assert.Equal(before, _w.Snapshot());
            Assert.Empty(vm.Host.Changer.FindInterrupted());
        });
    }

    [Fact]
    public Task Adding_a_shared_folder_as_a_game_is_refused()
    {
        FillPc();
        return Run(async (w, vm) =>
        {
            _picks.Folder = _w.Folders.Documents;
            await Press(w, "Add game");
            await Until(() => vm.Problem != null);
            _picks.Folder = Path.GetDirectoryName(_w.Folders.Home);
            vm.Problem?.ToString();
            await Press(w, "Add game");
            Assert.Equal(4, vm.Games.Count);
            _picks.Folder = Directory.CreateDirectory(Path.Combine(_w.Root, "D", "Loose", "Old Pinball")).FullName;
            await Press(w, "Add game");
            await Until(() => vm.Matching != null);
            vm.Matching!.CancelCommand.Execute(null);
            Assert.Equal("Old Pinball", vm.Selected!.Name);
            Assert.Single(vm.Host.LoadSettings().Added);
        });
    }
}
