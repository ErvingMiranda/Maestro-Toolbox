param([ValidateSet('add', 'remove')][string]$Action, [string]$Dir)
$ErrorActionPreference = 'Stop'
$key = [Microsoft.Win32.Registry]::CurrentUser.CreateSubKey('Environment')
try {
    # Sin expandir: reescribir el valor expandido rompería entradas como %USERPROFILE%\bin.
    $old = [string]$key.GetValue('Path', '', 'DoNotExpandEnvironmentNames')
    $Dir = $Dir.TrimEnd('\')
    $parts = @($old -split ';' | Where-Object { $_ -and $_.TrimEnd('\') -ne $Dir })
    if ($Action -eq 'add') { $parts += $Dir }
    $new = $parts -join ';'
    if ($new -ceq $old) { return }
    $key.SetValue('Path', $new, 'ExpandString')
}
finally { $key.Dispose() }
# Avisa al sistema: las terminales nuevas verán el cambio sin cerrar sesión.
Add-Type -Namespace Maestro -Name Env -MemberDefinition '[DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr SendMessageTimeout(IntPtr h, uint m, UIntPtr w, string l, uint f, uint t, out UIntPtr r);'
$r = [UIntPtr]::Zero
[void][Maestro.Env]::SendMessageTimeout([IntPtr]0xffff, 0x1A, [UIntPtr]::Zero, 'Environment', 2, 3000, [ref]$r)
