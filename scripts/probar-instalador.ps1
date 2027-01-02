# Pruebas sin registro ni accesos directos reales.
$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot '../app/windows/path.ps1')
function Assert-MaestroEqual($Actual, $Expected) {
    if ($Actual -cne $Expected) { throw "Se esperaba «${Expected}» y se obtuvo «${Actual}»." }
}
$folder = 'C:\Mis programas\Maestro'
$old = "%USERPROFILE%\bin;$folder;D:\otra"
Assert-MaestroEqual (Get-MaestroPath $old $folder add) $old
Assert-MaestroEqual (Get-MaestroPath $old 'c:\mis programas\maestro\' add) $old
Assert-MaestroEqual (Get-MaestroPath '' $folder add) $folder
Assert-MaestroEqual (Get-MaestroPath $folder $folder remove) ''
Assert-MaestroEqual (Get-MaestroPath 'C:\uno;;D:\otra;' $folder add) "C:\uno;;D:\otra;;$folder"
Assert-MaestroEqual (Get-MaestroPosition $old $folder) 1
Assert-MaestroEqual (Get-MaestroPosition $old 'C:\otro') -1
$removed = Get-MaestroPath $old $folder remove
Assert-MaestroEqual $removed '%USERPROFILE%\bin;D:\otra'
Assert-MaestroEqual (Get-MaestroPath $removed $folder add 1) $old
Assert-MaestroEqual (Get-MaestroPath 'C:\otra' $folder add 9) "C:\otra;$folder"
Assert-MaestroEqual (Get-MaestroPath "$folder;C:\otra;$folder" $folder remove) 'C:\otra'
Assert-MaestroEqual (Get-MaestroPath "$folder;C:\otra" $folder add 1) "$folder;C:\otra"

# Actualizar desinstalando antes: recordar, quitar y volver a añadir con un hueco delante.
$gap = "C:\Antes;;$folder;C:\Segunda;%USERPROFILE%\Herramientas"
$position = Get-MaestroPosition $gap $folder
# Así quita la 1.4.0: además de su carpeta, se lleva los huecos.
$compacted = @($gap -split ';' | Where-Object { $_ -and $_.TrimEnd('\') -ne $folder }) -join ';'
Assert-MaestroEqual (Get-MaestroPath $compacted $folder add $position) "C:\Antes;$folder;C:\Segunda;%USERPROFILE%\Herramientas"
# Desde la 1.4.1 los huecos se quedan y el PATH vuelve tal cual.
Assert-MaestroEqual (Get-MaestroPath (Get-MaestroPath $gap $folder remove) $folder add $position) $gap
# Sin desinstalar no se toca.
Assert-MaestroEqual (Get-MaestroPath $gap $folder add $position) $gap
$hooks = Get-Content -LiteralPath (Join-Path $PSScriptRoot '../app/windows/hooks.nsh') -Raw
if ($hooks -notmatch '(?s)!macro NSIS_HOOK_PREINSTALL\b(?:(?!!macroend).)*\$\{Silent\}\s+Call MaestroAnotaAtajo') {
    throw 'En modo silencioso hay que leer el atajo antes de copiar los archivos.'
}
if ($hooks -notmatch '(?s)Function MaestroAntesDeActualizar\s+Call MaestroAnotaAtajo.*?MAESTRO_PATH remember.*?MUI_CUSTOMFUNCTION_GUIINIT MaestroAntesDeActualizar') {
    throw 'Hay que recordar el atajo y el orden antes de desinstalar.'
}
'Comprobaciones del instalador correctas.'
