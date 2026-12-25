; ClipMaster NSIS installer hooks: safely append/remove $INSTDIR from User PATH
; without NSIS's 1024-char registry string limit. Pass /NO_PATH to skip PATH edit.

!macro NSIS_HOOK_POSTINSTALL
  ${GetOptions} $CMDLINE "/NO_PATH" $R0
  ${If} ${Errors}
    nsExec::ExecToLog 'powershell.exe -NoProfile -NonInteractive -ExecutionPolicy Bypass -Command "$$dir = ''$INSTDIR''.TrimEnd(''\''); $$cur = [Environment]::GetEnvironmentVariable(''Path'',''User''); $$parts = @(); if ($$cur) {{ $$parts = $$cur.Split('';'') | Where-Object {{ $$_.Trim() -ne '''' }} }}; if (-not ($$parts | Where-Object {{ $$_.Trim().TrimEnd(''\'').ToLower() -eq $$dir.ToLower() }})) {{ $$next = (($$parts + $$dir) -join '';''); [Environment]::SetEnvironmentVariable(''Path'', $$next, ''User'') }}"'
  ${EndIf}
!macroend

!macro NSIS_HOOK_PREUNINSTALL
  nsExec::ExecToLog 'powershell.exe -NoProfile -NonInteractive -ExecutionPolicy Bypass -Command "$$dir = ''$INSTDIR''.TrimEnd(''\'').ToLower(); $$cur = [Environment]::GetEnvironmentVariable(''Path'',''User''); if ($$cur) {{ $$parts = $$cur.Split('';'') | Where-Object {{ $$_.Trim() -ne '''' -and $$_.Trim().TrimEnd(''\'').ToLower() -ne $$dir }}; [Environment]::SetEnvironmentVariable(''Path'', ($$parts -join '';''), ''User'') }}"'
!macroend
