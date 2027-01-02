; Añade y quita la carpeta de Maestro en el PATH del usuario, y conserva el atajo de teclado al actualizar.
; Lo hace PowerShell porque NSIS recorta las variables largas y podría dañar el PATH.
; Se guarda ya: dentro de la macro, esta ruta sería la del instalador generado.
!define MAESTRO_WINDOWS "${__FILEDIR__}"

!macro MAESTRO_PATH ACTION
  File "/oname=$PLUGINSDIR\path.ps1" "${MAESTRO_WINDOWS}\path.ps1"
  nsExec::ExecToLog '"$SYSDIR\WindowsPowerShell\v1.0\powershell.exe" -NoProfile -NonInteractive -ExecutionPolicy Bypass -File "$PLUGINSDIR\path.ps1" ${ACTION} "$INSTDIR"'
  Pop $0
!macroend

; El atajo de teclado vive en el acceso directo del menú Inicio. «Desinstalar antes de instalar», que es lo que
; el asistente trae marcado, borra ese archivo: el atajo se anota al abrirlo y se devuelve al final.
; Son dos bytes en la posición 64 del archivo: https://learn.microsoft.com/openspecs/windows_protocols/ms-shllink
Var MaestroTecla
Var MaestroModificador

Function MaestroAnotaAtajo
  ClearErrors
  FileOpen $0 "$SMPROGRAMS\Maestro.lnk" r
  ${IfNot} ${Errors}
    FileSeek $0 64
    FileReadByte $0 $MaestroTecla
    FileReadByte $0 $MaestroModificador
    FileClose $0
  ${EndIf}
FunctionEnd
Function MaestroAntesDeActualizar
  Call MaestroAnotaAtajo
  ; Si el asistente quita la versión anterior, su desinstalador también quita la entrada.
  InitPluginsDir
  !insertmacro MAESTRO_PATH remember
FunctionEnd
!define MUI_CUSTOMFUNCTION_GUIINIT MaestroAntesDeActualizar

!macro NSIS_HOOK_PREINSTALL
  ; En modo silencioso NSIS omite la inicialización de la ventana.
  ${If} ${Silent}
    Call MaestroAnotaAtajo
  ${EndIf}
!macroend

!macro NSIS_HOOK_POSTINSTALL
  InitPluginsDir
  !insertmacro MAESTRO_PATH add
  ${If} $MaestroModificador = 6 ; Ctrl y Alt
    IntFmt $0 "%c" $MaestroTecla
    ; Con `mst` y no escribiendo los bytes: así Windows además lo activa.
    nsExec::ExecToLog '"$INSTDIR\mst.exe" atajo $0'
    Pop $0
  ${EndIf}
!macroend

; Después, no antes: si se cancela la desinstalación, el PATH debe quedar como estaba.
!macro NSIS_HOOK_POSTUNINSTALL
  InitPluginsDir
  !insertmacro MAESTRO_PATH remove
!macroend
