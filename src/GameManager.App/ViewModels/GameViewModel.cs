using System.Collections.ObjectModel;
using CommunityToolkit.Mvvm.ComponentModel;
using CommunityToolkit.Mvvm.Input;
using GameManager.Core.Data;
using GameManager.Core.Operations;
using GameManager.Core.Paths;
using GameManager.Core.Scanning;
using GameManager.Core.Stores;

namespace GameManager.App.ViewModels;

public sealed class BackupLine(Backup backup)
{
    public Backup Backup => backup;
    public string Title => Words.Date(backup.Created);
    public string Detail => $"{Words.Reason(backup)} · {Words.Amount(backup.Files.Count, backup.Registry.Sum(k => k.Key.CountValues()), backup.Size)}"
                            + (backup.IncludesSaves ? " · with saves" : "");
}

/// <summary>One game: its line in the list and its page.</summary>
public sealed partial class GameViewModel(MainViewModel main, InstalledGame game, GameMatch match, bool isInstalled) : ObservableObject
{
    public InstalledGame Game { get; } = game;
    public string Name => Game.Name;
    public string Initial => Name.FirstOrDefault(char.IsLetterOrDigit) is var c && c != 0 ? char.ToUpperInvariant(c).ToString() : "?";
    public string StoreName => isInstalled ? Game.Store.Display() : "Not installed";
    public string Place => Game == PracticeGame.Game ? "Made-up files, safe to try every button on" : Game.InstallDir ?? "Not installed right now";

    [ObservableProperty]
    [NotifyPropertyChangedFor(nameof(MatchText), nameof(HasData), nameof(NoData), nameof(CanOpenWiki), nameof(CanChangeMatch), nameof(NoDataText))]
    public partial GameMatch Match { get; private set; } = match;

    [ObservableProperty]
    [NotifyPropertyChangedFor(nameof(IsReady), nameof(SettingsText), nameof(SavesText), nameof(Notices), nameof(Found), nameof(Skipped), nameof(HasFound), nameof(HasSkipped))]
    [NotifyCanExecuteChangedFor(nameof(ResetCommand), nameof(ClearCommand), nameof(ExportCommand), nameof(ImportCommand), nameof(OpenSavesCommand))]
    public partial GameScan? Scan { get; private set; }

    [ObservableProperty] public partial bool IsScanning { get; private set; }
    [ObservableProperty] public partial string? Result { get; private set; }
    [ObservableProperty] public partial bool ResultIsProblem { get; private set; }
    public ObservableCollection<BackupLine> Backups { get; } = [];
    public bool HasBackups => Backups.Count > 0;

    public bool HasData => Match.Data is { HasLocations: true };
    public bool NoData => !HasData && !main.IsLoadingList;
    public bool IsReady => Scan != null;
    public bool CanOpenWiki => Match.Data != null && Match.Kind != MatchKind.BuiltIn;
    public bool CanChangeMatch => Match.Kind != MatchKind.BuiltIn && main.HasList;

    public string MatchText => Match switch
    {
        { Kind: MatchKind.BuiltIn } => "",
        { Data: null } => main.HasList ? "Not matched to a game on PCGamingWiki yet" : "Waiting for the location list",
        { Kind: MatchKind.ByName, Data: var d } => $"Matched by name to \"{d.Name}\" on PCGamingWiki",
        { Data: var d } => $"Locations for \"{d!.Name}\" from PCGamingWiki",
    };

    public string NoDataText => !main.HasList
        ? "The app needs the location list before it can help with this game. Connect to the internet and press Update list."
        : Match.Data == null
            ? "The app couldn't tell which game this is. Pick it from the list to continue."
            : "PCGamingWiki's list has no folders for this game yet, so the app leaves it alone.";

    public string SettingsText
    {
        get
        {
            if (Scan == null) return "";
            var app = Scan.Settings.Where(g => !g.InInstallFolder).ToList();
            var inside = Scan.Settings.Where(g => g.InInstallFolder).ToList();
            if (app.Count > 0) return $"Found {Words.Amount(app)} of settings. The game makes fresh ones the next time it starts.";
            if (inside.Count > 0) return $"The only settings found are in the game's install folder ({Words.Amount(inside)}). Check them in the review before you tick any.";
            return "No settings found on this PC, so there's nothing to reset.";
        }
    }

