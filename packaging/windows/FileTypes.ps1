# Explicit opt-in only. Register a per-user Open With entry without changing a default.
param([Parameter(Mandatory = $true)][ValidateSet("Add", "Remove")][string]$Action)
$ErrorActionPreference = "Stop"
$application = (Resolve-Path -LiteralPath (Join-Path $PSScriptRoot "Nihime.exe")).Path
$identifier = "OpenJTD.Document"
$root = [Microsoft.Win32.Registry]::CurrentUser
$classes = "Software\Classes"
$command = '"{0}" "%1"' -f $application
$commandKey = "$classes\$identifier\shell\open\command"
$current = $root.OpenSubKey($commandKey)
if ($null -ne $current) {
    $previous = $current.GetValue("")
    $current.Dispose()
    if ($previous -ne $command) { throw "A different Nihime installation owns the file types." }
} elseif ($Action -eq "Remove") {
    return
}
if ($Action -eq "Add") {
    $program = $root.CreateSubKey("$classes\$identifier")
    $program.SetValue("", "Nihime")
    $program.Dispose()
    $key = $root.CreateSubKey($commandKey)
    $key.SetValue("", $command)
    $key.Dispose()
}
foreach ($suffix in @(".jtd",".jtt",".jttc",".odt",".txt")) {
    $path = "$classes\$suffix\OpenWithProgids"
    if ($Action -eq "Add") {
        $key = $root.CreateSubKey($path)
        $key.SetValue($identifier, "", [Microsoft.Win32.RegistryValueKind]::String)
    } else {
        $key = $root.OpenSubKey($path, $true)
        if ($null -eq $key) { continue }
        $key.DeleteValue($identifier, $false)
    }
    $key.Dispose()
}
if ($Action -eq "Remove") {
    $root.DeleteSubKeyTree("$classes\$identifier", $false)
}
