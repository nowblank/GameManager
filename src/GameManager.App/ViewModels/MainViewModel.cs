using System.Collections.ObjectModel;
using CommunityToolkit.Mvvm.ComponentModel;
using CommunityToolkit.Mvvm.Input;
using GameManager.Core.Data;
using GameManager.Core.Operations;
using GameManager.Core.Paths;
using GameManager.Core.Scanning;
using GameManager.Core.Stores;

namespace GameManager.App.ViewModels;

public sealed partial class MainViewModel(AppHost host) : ObservableObject
{
    private GameCatalog? _catalog;
    private AppSettings _settings = new();
    private List<GameViewModel> _all = [];
    private string? _steamDir;
    private bool _askingInterrupted;

    public AppHost Host { get; } = host;
    public GameScanner? Scanner { get; private set; }

    public ObservableCollection<GameViewModel> Games { get; } = [];
    [ObservableProperty, NotifyPropertyChangedFor(nameof(NothingSelected))] public partial GameViewModel? Selected { get; set; }
    [ObservableProperty] public partial string Filter { get; set; } = "";
    [ObservableProperty, NotifyPropertyChangedFor(nameof(IsBusy))] public partial string? Busy { get; set; }
    [ObservableProperty, NotifyPropertyChangedFor(nameof(HasOverlay))] public partial ReviewViewModel? Review { get; private set; }
    [ObservableProperty, NotifyPropertyChangedFor(nameof(HasOverlay))] public partial MatchViewModel? Matching { get; private set; }
    [ObservableProperty] public partial string ListStatus { get; private set; } = "";
    [ObservableProperty] public partial string? Problem { get; private set; }
    [ObservableProperty] public partial bool IsLoadingList { get; private set; }
    [ObservableProperty] public partial bool IsLooking { get; private set; }

    public bool IsBusy => Busy != null;
    public bool HasOverlay => Review != null || Matching != null;
    public bool NothingSelected => Selected == null;
    public bool HasList => _catalog != null;
    public bool NoGames => _all.Count == 0 && !IsLooking;
    public bool HasPractice => PracticeGame.Exists(Host.Folders);
    public string PracticeText => HasPractice ? "Remove practice game" : "Try a practice game";
    public string CountText => IsLooking ? "Looking for games" : _all.Count == 1 ? "1 game" : $"{_all.Count} games";

    public async Task Start()
    {
        _settings = Host.LoadSettings();
        _catalog = await Task.Run(() => { Host.Packs.CleanUp(); return Host.Lists.Load(); });
        await LookForGames();
        await AskAboutInterrupted();
        var last = Host.Lists.LastChecked;
        if (_catalog == null || last == null || DateTimeOffset.UtcNow - last > TimeSpan.FromDays(7)) await UpdateList();
        else ShowListStatus();
    }

    private void ShowListStatus() =>
        ListStatus = Host.Lists.LastChecked is { } d ? $"Location list checked {Words.Date(d)}" : "No location list yet";

    [RelayCommand]
    private async Task UpdateList()
    {
        if (IsLoadingList) return;
        IsLoadingList = true;
        ListStatus = "Getting the newest location list";
        try
        {
            if (await Host.Lists.RefreshAsync() is { } fresh)
            {
                // Never swap the pages while the user is in the middle of a step.
                while (HasOverlay || IsBusy || IsLooking) await Task.Delay(300);
                _catalog = fresh;
                await Rebuild();
            }
            Problem = null;
            ShowListStatus();
        }
        catch (Exception e) when (e is HttpRequestException or IOException or TaskCanceledException or InvalidDataException or UnauthorizedAccessException or YamlDotNet.Core.YamlException)
        {
            ListStatus = _catalog == null ? "No location list yet" : "Couldn't check for a newer list";
            if (_catalog == null) Problem = "The location list couldn't be downloaded. Check your internet connection, then press Update list.";
        }
        finally
        {
            IsLoadingList = false;
            foreach (var g in _all) g.SetMatch(g.Match);
        }
    }