    public string SavesText
    {
        get
        {
            if (Scan == null) return "";
            var saves = Scan.Saves.ToList();
            if (saves.Count == 0) return Scan.SaveLocationsKnown ? "No saves found on this PC yet." : "The list doesn't say where this game keeps its saves.";
            var last = saves.SelectMany(g => g.Files).Select(f => (DateTime?)f.ModifiedUtc).Max();
            return $"Found {Words.Amount(saves)}." + (last is { } d ? $" Last changed {Words.Date(d)}." : "");
        }
    }

    public IReadOnlyList<string> Notices
    {
        get
        {
            var list = new List<string>();
            if (Scan == null) return list;
            if (Scan.CloudSaves)
                list.Add($"{Game.Store.Display()} keeps copies of this game's files online. After a reset or an import it may bring old files back, or ask which copy to keep.");
            if (!Scan.SaveLocationsKnown && Scan.Settings.Any())
                list.Add("The list doesn't say where this game keeps its saves. The app holds back anything that looks like one, but check the review before you reset.");
            return list;
        }
    }

    public IReadOnlyList<ReviewLine> Found => Scan?.Groups.Select(g => ReviewLine.For(g, false, false, null)).ToList() ?? [];
    public IReadOnlyList<SkippedPlace> Skipped => Scan?.Skipped ?? [];
    public bool HasFound => Found.Count > 0;
    public bool HasSkipped => Skipped.Count > 0;

    public async Task Refresh()
    {
        RefreshBackups();
        if (Match.Data is not { HasLocations: true } data || main.Scanner is not { } scanner) { Scan = null; return; }
        IsScanning = true;
        try { Scan = await Task.Run(() => scanner.Scan(Game, data)); }
        catch (Exception e) { Scan = null; Show($"This game's folders couldn't be read. ({e.Message})", true); }
        finally { IsScanning = false; }
    }

    public void RefreshBackups()
    {
        Backups.Clear();
        foreach (var b in main.Host.Backups.List().Where(b => b.GameKey == Game.Key && b.State != BackupState.Copying)) Backups.Add(new BackupLine(b));
        OnPropertyChanged(nameof(HasBackups));
    }

    private void Show(string text, bool problem) => (Result, ResultIsProblem) = (text, problem);

    [RelayCommand] private void CloseResult() => Result = null;

    /// <summary>Runs one step, then looks again, and always ends with a plain sentence about what happened.</summary>
    private async Task Do(string busy, Func<string> work)
    {
        Result = null;
        main.Busy = busy;
        try { Show(await Task.Run(work), false); }
        catch (GameChangeException e) { Show(e.Message, true); }
        catch (Exception e) { Show($"Something unexpected went wrong. Check Backups on this page. ({e.Message})", true); }
        finally { main.Busy = null; }
        await Refresh();
        if (ResultIsProblem) await main.AskAboutInterrupted();
    }

    private bool CanReset() => Scan?.Settings.Any() == true;
    private bool CanClear() => Scan?.Groups.Count > 0;
    private bool HasSaves() => Scan?.Saves.Any() == true;

    private const string InstallNote = "This is inside the game's install folder. Some of it may have come with the game, which won't make it again. If the game breaks, use the store's Verify or Repair.";

    private static string? NoteFor(DataGroup g) =>
        g.SharedWith.Count > 0 ? $"Also used by {string.Join(", ", g.SharedWith.Take(3))}{(g.SharedWith.Count > 3 ? " and others" : "")}. Ticking this affects them too."
        : g.InInstallFolder && g.Kind is DataKind.Settings or DataKind.Unknown ? InstallNote : null;

    private static bool TickedAtFirst(DataGroup g) => NoteFor(g) == null || (g.InInstallFolder && g.SharedWith.Count == 0 && g.Kind is not (DataKind.Settings or DataKind.Unknown));

    private static string WhyKept(DataGroup g) => g.Kind switch
    {
        DataKind.Save => "Your progress. Reset settings never takes saves.",
        DataKind.Mixed => "Settings and saves are in the same place here, so it stays.",
        DataKind.Unknown => "The list doesn't say what this is, so it stays.",
        _ => "It's listed as settings, but its name looks like a save, so it stays.",
    };

