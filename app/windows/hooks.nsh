; Añade y quita la carpeta de Maestro en el PATH del usuario.
; Lo hace PowerShell porque NSIS recorta las variables largas y podría dañar el PATH.
; Se guarda ya: dentro de la macro, esta ruta sería la del instalador generado.
!define MAESTRO_WINDOWS "${__FILEDIR__}"

!macro MAESTRO_PATH ACTION
  File "/oname=$PLUGINSDIR\path.ps1" "${MAESTRO_WINDOWS}\path.ps1"
  nsExec::ExecToLog '"$SYSDIR\WindowsPowerShell\v1.0\powershell.exe" -NoProfile -NonInteractive -ExecutionPolicy Bypass -File "$PLUGINSDIR\path.ps1" ${ACTION} "$INSTDIR"'
  Pop $0
!macroend

!macro NSIS_HOOK_POSTINSTALL
  InitPluginsDir
  !insertmacro MAESTRO_PATH add
!macroend

; Después, no antes: si se cancela la desinstalación, el PATH debe quedar como estaba.
!macro NSIS_HOOK_POSTUNINSTALL
  InitPluginsDir
  !insertmacro MAESTRO_PATH remove
!macroend