    [RelayCommand]
    private async Task LookForGames()
    {
        if (IsLooking) return;
        IsLooking = true;
        OnPropertyChanged(nameof(CountText));
        try
        {
            var found = await Task.Run(() => new StoreFinder(Host.Registry, Host.Folders, Host.Drives).FindAll());
            _steamDir = found.SteamDir;
            _found = found.Games;
            Problem = found.Problems.Count > 0 ? string.Join(" ", found.Problems) : null;
        }
        finally { IsLooking = false; }
        await Rebuild();
    }

    private IReadOnlyList<InstalledGame> _found = [];

    /// <summary>Puts the list together from the stores, the games the user added and the backups.</summary>
    private async Task Rebuild()
    {
        var games = _found.ToList();
        var folders = games.Where(g => g.InstallDir != null).Select(g => PathUtil.Trim(g.InstallDir!)).ToHashSet(PathUtil.Comparer);
        foreach (var m in _settings.Added)
            if (folders.Add(PathUtil.Trim(m.Folder)))
                games.Add(new InstalledGame { Store = Store.Other, StoreId = m.Id, Name = m.Name, InstallDir = Directory.Exists(m.Folder) ? m.Folder : null });
        if (HasPractice) games.Add(PracticeGame.Game);
        var installed = games.Select(g => g.Key).ToHashSet();

        // A game that was removed can still have backups, and they shouldn't be hidden.
        foreach (var b in await Task.Run(Host.Backups.List))
            if (b.GameKey != PracticeGame.Game.Key && games.All(g => g.Key != b.GameKey)) games.Add(FromBackup(b));

        var catalog = _catalog ?? GameCatalog.Empty;
        var matches = games.ToDictionary(g => g.Key, g => MatchFor(g, catalog));
        Scanner = new GameScanner(catalog, Host.Folders, Host.Registry, _steamDir, Host.DataDir)
        {
            InstalledGames = games,
            InstalledDataNames = matches.Values.Where(m => m.Data != null).Select(m => m.Data!.Name).ToHashSet(),
        };
        var selected = Selected?.Game.Key;
        _all = [.. games.Select(g => new GameViewModel(this, g, matches[g.Key], installed.Contains(g.Key))).OrderBy(g => g.Name, StringComparer.CurrentCultureIgnoreCase)];
        ApplyFilter();
        Selected = _all.FirstOrDefault(g => g.Game.Key == selected) ?? Games.FirstOrDefault();
        foreach (var n in new[] { nameof(NoGames), nameof(CountText), nameof(HasPractice), nameof(PracticeText), nameof(HasList) }) OnPropertyChanged(n);
    }

    private GameMatch MatchFor(InstalledGame g, GameCatalog catalog)
    {
        if (g.Key == PracticeGame.Game.Key) return new(PracticeGame.Data, MatchKind.BuiltIn);
        if (_settings.Matches.TryGetValue(g.Key, out var name) && catalog.ByExactName(name) is { } chosen) return new(chosen, MatchKind.Chosen);
        return catalog.Match(g);
    }

    private static InstalledGame FromBackup(Backup b)
    {
        var cut = b.GameKey.IndexOf(':');
        var store = cut > 0 && Enum.TryParse<Store>(b.GameKey[..cut], out var s) ? s : Store.Other;
        return new InstalledGame { Store = store, StoreId = b.GameKey[(cut + 1)..], Name = b.GameName, InstallDir = Directory.Exists(b.InstallDir) ? b.InstallDir : null };
    }

    partial void OnFilterChanged(string value) => ApplyFilter();

    private void ApplyFilter()
    {
        var keep = Selected;
        Games.Clear();
        foreach (var g in _all)
            if (Filter.Trim().Length == 0 || g.Name.Contains(Filter.Trim(), StringComparison.OrdinalIgnoreCase)) Games.Add(g);
        if (keep != null && Games.Contains(keep)) Selected = keep;
    }

    partial void OnSelectedChanged(GameViewModel? value) => _ = value?.Refresh();

    public GameRoots GuardRoots(InstalledGame game) => Scanner!.RootsFor(game);
    public PathGuard GuardFor(InstalledGame game) => Scanner!.GuardFor(game);

    public async Task<bool> Ask(ReviewViewModel review)
    {
        Review = review;
        try { return await review.Ask(); }
        finally { Review = null; }
    }

