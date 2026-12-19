param([ValidateSet('stable', 'test')][string]$Channel = 'stable')

$ErrorActionPreference = 'Stop'
$release = if ($Channel -eq 'test') { 'test' } else { 'latest' }
$baseUrl = "https://packages.myeasytoolkit.com/releases/$release"
$french = [Globalization.CultureInfo]::CurrentUICulture.TwoLetterISOLanguageName -eq 'fr'
$messages = if ($french) {
    @{
        Architecture = 'Architecture non prise en charge.'
        InvalidChecksum = 'Somme de contrôle invalide.'
        WrongChecksum = 'La somme de contrôle ne correspond pas.'
        UnreadableVersion = 'Version MyEasyToolkit illisible.'
        StableVersion = 'La version stable doit être finale.'
        ChannelFailed = 'Impossible de sauvegarder le canal MyEasyToolkit.'
        KeptNewer = 'Version installée plus récente conservée.'
        Installed = 'Installation terminée. Lancez : myeasytoolkit'
    }
} else {
    @{
        Architecture = 'Unsupported architecture.'
        InvalidChecksum = 'Invalid checksum.'
        WrongChecksum = 'The checksum does not match.'
        UnreadableVersion = 'Cannot read the MyEasyToolkit version.'
        StableVersion = 'The stable version must be final.'
        ChannelFailed = 'Could not save the MyEasyToolkit channel.'
        KeptNewer = 'Kept the newer installed version.'
        Installed = 'Installed. Run: myeasytoolkit'
    }
}
function Read-MetVersion($Executable, $OutputFile) {
    $process = Start-Process -FilePath $Executable -ArgumentList '--version' -NoNewWindow -Wait -PassThru -RedirectStandardOutput $OutputFile
    $line = ([string](Get-Content -Raw $OutputFile)).Trim()
    if ($process.ExitCode -ne 0 -or $line -cnotmatch '^myeasytoolkit (0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)(-test\.([1-9][0-9]*))?$') {
        throw $messages.UnreadableVersion
    }
    $final = if ($Matches[5]) { 0 } else { 1 }
    @([UInt64]$Matches[1], [UInt64]$Matches[2], [UInt64]$Matches[3], $final, [UInt64]$Matches[5])
}

function Test-MetVersionOlder($Left, $Right) {
    for ($index = 0; $index -lt $Left.Count; $index++) {
        if ($Left[$index] -ne $Right[$index]) { return $Left[$index] -lt $Right[$index] }
    }
    return $false
}

function Set-MetChannel($Executable, $Version) {
    # The last historical standalone installer deployed 0.1.8 without update.
    if ($Channel -eq 'test' -or (Test-MetVersionOlder @(0, 1, 8, 1, 0) $Version)) {
        $process = Start-Process -FilePath $Executable -ArgumentList 'update', '--channel', $Channel.ToLowerInvariant() -NoNewWindow -Wait -PassThru
        if ($process.ExitCode -ne 0) { throw $messages.ChannelFailed }
    }
}
# A 32-bit PowerShell process on 64-bit Windows reports the native
# architecture through PROCESSOR_ARCHITEW6432.
$nativeArch = if ($env:PROCESSOR_ARCHITEW6432) { $env:PROCESSOR_ARCHITEW6432 } else { $env:PROCESSOR_ARCHITECTURE }
$arch = switch ($nativeArch) {
    'AMD64' { 'amd64' }
    'ARM64' { 'arm64' }
    default { throw $messages.Architecture }
}
$file = "myeasytoolkit-windows-$arch.exe"
$tempDir = Join-Path ([System.IO.Path]::GetTempPath()) ([System.IO.Path]::GetRandomFileName())
try {
    New-Item -ItemType Directory -Path $tempDir | Out-Null
    $binary = Join-Path $tempDir $file
    $checksum = Join-Path $tempDir "$file.sha256"
    Invoke-WebRequest -UseBasicParsing "$baseUrl/$file" -OutFile $binary
    Invoke-WebRequest -UseBasicParsing "$baseUrl/$file.sha256" -OutFile $checksum
    $expected = ((Get-Content -Raw $checksum).Trim() -split '\s+')[0]
    if ($expected -notmatch '^[a-fA-F0-9]{64}$') { throw $messages.InvalidChecksum }
    if ((Get-FileHash -Algorithm SHA256 $binary).Hash -ne $expected) { throw $messages.WrongChecksum }
    $binDir = Join-Path $env:LOCALAPPDATA 'MyEasyToolkit\bin'
    $destination = Join-Path $binDir 'myeasytoolkit.exe'
    $versionOutput = Join-Path $tempDir 'version.txt'
    $newVersion = Read-MetVersion $binary $versionOutput
    if ($Channel -eq 'stable' -and !$newVersion[3]) { throw $messages.StableVersion }
    if (Test-Path -LiteralPath $destination) {
        $oldVersion = Read-MetVersion $destination $versionOutput
        if (Test-MetVersionOlder $newVersion $oldVersion) {
            Set-MetChannel $destination $oldVersion
            Write-Host $messages.KeptNewer
            return
        }
    }
    New-Item -ItemType Directory -Force -Path $binDir | Out-Null
    Set-MetChannel $binary $newVersion
    Copy-Item -Force $binary $destination
    $userPath = [Environment]::GetEnvironmentVariable('Path', 'User')
    if (($userPath -split ';') -notcontains $binDir) {
        [Environment]::SetEnvironmentVariable('Path', (($userPath, $binDir | Where-Object { $_ }) -join ';'), 'User')
    }
    if (($env:Path -split ';') -notcontains $binDir) { $env:Path += ";$binDir" }
    Write-Host $messages.Installed
} finally {
    if (Test-Path $tempDir) { Remove-Item -Recurse -Force $tempDir }
}
