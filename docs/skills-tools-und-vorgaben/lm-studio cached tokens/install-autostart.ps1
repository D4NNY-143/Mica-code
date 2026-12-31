# Legt eine Verknuepfung im Startup-Ordner des Benutzers an,
# damit der Proxy bei jeder Anmeldung startet. Keine Adminrechte noetig.

$here = Split-Path -Parent $MyInvocation.MyCommand.Path
$startup = [Environment]::GetFolderPath('Startup')
$lnk = Join-Path $startup 'LMStudio Cache Proxy.lnk'

$ws = New-Object -ComObject WScript.Shell
$s = $ws.CreateShortcut($lnk)
$s.TargetPath = Join-Path $here 'start-hidden.vbs'
$s.WorkingDirectory = $here
$s.Description = 'LM Studio cached_tokens Proxy (Port 1235)'
$s.Save()

Write-Output "Verknuepfung angelegt: $lnk"
