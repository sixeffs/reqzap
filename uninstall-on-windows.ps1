# Uninstalls the finished app in every way, and checks what happens to the person's own files. Only made-up data is used.
param([string]$Installer, [string]$Out = "out")
$ErrorActionPreference = "Stop"
New-Item -ItemType Directory -Force $Out | Out-Null
$app = "$env:LOCALAPPDATA\Reqzap"
$library = Join-Path ([Environment]::GetFolderPath("MyDocuments")) "Reqzap"
$neighbor = Join-Path ([Environment]::GetFolderPath("MyDocuments")) "not-reqzap.txt"
$credential = "Reqzap saved secrets"

Add-Type @"
using System; using System.Collections.Generic; using System.Runtime.InteropServices; using System.Text;
public static class Win {
  delegate bool Each(IntPtr w, IntPtr p);
  [DllImport("user32.dll")] static extern bool EnumWindows(Each f, IntPtr p);
  [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr w);
  [DllImport("user32.dll")] static extern bool IsWindowEnabled(IntPtr w);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetWindowText(IntPtr w, StringBuilder s, int n);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetClassName(IntPtr w, StringBuilder s, int n);
  [DllImport("user32.dll")] static extern IntPtr GetDlgItem(IntPtr w, int id);
  [DllImport("user32.dll")] static extern IntPtr SendMessage(IntPtr w, uint m, IntPtr a, IntPtr b);
  [DllImport("user32.dll")] static extern bool PostMessage(IntPtr w, uint m, IntPtr a, IntPtr b);
  static string Text(IntPtr w) { var s = new StringBuilder(2048); GetWindowText(w, s, 2048); return s.ToString(); }
  public static List<IntPtr> Dialogs(string title) {
    var found = new List<IntPtr>();
    EnumWindows((w, p) => {
      var c = new StringBuilder(64); GetClassName(w, c, 64);
      if (IsWindowVisible(w) && c.ToString() == "#32770" && Text(w).Contains(title)) found.Add(w);
      return true;
    }, IntPtr.Zero);
    return found;
  }
  public static bool Has(IntPtr w, int id) { var b = GetDlgItem(w, id); return b != IntPtr.Zero && IsWindowVisible(b) && IsWindowEnabled(b); }
  public static string Label(IntPtr w, int id) { return Text(GetDlgItem(w, id)); }
  public static int Default(IntPtr w) { return (int)(SendMessage(w, 0x400, IntPtr.Zero, IntPtr.Zero).ToInt64() & 0xffff); }
  public static void Click(IntPtr w, int id) { PostMessage(GetDlgItem(w, id), 0xF5, IntPtr.Zero, IntPtr.Zero); }
}
"@

function Want($condition, $what) { if (-not $condition) { throw $what } }
function Has-Credential { [bool]((cmdkey "/list:$credential") -match "target=$credential") }

function Prepare {
  $done = Start-Process -Wait -PassThru $Installer "/S"
  Want ($done.ExitCode -eq 0 -and (Test-Path "$app\uninstall.exe")) "The app didn't install."
  New-Item -ItemType Directory -Force "$library\Demo" | Out-Null
  Set-Content "$library\Demo\request.yml" "made-up"
  Set-Content $neighbor "made-up"
  cmdkey "/generic:$credential" /user:demo /pass:made-up | Out-Null
  Want (Has-Credential) "The demo credential wasn't made."
}

# The uninstaller copies itself and returns early, so this waits until the app and its windows are gone.
function Uninstall([string[]]$Options, [int]$Answer = 0) {
  $asked = $null
  $windows = 0
  if ($Options) { Start-Process "$app\uninstall.exe" $Options } else { Start-Process "$app\uninstall.exe" }
  $end = (Get-Date).AddSeconds(90)
  $quiet = 0
  while ($quiet -lt 12) {
    if ((Get-Date) -gt $end) { throw "The uninstaller didn't finish within 90 seconds." }
    Start-Sleep -Milliseconds 250
    $open = [Win]::Dialogs("Reqzap")
    if ($open.Count) { $windows++ }
    foreach ($w in $open) {
      if ([Win]::Has($w, 6) -and [Win]::Has($w, 7)) {
        $asked = @{ Text = [Win]::Label($w, 65535); Default = [Win]::Default($w) }
        Want $Answer "It asked a question that wasn't expected: $($asked.Text)"
        [Win]::Click($w, $Answer)
      } elseif (-not $Options -and [Win]::Has($w, 1)) { [Win]::Click($w, 1) }
    }
    if ($open.Count -or (Test-Path "$app\reqzap.exe")) { $quiet = 0 } else { $quiet++ }
  }
  @{ Asked = $asked; Windows = $windows }
}

$script:failed = 0
function Test($Name, $Work) {
  try { Prepare; $note = & $Work; Write-Host "PASS | $Name | $note" }
  catch { $script:failed++; Write-Host "FAIL | $Name | $_" }
  Want (Test-Path $neighbor) "Another file in Documents is gone."
}
$kept = { Want (Test-Path "$library\Demo\request.yml") "The saved requests are gone." }

foreach ($case in @(
    @{ Options = @("/S"); Credential = $true; Silent = $true },
    @{ Options = @("/S", "/DELETEAPPDATA"); Credential = $false; Silent = $true },
    @{ Options = @("/P"); Credential = $true },
    @{ Options = @("/P", "/UPDATE"); Credential = $true },
    @{ Options = @("/P", "/UPDATE", "/DELETEAPPDATA"); Credential = $true })) {
  Test "uninstall $($case.Options -join ' ')" {
    $seen = Uninstall $case.Options
    if ($case.Silent) { Want ($seen.Windows -eq 0) "It showed a window." }
    & $kept
    Want ((Has-Credential) -eq $case.Credential) "The saved secrets' key: expected kept = $($case.Credential)."
    "requests kept, key kept: $($case.Credential)"
  }
}
Test "uninstall by hand, answer No" {
  $seen = Uninstall @() 7
  Want $seen.Asked "It didn't ask about the saved requests."
  Want ($seen.Asked.Default -eq 7) "No isn't the default button."
  Want ($seen.Asked.Text.Contains($library)) "The question doesn't show the folder: $($seen.Asked.Text)"
  & $kept
  "asked, No is the default, requests kept"
}
Test "uninstall by hand, answer Yes" {
  $seen = Uninstall @() 6
  Want $seen.Asked "It didn't ask about the saved requests."
  Want (-not (Test-Path $library)) "The folder is still there."
  $bin = (New-Object -ComObject Shell.Application).Namespace(10).Items() | Where-Object { $_.Name -eq "Reqzap" }
  Want $bin "The folder isn't in the Recycle Bin."
  "folder is in the Recycle Bin, other files untouched"
}
Write-Host "$script:failed failed"
exit [int]($script:failed -gt 0)
