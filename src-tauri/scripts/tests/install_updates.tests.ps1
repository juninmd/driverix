# Runs install_updates.ps1 against fake Windows Update objects. Nothing is searched, downloaded or installed.
# Usage: pwsh -NoProfile -File install_updates.tests.ps1   (Windows PowerShell 5.1 works too)
$ErrorActionPreference = 'Stop'
$script = Join-Path (Split-Path $PSScriptRoot) 'install_updates.ps1'

class FakeColl {
  [System.Collections.ArrayList]$items = [System.Collections.ArrayList]::new()
  [int]$Count = 0
  [int] Add($u) { [void]$this.items.Add($u); $this.Count++; return $this.Count - 1 }
  [object] Item([int]$i) { return $this.items[$i] }
}

function Update($id, $code, $hresult = 0, $eula = $true) {
  [pscustomobject]@{
    Identity = [pscustomobject]@{ UpdateID = $id }; EulaAccepted = $eula
    IsDownloaded = $false; downloadCode = $code; downloadHresult = $hresult
  }
}

# Shadows the cmdlet inside the script under test, which only creates two kinds of COM object.
function New-Object {
  param([string]$TypeName, [string]$ComObject)
  if ($TypeName) { return , (Microsoft.PowerShell.Utility\New-Object -TypeName $TypeName) }
  if ($ComObject -eq 'Microsoft.Update.UpdateColl') { return [FakeColl]::new() }
  $session = [pscustomobject]@{}
  $session | Add-Member ScriptMethod CreateUpdateSearcher {
    [pscustomobject]@{} | Add-Member ScriptMethod Search { [pscustomobject]@{ Updates = $global:updates } } -PassThru
  }
  $session | Add-Member ScriptMethod CreateUpdateDownloader {
    [pscustomobject]@{ Updates = $null } | Add-Member ScriptMethod Download {
      $asked = $this.Updates.items
      foreach ($u in $asked) { $u.IsDownloaded = $u.downloadCode -eq 2 }
      [pscustomobject]@{ asked = $asked } | Add-Member ScriptMethod GetUpdateResult {
        param($i) [pscustomobject]@{ ResultCode = $this.asked[$i].downloadCode; HResult = $this.asked[$i].downloadHresult }
      } -PassThru
    } -PassThru
  }
  $session | Add-Member ScriptMethod CreateUpdateInstaller {
    [pscustomobject]@{ Updates = $null } | Add-Member ScriptMethod Install {
      $global:installed = @($this.Updates.items | ForEach-Object { $_.Identity.UpdateID })
      [pscustomobject]@{} | Add-Member ScriptMethod GetUpdateResult {
        [pscustomobject]@{ ResultCode = 2; HResult = 0; RebootRequired = $true }
      } -PassThru
    } -PassThru
  }
  $session
}

$global:failures = 0
function Check($what, $actual, $expected) {
  $ok = "$actual" -eq "$expected"
  if (-not $ok) { $global:failures++ }
  Write-Host ("{0}  {1}: {2}{3}" -f $(if ($ok) { 'ok  ' } else { 'FAIL' }), $what, "$actual", $(if ($ok) { '' } else { " (expected $expected)" }))
}
function Run($updates) {
  $global:updates = @($updates); $global:installed = @()
  $env:DRIVERIX_INPUT = ConvertTo-Json @{ updateIds = @($updates | ForEach-Object { $_.Identity.UpdateID }) } -Compress
  $rows = & ([scriptblock]::Create((Get-Content -Raw $script))) | ConvertFrom-Json
  @($rows | ForEach-Object { $_ })
}

# @() at the call: a lone result leaves the function unwrapped, and 5.1 gives a PSCustomObject no Count.
$rows = @(Run @((Update 'good' 2), (Update 'lost' 4 -2145124318)))
Check 'only the downloaded update reaches Install()' ($global:installed -join ',') 'good'
$lost = $rows | Where-Object updateId -eq 'lost'
Check 'the lost one says the download failed' $lost.note 'download'
Check 'and keeps the real cause (0x80240022)' $lost.hresult -2145124318
Check 'every update is reported once' $rows.Count 2

$rows = @(Run @((Update 'lost' 4 -2145124318)))
Check 'nothing downloaded: Install() is not called' $global:installed.Count 0
Check 'and the failure is still reported' $rows.Count 1

$rows = @(Run @((Update 'contract' 2 0 $false), (Update 'good' 2)))
Check 'an unaccepted EULA is never installed' ($global:installed -join ',') 'good'
Check 'and is reported as such' ($rows | Where-Object updateId -eq 'contract').note 'eula'

if ($global:failures) { Write-Host "$($global:failures) failed"; exit 1 }
Write-Host 'all passed'
