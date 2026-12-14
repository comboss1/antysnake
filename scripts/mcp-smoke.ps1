param([string]$Token, [int]$Port = 28772)
$ErrorActionPreference = 'Stop'
if (-not $Token) { throw 'Pass -Token from Settings → MCP' }
$base = "http://127.0.0.1:$Port/mcp"
$token = $Token
function Rpc($label, $obj, $session, [switch]$noauth) {
  $headers = @('Content-Type: application/json')
  if (-not $noauth) { $headers += "Authorization: Bearer $token" }
  if ($session) { $headers += "Mcp-Session-Id: $session" }
  $tmp = Join-Path $env:TEMP ('mcp-' + [guid]::NewGuid().ToString())
  $hdr = "$tmp.h"; $out = "$tmp.o"
  $json = $obj | ConvertTo-Json -Depth 10 -Compress
  [IO.File]::WriteAllText($tmp, $json, (New-Object Text.UTF8Encoding($false)))
  $args = @('-sS','-D',$hdr,'-o',$out,'-X','POST')
  foreach ($h in $headers) { $args += @('-H',$h) }
  $args += @('--data-binary',('@'+$tmp),$base)
  & curl.exe @args | Out-Null
  $head = if (Test-Path $hdr) { Get-Content $hdr -Raw } else { '' }
  $body = if (Test-Path $out) { Get-Content $out -Raw } else { "" }
  if ($null -eq $body) { $body = "" }
  $status = [int]([regex]::Match($head,'^HTTP/\S+ (\d+)').Groups[1].Value)
  $sess = [regex]::Match($head,'(?im)^Mcp-Session-Id:\s*(.+)$').Groups[1].Value.Trim()
  Write-Host "[$label] HTTP $status session=$sess"
  Write-Host ("  " + $body.Trim())
  Remove-Item $tmp,$hdr,$out -ErrorAction SilentlyContinue
  return @{status=$status; body=$body.Trim(); session=$sess}
}$r = Rpc 'unauthorized' @{jsonrpc='2.0';id=1;method='initialize';params=@{}} $null -noauth; 
# retry with auth
$init = Rpc 'initialize' @{jsonrpc='2.0';id=1;method='initialize';params=@{protocolVersion='2025-06-18';capabilities=@{};clientInfo=@{name='curl';version='1'}}} $null
$sid = $init.session
$r = Rpc 'initialized' @{jsonrpc='2.0';method='notifications/initialized'} $sid
$r = Rpc 'ping' @{jsonrpc='2.0';id=2;method='ping'} $sid
$list = Rpc 'tools/list' @{jsonrpc='2.0';id=3;method='tools/list'} $sid
$count = (($list.body | ConvertFrom-Json).result.tools | Measure-Object).Count
Write-Host "TOOL COUNT $count"
$r = Rpc 'profiles_list' @{jsonrpc='2.0';id=4;method='tools/call';params=@{name='profiles_list';arguments=@{}}} $sid
$r = Rpc 'profiles_create' @{jsonrpc='2.0';id=5;method='tools/call';params=@{name='profiles_create';arguments=@{data=@{name='MCP verify';engine='custom';customExe='C:\Windows\System32\notepad.exe'}}}} $sid
$created = ($r.body | ConvertFrom-Json).result.content[0].text | ConvertFrom-Json
$prof = $created.id; Write-Host "CREATED $prof"
$r = Rpc 'profiles_update' @{jsonrpc='2.0';id=6;method='tools/call';params=@{name='profiles_update';arguments=@{id=$prof;data=@{notes='via MCP';tags='mcp, test'}}}} $sid
$r = Rpc 'profiles_start' @{jsonrpc='2.0';id=7;method='tools/call';params=@{name='profiles_start';arguments=@{id=$prof}}} $sid
Start-Sleep -Seconds 3
$r = Rpc 'profiles_running' @{jsonrpc='2.0';id=8;method='tools/call';params=@{name='profiles_running';arguments=@{}}} $sid
$r = Rpc 'profiles_stop' @{jsonrpc='2.0';id=9;method='tools/call';params=@{name='profiles_stop';arguments=@{id=$prof}}} $sid
$r = Rpc 'profiles_delete' @{jsonrpc='2.0';id=10;method='tools/call';params=@{name='profiles_delete';arguments=@{id=$prof;data=$true;purge=$true}}} $sid
$r = Rpc 'settings_set' @{jsonrpc='2.0';id=11;method='tools/call';params=@{name='settings_set';arguments=@{key='theme';value='light'}}} $sid
$r = Rpc 'settings_get' @{jsonrpc='2.0';id=12;method='tools/call';params=@{name='settings_get';arguments=@{}}} $sid
$r = Rpc 'settings_restore' @{jsonrpc='2.0';id=13;method='tools/call';params=@{name='settings_set';arguments=@{key='theme';value='dark'}}} $sid
$r = Rpc 'disable' @{jsonrpc='2.0';id=14;method='tools/call';params=@{name='settings_set';arguments=@{key='mcp_enabled';value=$false}}} $sid
Start-Sleep -Milliseconds 800
& curl.exe -sS --max-time 2 $base | Out-Null
Write-Host "after-disable curl exit=$LASTEXITCODE (7 = refused)"
