using System.Collections.ObjectModel;
using CommunityToolkit.Mvvm.ComponentModel;
using CommunityToolkit.Mvvm.Input;
using GameManager.Core.Scanning;

namespace GameManager.App.ViewModels;

/// <summary>One place in the review list, with a tick box.</summary>
public sealed partial class ReviewLine : ObservableObject
{
    public DataGroup? Group { get; init; }
    public required string Title { get; init; }
    public required string Detail { get; init; }
    public string? Note { get; init; }
    public bool CanTick { get; init; }
    public IReadOnlyList<string> Items { get; init; } = [];
    public bool HasItems => Items.Count > 0;
    [ObservableProperty] public partial bool IsTicked { get; set; }
    [ObservableProperty] public partial bool IsOpen { get; set; }

    public static ReviewLine For(DataGroup g, bool ticked, bool canTick, string? note)
    {
        const int show = 200;
        var items = g.Files.Take(show).Select(f => f.FullPath).ToList();
        if (g.Files.Count > show) items.Add($"and {g.Files.Count - show:N0} more");
        return new ReviewLine
        {
            Group = g, Title = Words.Place(g), Detail = $"{Words.Kind(g.Kind)} · {Words.Amount([g])}", Note = note,
            CanTick = canTick, IsTicked = ticked, Items = items,
        };
    }
}

/// <summary>The step between pressing a button and anything happening: what will be touched, and what won't.</summary>
public sealed partial class ReviewViewModel : ObservableObject
{
    private readonly TaskCompletionSource<bool> _answer = new();

    public required string Title { get; init; }
    public string? Intro { get; init; }
    public string LinesTitle { get; init; } = "";
    public ObservableCollection<ReviewLine> Lines { get; init; } = [];
    public string KeptTitle { get; init; } = "";
    public IReadOnlyList<ReviewLine> Kept { get; init; } = [];
    public IReadOnlyList<string> Warnings { get; init; } = [];
    public required string YesText { get; init; }
    public string NoText { get; init; } = "Cancel";
    public bool IsDanger { get; init; }
    /// <summary>A box to tick first, for the steps that take saves away.</summary>
    public string? Consent { get; init; }

    [ObservableProperty, NotifyCanExecuteChangedFor(nameof(YesCommand))] public partial bool HasConsent { get; set; }
    [ObservableProperty] public partial string Total { get; set; } = "";

    public bool HasLines => Lines.Count > 0;
    public bool HasKept => Kept.Count > 0;
    public bool NeedsConsent => Consent != null;
    public IEnumerable<DataGroup> Chosen => Lines.Where(l => l is { IsTicked: true, Group: not null }).Select(l => l.Group!);

    public Task<bool> Ask()
    {
        foreach (var l in Lines) l.PropertyChanged += (_, _) => Update();
        Update();
        return _answer.Task;
    }

    private void Update()
    {
        if (Lines.Any(l => l.Group != null)) Total = Chosen.Any() ? Words.Amount(Chosen) : "Nothing is ticked";
        YesCommand.NotifyCanExecuteChanged();
    }

    private bool CanYes() => (Consent == null || HasConsent) && (!Lines.Any(l => l.Group != null) || Chosen.Any());

    [RelayCommand(CanExecute = nameof(CanYes))]
    private void Yes() => _answer.TrySetResult(true);

    [RelayCommand]
    private void No() => _answer.TrySetResult(false);
}
