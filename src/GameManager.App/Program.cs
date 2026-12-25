using Avalonia;

namespace GameManager.App;

internal static class Program
{
    [STAThread]
    public static void Main(string[] args)
    {
        // Two copies working on the same files at once would be asking for trouble.
        using var one = new Mutex(true, "GameManager-one-copy", out var first);
        if (!first) return;
        BuildAvaloniaApp()
            // For PCs whose graphics driver leaves the window black: GameManager.exe --simple-graphics
            .With(new Win32PlatformOptions
            {
                RenderingMode = args.Contains("--simple-graphics")
                    ? [Win32RenderingMode.Software] : [Win32RenderingMode.AngleEgl, Win32RenderingMode.Software],
                CompositionMode = args.Contains("--simple-graphics")
                    ? [Win32CompositionMode.RedirectionSurface]
                    : [Win32CompositionMode.WinUIComposition, Win32CompositionMode.DirectComposition, Win32CompositionMode.RedirectionSurface],
            })
            .StartWithClassicDesktopLifetime(args);
    }

    public static AppBuilder BuildAvaloniaApp() => AppBuilder.Configure<App>().UsePlatformDetect();
}
