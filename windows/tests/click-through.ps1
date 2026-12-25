# Opens the Windows app and clicks through a first install, as a person would:
# Get started, Install, Continue, a browser, Continue, Open the dashboard. It finds and presses the
# buttons through Windows' UI Automation, the way screen readers see the
# window, and takes a picture of the screen at each step. The "Windows app"
# job in .github/workflows/ci.yml runs it.
param(
  [Parameter(Mandatory)][string]$App,
  [Parameter(Mandatory)][string]$Pictures
)

$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes, System.Windows.Forms, System.Drawing
New-Item -ItemType Directory -Force -Path $Pictures | Out-Null
$Element = [System.Windows.Automation.AutomationElement]
$Scope = [System.Windows.Automation.TreeScope]

function Take-Picture([string]$Name) {
  $bounds = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
  $bitmap = New-Object System.Drawing.Bitmap $bounds.Width, $bounds.Height
  $graphics = [System.Drawing.Graphics]::FromImage($bitmap)
  $graphics.CopyFromScreen($bounds.Location, [System.Drawing.Point]::Empty, $bounds.Size)
  $bitmap.Save((Join-Path $Pictures "$Name.png"))
  $graphics.Dispose()
  $bitmap.Dispose()
}

$window = $null

# What UI Automation sees in the window, for the log when something is not found.
function Show-Window {
  if (-not $window) { Write-Host 'No window was found.'; return }
  $all = $window.FindAll($Scope::Descendants, [System.Windows.Automation.Condition]::TrueCondition)
  Write-Host "The window holds $($all.Count) elements:"
  foreach ($e in $all) { Write-Host "  $($e.Current.ControlType.ProgrammaticName) '$($e.Current.Name)' enabled=$($e.Current.IsEnabled)" }
}

function Wait-For([string]$What, [scriptblock]$Test, [int]$Seconds = 30) {
  $deadline = (Get-Date).AddSeconds($Seconds)
  while ((Get-Date) -lt $deadline) {
    $found = & $Test
    if ($found) { return $found }
    Start-Sleep -Milliseconds 250
  }
  Take-Picture 'gave-up'
  Show-Window
  throw "Gave up waiting for $What."
}

$process = Start-Process -FilePath $App -PassThru
# The app's own window, by its title: the libraries it uses can make hidden windows of their own.
$window = Wait-For 'the window' {
  $process.Refresh()
  if ($process.HasExited) { throw "The app stopped by itself, with code $($process.ExitCode)." }
  $Element::RootElement.FindFirst($Scope::Children, (New-Object System.Windows.Automation.AndCondition(
    (New-Object System.Windows.Automation.PropertyCondition($Element::ProcessIdProperty, $process.Id)),
    (New-Object System.Windows.Automation.PropertyCondition($Element::NameProperty, 'OTP Bridge')))))
}

function Find([string]$Name) {
  $window.FindFirst($Scope::Descendants,
    (New-Object System.Windows.Automation.PropertyCondition($Element::NameProperty, $Name)))
}

function Press([string]$Name) {
  $button = Wait-For "the $Name button" { $b = Find $Name; if ($b -and $b.Current.IsEnabled) { $b } }
  $button.GetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern).Invoke()
  Write-Output "Pressed $Name"
}

Wait-For 'the welcome screen' { Find 'WELCOME TO OTP BRIDGE' } | Out-Null
Start-Sleep -Seconds 3    # the icon builds itself, then the words rise
Take-Picture '1-welcome'
Press 'Get started'
Wait-For 'the install screen' { Find 'Install OTP Bridge.' } | Out-Null
Start-Sleep -Seconds 1
Take-Picture '2-install'
Press 'Install'
Wait-For 'the install to finish' { Find 'Continue' } -Seconds 90 | Out-Null
Start-Sleep -Seconds 1
Take-Picture '3-installed'
Press 'Continue'
Wait-For 'the choice of browser' { Find 'Choose your browser.' } | Out-Null
Start-Sleep -Seconds 1
# Edge is on every PC. It may be the default one, which its name then says.
$edge = Wait-For 'Microsoft Edge in the list' {
  $window.FindAll($Scope::Descendants, [System.Windows.Automation.Condition]::TrueCondition) |
    Where-Object { $_.Current.Name -like 'Microsoft Edge*' } | Select-Object -First 1
}
# Windows sees the browsers as radio buttons, and those are selected, not pressed.
$edge.GetCurrentPattern([System.Windows.Automation.SelectionItemPattern]::Pattern).Select()
Start-Sleep -Seconds 1
Take-Picture '4-browser'
Press 'Continue'
Wait-For 'the last screen' { Find "You're all set." } | Out-Null
Wait-For 'the chosen browser on it' { Find 'The dashboard walks you through each one. It opens in Microsoft Edge.' } | Out-Null
Start-Sleep -Seconds 1
Take-Picture '5-done'
Press 'Open the dashboard'
Wait-For 'the window to close' { $process.Refresh(); $process.HasExited } | Out-Null
Write-Output "The window closed (code $($process.ExitCode))."
if ($process.ExitCode -ne 0) { throw "The app ended with code $($process.ExitCode)." }