    [RelayCommand(CanExecute = nameof(CanReset))]
    private async Task Reset()
    {
        await Refresh();
        if (Scan is not { } scan || !CanReset()) return;
        var review = new ReviewViewModel
        {
            Title = $"Reset settings for {Name}?",
            Intro = "The ticked files move to a backup, and the game starts with fresh ones. You can restore the backup at any time.",
            LinesTitle = "Will be reset",
            Lines = [.. scan.Settings.Select(g => ReviewLine.For(g, TickedAtFirst(g), true, NoteFor(g)))],
            KeptTitle = "Will be kept",
            Kept = [.. scan.Saves.Select(g => ReviewLine.For(g, false, false, WhyKept(g)))],
            Warnings = Notices,
            YesText = "Reset settings",
        };
        if (!await main.Ask(review)) return;
        await Clear(scan, [.. review.Chosen], BackupReason.ResetSettings, "Resetting settings");
    }

    [RelayCommand(CanExecute = nameof(CanClear))]
    private async Task Clear()
    {
        await Refresh();
        if (Scan is not { } scan || !CanClear()) return;
        var review = new ReviewViewModel
        {
            Title = $"Clear everything for {Name}?",
            Intro = "This takes your saves too, so the game starts as if it was never played. Everything ticked moves to a backup first.",
            LinesTitle = "Will be cleared",
            Lines = [.. scan.Groups.Select(g => ReviewLine.For(g, TickedAtFirst(g), true, NoteFor(g)))],
            Warnings = scan.CloudSaves ? [Notices[0]] : [],
            YesText = "Clear everything",
            IsDanger = true,
            Consent = "I understand that my saves for this game will be cleared",
        };
        if (!await main.Ask(review)) return;
        await Clear(scan, [.. review.Chosen], BackupReason.ClearEverything, "Clearing game data");
    }

    private Task Clear(GameScan scan, List<DataGroup> chosen, BackupReason reason, string busy) => Do(busy, () =>
    {
        var r = main.Host.Changer.Clear(Game, scan, chosen, main.Scanner!.GuardFor(Game), reason);
        var what = Words.Amount(r.Files, r.Backup.Registry.Sum(k => k.Key.CountValues()), r.Backup.Size);
        return Game == PracticeGame.Game
            ? $"Done. {what} moved to a backup. A real game would now make fresh files. Try Restore below."
            : $"Done. {what} moved to a backup. Start the game to let it make fresh files. If something is missing, press Restore below.";
    });

    [RelayCommand(CanExecute = nameof(HasSaves))]
    private async Task Export()
    {
        await Refresh();
        if (Scan is not { } scan || !HasSaves()) return;
        var review = new ReviewViewModel
        {
            Title = $"Export saves for {Name}",
            Intro = "The ticked saves are copied into one .zip file that you can keep or move to another PC. Nothing in the game changes.",
            LinesTitle = "Will be copied",
            Lines = [.. scan.Saves.Select(g => ReviewLine.For(g, true, true, g.Kind == DataKind.Save ? null : "The list isn't clear about this one, so it's included to be safe."))],
            YesText = "Choose where to save it",
        };
        if (!await main.Ask(review)) return;
        var chosen = review.Chosen.ToList();
        var name = new string([.. $"{Name} saves {DateTime.Now:yyyy-MM-dd}".Where(c => !Path.GetInvalidFileNameChars().Contains(c) && c is not (':' or '*' or '?' or '"' or '<' or '>' or '|'))]);
        if (await main.Host.Picker.PickSaveFile("Export saves", name + ".zip") is not { } target) return;
        await Do("Exporting saves", () =>
        {
            main.Host.Packs.Export(Game, scan, chosen, main.Scanner!.GuardFor(Game), target);
            return $"Saves exported to {target}";
        });
    }

