using Avalonia.Controls;
using GameManager.App.ViewModels;

namespace GameManager.App.Views;

public sealed partial class MainWindow : Window
{
    public MainWindow()
    {
        InitializeComponent();
        Opened += async (_, _) => { if (DataContext is MainViewModel m) await m.Start(); };
        Closing += (_, e) => { if (DataContext is MainViewModel { IsBusy: true }) e.Cancel = true; };
    }
}
