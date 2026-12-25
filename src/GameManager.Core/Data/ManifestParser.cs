using YamlDotNet.Core;
using YamlDotNet.Core.Events;

namespace GameManager.Core.Data;

/// <summary>Reads the Ludusavi Manifest (YAML) as a stream, because the file is large.</summary>
public static class ManifestParser
{
    public sealed record Result(List<GameData> Games, Dictionary<string, string> Aliases);

    public static Result Parse(TextReader reader)
    {
        var games = new List<GameData>(60_000);
        var aliases = new Dictionary<string, string>();
        var p = new Parser(reader);
        p.Consume<StreamStart>();
        p.Consume<DocumentStart>();
        p.Consume<MappingStart>();
        while (!p.TryConsume<MappingEnd>(out _))
        {
            var name = p.Consume<Scalar>().Value;
            if (!p.TryConsume<MappingStart>(out _)) { p.SkipThisAndNestedEvents(); continue; }
            var (game, alias) = ParseGame(p, name);
            if (alias != null) aliases[name] = alias;
            else games.Add(game);
        }
        return new Result(games, aliases);
    }

    private static (GameData, string? Alias) ParseGame(IParser p, string name)
    {
        string? alias = null;
        LocationEntry[] files = [], registry = [];
        var dirs = new List<string>();
        var steam = new List<long>();
        var gog = new List<long>();
        var cloud = new List<string>();
        while (!p.TryConsume<MappingEnd>(out _))
        {
            switch (p.Consume<Scalar>().Value)
            {
                case "alias" when p.TryConsume<Scalar>(out var a): alias = a.Value; break;
                case "files": files = ParseLocations(p); break;
                case "registry": registry = ParseLocations(p); break;
                case "installDir": Map(p, k => { dirs.Add(k); p.SkipThisAndNestedEvents(); }); break;
                case "steam": Map(p, k => ReadIds(p, k == "id", steam)); break;
                case "gog": Map(p, k => ReadIds(p, k == "id", gog)); break;
                case "id": Map(p, k => ReadIds(p, k is "steamExtra" or "gogExtra", k == "steamExtra" ? steam : gog)); break;
                case "cloud":
                    Map(p, k => { if (p.TryConsume<Scalar>(out var v)) { if (v.Value == "true") cloud.Add(k); } else p.SkipThisAndNestedEvents(); });
                    break;
                default: p.SkipThisAndNestedEvents(); break;
            }
        }
        return (new GameData
        {
            Name = name, Files = files, Registry = registry, InstallDirs = [.. dirs],
            SteamIds = [.. steam], GogIds = [.. gog], CloudStores = [.. cloud],
        }, alias);
    }

    private static void ReadIds(IParser p, bool wanted, List<long> into)
    {
        if (!wanted) { p.SkipThisAndNestedEvents(); return; }
        if (p.TryConsume<Scalar>(out var one)) { if (long.TryParse(one.Value, out var id)) into.Add(id); return; }
        if (!p.TryConsume<SequenceStart>(out _)) { p.SkipThisAndNestedEvents(); return; }
        while (!p.TryConsume<SequenceEnd>(out _))
        {
            if (p.TryConsume<Scalar>(out var s)) { if (long.TryParse(s.Value, out var id)) into.Add(id); }
            else p.SkipThisAndNestedEvents();
        }
    }

    private static LocationEntry[] ParseLocations(IParser p)
    {
        var list = new List<LocationEntry>();
        Map(p, path =>
        {
            var tags = Tags.None;
            var known = true;
            var conditions = new List<(string? Os, string? Store)>();
            Map(p, field =>
            {
                if (field == "tags" && p.TryConsume<SequenceStart>(out _))
                {
                    while (!p.TryConsume<SequenceEnd>(out _))
                    {
                        if (!p.TryConsume<Scalar>(out var t)) { p.SkipThisAndNestedEvents(); known = false; continue; }
                        if (t.Value == "save") tags |= Tags.Save;
                        else if (t.Value == "config") tags |= Tags.Settings;
                        else known = false; // A tag from the future: treat the place as unknown, never as settings.
                    }
                }
                else if (field == "when" && p.TryConsume<SequenceStart>(out _))
                {
                    while (!p.TryConsume<SequenceEnd>(out _))
                    {
                        string? os = null, store = null;
                        Map(p, c =>
                        {
                            if (!p.TryConsume<Scalar>(out var v)) { p.SkipThisAndNestedEvents(); return; }
                            if (c == "os") os = v.Value;
                            else if (c == "store") store = v.Value;
                        });
                        conditions.Add((os, store));
                    }
                }
                else p.SkipThisAndNestedEvents();
            });
            var usable = conditions.Where(c => c.Os is null or "windows").ToList();
            if (conditions.Count > 0 && usable.Count == 0) return;
            var stores = usable.Count == 0 || usable.Any(c => c.Store == null) ? null : usable.Select(c => c.Store!).Distinct().ToArray();
            list.Add(new LocationEntry(path, known ? tags : tags & Tags.Save, stores));
        });
        return [.. list];
    }

    /// <summary>Calls back for each key of a mapping; the callback must consume the value.</summary>
    private static void Map(IParser p, Action<string> onKey)
    {
        if (!p.TryConsume<MappingStart>(out _)) { p.SkipThisAndNestedEvents(); return; }
        while (!p.TryConsume<MappingEnd>(out _))
            onKey(p.Consume<Scalar>().Value);
    }
}
