; ClipMaster NSIS installer hooks: safely append/remove $INSTDIR from User PATH
; without NSIS's 1024-char registry string limit. Pass /NO_PATH to skip PATH edit.
; Writes a temp .ps1 helper and invokes PowerShell with -File so spaces, braces,
; and single quotes in $INSTDIR never break quoting.

!macro _CM_WRITE_PATH_SCRIPT _outPath
  FileOpen $R9 "${_outPath}" w
  FileWrite $R9 "param([string]$$Dir, [string]$$Mode)$\r$\n"
  FileWrite $R9 "$$target = $$Dir.TrimEnd('\')$\r$\n"
  FileWrite $R9 "$$cur = [Environment]::GetEnvironmentVariable('Path', 'User')$\r$\n"
  FileWrite $R9 "$$parts = @()$\r$\n"
  FileWrite $R9 "if ($$cur) { $$parts = $$cur.Split(';') | Where-Object { $$_.Trim() -ne '' } }$\r$\n"
  FileWrite $R9 "$$norm = $$target.ToLowerInvariant()$\r$\n"
  FileWrite $R9 "if ($$Mode -eq 'add') {$\r$\n"
  FileWrite $R9 "  if (-not ($$parts | Where-Object { $$_.Trim().TrimEnd('\').ToLowerInvariant() -eq $$norm })) {$\r$\n"
  FileWrite $R9 "    $$next = (@($$parts) + $$target) -join ';'$\r$\n"
  FileWrite $R9 "    [Environment]::SetEnvironmentVariable('Path', $$next, 'User')$\r$\n"
  FileWrite $R9 "  }$\r$\n"
  FileWrite $R9 "} elseif ($$Mode -eq 'remove') {$\r$\n"
  FileWrite $R9 "  $$kept = @($$parts | Where-Object { $$_.Trim().TrimEnd('\').ToLowerInvariant() -ne $$norm })$\r$\n"
  FileWrite $R9 "  [Environment]::SetEnvironmentVariable('Path', ($$kept -join ';'), 'User')$\r$\n"
  FileWrite $R9 "}$\r$\n"
  FileClose $R9
!macroend

!macro NSIS_HOOK_POSTINSTALL
  ${GetOptions} $CMDLINE "/NO_PATH" $R0
  ${If} ${Errors}
    InitPluginsDir
    !insertmacro _CM_WRITE_PATH_SCRIPT "$PLUGINSDIR\cm-path.ps1"
    nsExec::ExecToLog 'powershell.exe -NoProfile -NonInteractive -ExecutionPolicy Bypass -File "$PLUGINSDIR\cm-path.ps1" -Dir "$INSTDIR" -Mode add'
  ${EndIf}
!macroend

!macro NSIS_HOOK_PREUNINSTALL
  !insertmacro _CM_WRITE_PATH_SCRIPT "$TEMP\cm-path-uninstall.ps1"
  nsExec::ExecToLog 'powershell.exe -NoProfile -NonInteractive -ExecutionPolicy Bypass -File "$TEMP\cm-path-uninstall.ps1" -Dir "$INSTDIR" -Mode remove'
  Delete "$TEMP\cm-path-uninstall.ps1"
!macroend
