namespace GameManager.Core.Stores;

public enum Store { Steam, Epic, Gog, Ea, Ubisoft, BattleNet, Rockstar, Xbox, Other }

public sealed record InstalledGame
{
    public required Store Store { get; init; }
    /// <summary>The store's own number or code for the game.</summary>
    public required string StoreId { get; init; }
    public required string Name { get; init; }
    public string? InstallDir { get; init; }

    public string Key => $"{Store}:{StoreId}";
}

public static class StoreNames
{
    public static string Display(this Store store) => store switch
    {
        Store.Epic => "Epic Games",
        Store.Gog => "GOG",
        Store.Ea => "EA",
        Store.BattleNet => "Battle.net",
        Store.Other => "Added by you",
        _ => store.ToString(),
    };

    /// <summary>The names the location list uses for each store.</summary>
    public static bool Matches(this Store store, string listName) => store switch
    {
        Store.Steam => listName == "steam",
        Store.Epic => listName == "epic",
        Store.Gog => listName is "gog" or "gogGalaxy",
        Store.Ea => listName is "origin" or "ea",
        Store.Ubisoft => listName is "uplay" or "ubisoft",
        Store.Xbox => listName == "microsoft",
        // A game the user added by hand could be any of them, except the Xbox app's own layout.
        Store.Other => listName != "microsoft",
        _ => false,
    };
}