    [RelayCommand(CanExecute = nameof(IsReady))]
    private async Task Import()
    {
        if (Match.Data is not { } data || await main.Host.Picker.PickOpenFile("Import saves") is not { } file) return;
        Result = null;
        main.Busy = "Checking the file";
        ImportPreview preview;
        try { preview = await Task.Run(() => main.Host.Packs.Open(file, Game, data, main.Scanner!)); }
        catch (GameChangeException e) { Show(e.Message, true); return; }
        catch (Exception e) { Show($"This file can't be used, and nothing was changed. ({e.Message})", true); return; }
        finally { main.Busy = null; }
        using (preview)
        {
            var warnings = new List<string>(Notices.Take(Scan?.CloudSaves == true ? 1 : 0));
            if (preview.MovedToThisAccount) warnings.Add("These saves came from another account. They'll go to this PC's account folder, but some games only load saves from the account that made them.");
            if (preview.LeftOut.Count > 0) warnings.Add($"{Words.Files(preview.LeftOut.Count)} in this .zip won't be used. First one: {preview.LeftOut[0].Location}, because {preview.LeftOut[0].Reason}.");
            var roots = main.Scanner!.RootsFor(Game);
            var review = new ReviewViewModel
            {
                Title = $"Import saves for {Name}?",
                Intro = $"Exported on {Words.Date(preview.Info.Created)}. "
                    + (preview.Replaces.Count > 0 ? $"{Words.Files(preview.Replaces.Count)} you have now will be replaced, after a backup. " : "Nothing you have now will be replaced. ")
                    + "Other saves stay.",
                LinesTitle = "Will be put in place",
                Lines = [.. preview.Files.GroupBy(f => Path.GetDirectoryName(roots.Resolve(f.Path))!, PathUtil.Comparer).Select(g => new ReviewLine
                    {
                        Title = g.Key, Detail = Words.Files(g.Count()),
                        Items = [.. g.Take(200).Select(f => f.Path.Segments[^1] + (preview.Replaces.Contains(roots.Resolve(f.Path)!) ? "  (replaces yours)" : "  (new)"))],
                    }).Concat(preview.Registry.Select(k => new ReviewLine { Title = k.Path.Replace('/', '\\'), Detail = "Registry" }))],
                Warnings = warnings,
                YesText = "Import saves",
            };
            if (!await main.Ask(review)) return;
            await Do("Importing saves", () =>
            {
                main.Host.Changer.Write(Game, data.Name, preview.Files, preview.Registry, roots, main.Scanner!.GuardFor(Game), BackupReason.BeforeImport);
                return preview.Replaces.Count > 0 ? "Saves imported. The ones they replaced are in a backup below." : "Saves imported.";
            });
        }
    }

    [RelayCommand]
    private async Task Restore(BackupLine line)
    {
        var b = line.Backup;
        var review = new ReviewViewModel
        {
            Title = "Restore this backup?",
            Intro = $"{line.Title}. {line.Detail}. These files go back where they were. Newer versions of the same files are backed up first, so you can undo this too.",
            Warnings = b.IncludesSaves && b.Files.Count > 0 ? ["This backup includes saves. Progress made since then in the same save files will be swapped for the older one."] : [],
            YesText = "Restore",
        };
        if (!await main.Ask(review)) return;
        await Do("Restoring", () =>
        {
            main.Host.Changer.Restore(Game, b, main.GuardRoots(Game), main.GuardFor(Game));
            return "The backup is restored.";
        });
    }

    [RelayCommand]
    private async Task DeleteBackup(BackupLine line)
    {
        var review = new ReviewViewModel
        {
            Title = "Delete this backup for good?",
            Intro = $"{line.Title}. {line.Detail}. This frees {PathUtil.FormatSize(line.Backup.Size)}, and it can't be undone.",
            YesText = "Delete backup", IsDanger = true,
            Consent = line.Backup.IncludesSaves ? "I understand that the saves in this backup will be gone" : null,
        };
        if (!await main.Ask(review)) return;
        await Do("Deleting the backup", () => { main.Host.Backups.Delete(line.Backup.Id); return "The backup is deleted."; });
    }

    [RelayCommand] private void OpenBackup(BackupLine line) => AppHost.OpenFolder(main.Host.Backups.FolderOf(line.Backup.Id));

    [RelayCommand(CanExecute = nameof(HasSaves))]
    private void OpenSaves()
    {
        if (Scan?.Saves.FirstOrDefault(g => g.Folder != null)?.Folder is { } f) AppHost.OpenFolder(f);
    }

    [RelayCommand] private void OpenWiki() { if (Match.Data is { } d) AppHost.OpenWeb(d.WikiUrl); }

    [RelayCommand]
    private async Task ChangeMatch()
    {
        if (await main.AskWhichGame(Name) is not { } data) return;
        Match = new GameMatch(data, MatchKind.Chosen);
        main.RememberMatch(Game, data);
        await Refresh();
    }

    public void SetMatch(GameMatch match)
    {
        Match = match;
        foreach (var n in new[] { nameof(MatchText), nameof(NoData), nameof(NoDataText), nameof(CanChangeMatch) }) OnPropertyChanged(n);
    }
}