    public async Task<GameData?> AskWhichGame(string name)
    {
        if (_catalog == null) return null;
        Matching = new MatchViewModel(_catalog, name);
        try { return await Matching.Ask(); }
        finally { Matching = null; }
    }

    public void RememberMatch(InstalledGame game, GameData data)
    {
        _settings.Matches[game.Key] = data.Name;
        SaveSettings();
    }

    private void SaveSettings()
    {
        try { Host.SaveSettings(_settings); }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException) { Problem = $"Your choice couldn't be saved. ({e.Message})"; }
    }

    [RelayCommand]
    private async Task AddGame()
    {
        if (await Host.Picker.PickFolder("Pick the folder the game is installed in") is not { } folder) return;
        folder = PathUtil.Trim(folder);
        var parent = Path.GetDirectoryName(folder);
        if (parent == null || Host.Folders.All().Any(p => PathUtil.IsSameOrInside(p, folder)))
        {
            Problem = "That folder holds more than one game or program. Pick the game's own folder.";
            return;
        }
        if (_all.FirstOrDefault(g => g.Game.InstallDir is { } d && PathUtil.Same(d, folder)) is { } known) { Selected = known; return; }
        var added = new ManualGame(Guid.NewGuid().ToString("N")[..12], Path.GetFileName(folder), folder);
        _settings.Added.Add(added);
        SaveSettings();
        Filter = "";
        await Rebuild();
        Selected = _all.FirstOrDefault(g => g.Game.StoreId == added.Id);
        if (Selected is { Match.Data: null } s && HasList) await s.ChangeMatchCommand.ExecuteAsync(null);
    }

    [RelayCommand]
    private async Task TogglePractice()
    {
        try
        {
            if (HasPractice)
            {
                await Task.Run(() =>
                {
                    PracticeGame.Remove(Host.Folders);
                    foreach (var b in Host.Backups.List().Where(b => b.GameKey == PracticeGame.Game.Key)) Host.Backups.Delete(b.Id);
                });
                await Rebuild();
                return;
            }
            await Task.Run(() => PracticeGame.Create(Host.Folders));
            Filter = "";
            await Rebuild();
            Selected = _all.FirstOrDefault(g => g.Game.Key == PracticeGame.Game.Key);
        }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException) { Problem = $"The practice game couldn't be changed. ({e.Message})"; }
    }

    [RelayCommand] private void CloseProblem() => Problem = null;
    [RelayCommand] private void OpenBackups() { Directory.CreateDirectory(Host.Backups.Folder); AppHost.OpenFolder(Host.Backups.Folder); }
    [RelayCommand] private void OpenCredits() => AppHost.OpenWeb("https://github.com/mtkennerly/ludusavi-manifest");
    [RelayCommand] private void OpenWikiHome() => AppHost.OpenWeb("https://www.pcgamingwiki.com/");

    /// <summary>After a crash or a power cut, offers to put back what the unfinished step had moved.</summary>
    public async Task AskAboutInterrupted()
    {
        if (_askingInterrupted || Scanner == null) return;
        _askingInterrupted = true;
        try
        {
            foreach (var b in await Task.Run(Host.Changer.FindInterrupted))
            {
                var game = _all.FirstOrDefault(g => g.Game.Key == b.GameKey)?.Game ?? FromBackup(b);
                var yes = await Ask(new ReviewViewModel
                {
                    Title = $"The last step for {b.GameName} didn't finish",
                    Intro = $"It started on {Words.Date(b.Created)} and was cut off, so some files may be missing. The app has a full copy and can put everything back as it was.",
                    YesText = "Put everything back", NoText = "Decide later",
                });
                if (!yes) continue;
                Busy = "Putting everything back";
                try
                {
                    await Task.Run(() => Host.Changer.UndoInterrupted(game, b, GuardRoots(game), GuardFor(game)));
                    Problem = $"Everything for {b.GameName} is back as it was.";
                }
                catch (GameChangeException e) { Problem = e.Message; }
                finally { Busy = null; }
                if (Selected != null) await Selected.Refresh();
            }
        }
        finally { _askingInterrupted = false; }
    }
}
