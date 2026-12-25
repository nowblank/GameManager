using CommunityToolkit.Mvvm.ComponentModel;
using CommunityToolkit.Mvvm.Input;
using GameManager.Core.Data;

namespace GameManager.App.ViewModels;

public sealed record MatchChoice(GameData Data)
{
    public string Name => Data.Name;
    public string Detail => Data.HasLocations ? "Locations known" : "No locations listed yet";
}

/// <summary>Lets the user say which entry in the location list a game is.</summary>
public sealed partial class MatchViewModel(GameCatalog catalog, string gameName) : ObservableObject
{
    private readonly TaskCompletionSource<GameData?> _answer = new();

    public string Title => $"Which game is {gameName}?";
    [ObservableProperty] public partial string Search { get; set; } = "";
    [ObservableProperty] public partial IReadOnlyList<MatchChoice> Results { get; private set; } = [];
    [ObservableProperty] public partial bool NothingFound { get; private set; }

    public Task<GameData?> Ask()
    {
        Search = gameName;
        return _answer.Task;
    }

    partial void OnSearchChanged(string value)
    {
        Results = catalog.Search(value).Select(g => new MatchChoice(g)).ToList();
        NothingFound = value.Trim().Length > 1 && Results.Count == 0;
    }

    [RelayCommand] private void Pick(MatchChoice choice) => _answer.TrySetResult(choice.Data);
    [RelayCommand] private void Cancel() => _answer.TrySetResult(null);
}
