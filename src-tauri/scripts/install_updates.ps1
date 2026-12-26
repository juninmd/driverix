$ids = @((ConvertFrom-Json $env:DRIVERIX_INPUT).updateIds)
$session = New-Object -ComObject Microsoft.Update.Session
$result = $session.CreateUpdateSearcher().Search("IsInstalled=0 and Type='Driver' and IsHidden=0")
$coll = New-Object -ComObject Microsoft.Update.UpdateColl
$out = New-Object System.Collections.ArrayList
foreach ($u in $result.Updates) {
  if ($ids -notcontains [string]$u.Identity.UpdateID) { continue }
  # An unaccepted EULA is reported, never accepted on the user's behalf.
  if (-not $u.EulaAccepted) {
    [void]$out.Add([pscustomobject]@{ updateId = [string]$u.Identity.UpdateID; resultCode = 0; hresult = 0; rebootRequired = $false; note = 'eula' })
    continue
  }
  [void]$coll.Add($u)
}
if ($coll.Count -gt 0) {
  $dl = $session.CreateUpdateDownloader()
  $dl.Updates = $coll
  $got = $dl.Download()
  # Installing an update that did not arrive fails with a generic code that hides the real cause.
  $ready = New-Object -ComObject Microsoft.Update.UpdateColl
  for ($i = 0; $i -lt $coll.Count; $i++) {
    $u = $coll.Item($i)
    $r = $got.GetUpdateResult($i)
    if ($u.IsDownloaded -or [int]$r.ResultCode -eq 2) {
      [void]$ready.Add($u)
    } else {
      [void]$out.Add([pscustomobject]@{ updateId = [string]$u.Identity.UpdateID; resultCode = [int]$r.ResultCode; hresult = [int]$r.HResult; rebootRequired = $false; note = 'download' })
    }
  }
  if ($ready.Count -gt 0) {
    $inst = $session.CreateUpdateInstaller()
    $inst.Updates = $ready
    $res = $inst.Install()
    for ($i = 0; $i -lt $ready.Count; $i++) {
      $r = $res.GetUpdateResult($i)
      [void]$out.Add([pscustomobject]@{
        updateId = [string]$ready.Item($i).Identity.UpdateID
        resultCode = [int]$r.ResultCode
        hresult = [int]$r.HResult
        rebootRequired = [bool]$r.RebootRequired
        note = ''
      })
    }
  }
}
ConvertTo-Json -InputObject @($out) -Depth 3 -Compress
