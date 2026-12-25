# Opens the finished Windows program the way a person does, presses real buttons in it, and checks the files.
param([string]$Program, [string]$Data)
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes, System.Windows.Forms
$ui = [System.Windows.Automation.AutomationElement]
$under = [System.Windows.Automation.TreeScope]::Descendants
$settings = Join-Path $Data 'default_options'
$save = Join-Path $Data 'Saves/Farm_123/Farm_123'

function Wait-For([scriptblock]$What, [string]$Name) {
  for ($i = 0; $i -lt 100; $i++) {
    try { $r = & $What } catch { $r = $null }
    if ($r) { return $r }
    if ($script:p.HasExited) { throw "The program closed by itself with code $($script:p.ExitCode) while waiting for: $Name" }
    Start-Sleep -Milliseconds 300
  }
  throw "Never saw: $Name"
}
function Find-Windows { $ui::RootElement.FindAll('Children', (New-Object System.Windows.Automation.PropertyCondition($ui::ProcessIdProperty, $script:p.Id))) }
function Find-Button([string]$Text) {
  $named = New-Object System.Windows.Automation.PropertyCondition($ui::NameProperty, $Text)
  foreach ($w in Find-Windows) { foreach ($b in $w.FindAll($under, $named)) { if ($b.Current.IsEnabled -and $b.Current.ControlType.ProgrammaticName -eq 'ControlType.Button') { $last = $b } } }
  $last
}
function Press([string]$Text) {
  $b = Wait-For { Find-Button $Text } "a button called $Text"
  Start-Sleep -Milliseconds 500
  (Find-Button $Text).GetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern).Invoke()
  Write-Host "Pressed $Text"
  Start-Sleep -Milliseconds 700
}

$script:p = Start-Process $Program -PassThru
Press 'Reset settings'
if (-not (Test-Path $settings)) { throw 'It took the settings before the second press' }
Press 'Reset settings'
Wait-For { -not (Test-Path $settings) } 'the settings moved to a backup' | Out-Null
if (-not (Test-Path $save)) { throw 'The save is gone' }
Press 'Restore'
Press 'Restore'
Wait-For { Test-Path $settings } 'the settings back in place' | Out-Null
Write-Host 'Reset and Restore work'

# Windows' own dialogs: picking a folder, and the message of a second copy.
Press 'Add game'
$dialog = Wait-For { foreach ($w in $ui::RootElement.FindAll($under, (New-Object System.Windows.Automation.PropertyCondition($ui::ClassNameProperty, '#32770')))) { if ($w.Current.ProcessId -eq $script:p.Id) { return $w } } } 'the dialog to pick a folder'
Write-Host "Dialog: $($dialog.Current.Name)"
[System.Windows.Forms.SendKeys]::SendWait('{ESC}')
$second = Start-Process $Program -PassThru
Start-Sleep 4
if ($second.HasExited) { throw "The second copy closed by itself with code $($second.ExitCode)" }
$second.Refresh()
Write-Host "Second copy says: $($second.MainWindowTitle)"
Stop-Process -Id $second.Id
if ($script:p.HasExited) { throw "The program closed by itself with code $($script:p.ExitCode)" }
Stop-Process -Id $script:p.Id
