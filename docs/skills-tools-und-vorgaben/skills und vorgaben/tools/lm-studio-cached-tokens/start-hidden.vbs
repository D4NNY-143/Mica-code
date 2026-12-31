' Startet den LM-Studio-Cache-Proxy ohne Konsolenfenster.
Set sh = CreateObject("WScript.Shell")
Set fso = CreateObject("Scripting.FileSystemObject")
scriptDir = fso.GetParentFolderName(WScript.ScriptFullName)
sh.Run """" & scriptDir & "\start.cmd""", 0, False
