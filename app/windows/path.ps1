param([ValidateSet('add', 'remove', 'remember')][string]$Action, [string]$Dir)
$ErrorActionPreference = 'Stop'

# La posición cuenta solo entradas no vacías: hasta la 1.4.0, desinstalar también quitaba los huecos.
function Get-MaestroPosition([string]$Value, [string]$Folder) {
    $before = 0
    foreach ($item in ($Value -split ';')) {
        if ($item.TrimEnd('\') -eq $Folder.TrimEnd('\')) { return $before }
        if ($item) { $before++ }
    }
    return -1
}

function Get-MaestroPath([string]$Value, [string]$Folder, [string]$Mode, [int]$Position = -1) {
    $Folder = $Folder.TrimEnd('\')
    if (!$Folder -or $Folder.Contains(';')) { throw 'Carpeta no válida para el PATH.' }
    $parts = [Collections.Generic.List[string]]::new()
    foreach ($item in ($Value -split ';')) {
        if ($item.TrimEnd('\') -eq $Folder) {
            # Una actualización en la misma carpeta no debe cambiar el orden ni la escritura.
            if ($Mode -eq 'add') { return $Value }
        } elseif ($Value.Length) {
            $parts.Add($item)
        }
    }
    if ($Mode -eq 'add') {
        # Delante de la entrada que le seguía; sin posición o sin esa entrada, al final.
        $at = 0
        $before = 0
        while ($at -lt $parts.Count) {
            if ($parts[$at]) {
                if ($before -eq $Position) { break }
                $before++
            }
            $at++
        }
        $parts.Insert($at, $Folder)
    }
    return $parts -join ';'
}

if ($MyInvocation.InvocationName -eq '.') { return }
if (!$Action -or !$Dir) { throw 'Falta la acción o la carpeta de Maestro.' }
$positionFile = Join-Path $PSScriptRoot 'maestro-position.json'
$key = [Microsoft.Win32.Registry]::CurrentUser.CreateSubKey('Environment')
try {
    $old = [string]$key.GetValue('Path', '', 'DoNotExpandEnvironmentNames')
    if ($Action -eq 'remember') {
        $index = Get-MaestroPosition $old $Dir
        if ($index -ge 0) {
            @{ folder = $Dir; position = $index } | ConvertTo-Json | Set-Content -LiteralPath $positionFile -Encoding UTF8
        }
        return
    }
    $index = -1
    if ($Action -eq 'add' -and (Test-Path -LiteralPath $positionFile)) {
        $saved = Get-Content -LiteralPath $positionFile -Raw -Encoding UTF8 | ConvertFrom-Json
        if ($saved.folder -eq $Dir) { $index = $saved.position }
    }
    $new = Get-MaestroPath $old $Dir $Action $index
    if ($new -ceq $old) { return }
    $kind = if ($null -eq $key.GetValue('Path')) { 'ExpandString' } else { $key.GetValueKind('Path') }
    $key.SetValue('Path', $new, $kind)
}
finally { $key.Dispose() }
# Avisa al sistema: las terminales nuevas verán el cambio sin cerrar sesión.
Add-Type -Namespace Maestro -Name Env -MemberDefinition '[DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr SendMessageTimeout(IntPtr h, uint m, UIntPtr w, string l, uint f, uint t, out UIntPtr r);'
$r = [UIntPtr]::Zero
[void][Maestro.Env]::SendMessageTimeout([IntPtr]0xffff, 0x1A, [UIntPtr]::Zero, 'Environment', 2, 3000, [ref]$r)
