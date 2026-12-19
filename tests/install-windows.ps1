$ErrorActionPreference = 'Stop'
$workDir = Join-Path ([IO.Path]::GetTempPath()) ([IO.Path]::GetRandomFileName())
New-Item -ItemType Directory $workDir | Out-Null
$previousAppData = $env:LOCALAPPDATA
$previousPath = [Environment]::GetEnvironmentVariable('Path', 'User')
$previousProcessPath = $env:Path
$previousArchitecture = $env:PROCESSOR_ARCHITECTURE
$previousNativeArchitecture = $env:PROCESSOR_ARCHITEW6432
$previousCulture = [Globalization.CultureInfo]::CurrentUICulture
try {
    $env:LOCALAPPDATA = Join-Path $workDir 'appdata'
    $env:MET_TEST_FIXTURE = Join-Path $workDir 'fixture'
    $selection = Join-Path $workDir 'update-channel'
    foreach ($fixtureChannel in @('latest', 'test')) {
        $fixtureDirectory = Join-Path $env:MET_TEST_FIXTURE $fixtureChannel
        New-Item -ItemType Directory -Force $fixtureDirectory | Out-Null
        foreach ($architecture in @('amd64', 'arm64')) {
            $name = "myeasytoolkit-windows-$architecture.exe"
            $fixtureBinary = Join-Path $fixtureDirectory $name
            [IO.File]::WriteAllText($fixtureBinary, "$fixtureChannel $architecture")
            (Get-FileHash -Algorithm SHA256 $fixtureBinary).Hash | Set-Content (Join-Path $fixtureDirectory "$name.sha256")
        }
    }
    function Invoke-WebRequest {
        param([switch]$UseBasicParsing, [string]$Uri, [string]$OutFile)
        $asset = $Uri.Replace('https://packages.myeasytoolkit.com/releases/', '')
        Copy-Item (Join-Path $env:MET_TEST_FIXTURE $asset) $OutFile
    }
    function Start-Process {
        param([string]$FilePath, [string[]]$ArgumentList, [switch]$NoNewWindow, [switch]$Wait, [switch]$PassThru, [string]$RedirectStandardOutput)
        if ($ArgumentList[0] -eq '--version') {
            $version = if ((Get-Content -Raw $FilePath) -like 'test *') { '0.1.9-test.123' } else { '0.1.8' }
            "myeasytoolkit $version" | Set-Content $RedirectStandardOutput
        } elseif ($ArgumentList.Count -eq 3 -and $ArgumentList[0] -eq 'update' -and $ArgumentList[1] -eq '--channel') {
            Set-Content -Path $selection -Value $ArgumentList[2]
        } else {
            throw 'Unexpected installer subprocess.'
        }
        @{ ExitCode = 0 }
    }
    $installer = "$PSScriptRoot/../installers/install.ps1"
    $installed = Join-Path $env:LOCALAPPDATA 'MyEasyToolkit/bin/myeasytoolkit.exe'
    $cases = @(
        @{ Process = 'AMD64'; Native = $null; Expected = 'amd64' },
        @{ Process = 'ARM64'; Native = $null; Expected = 'arm64' },
        @{ Process = 'x86'; Native = 'AMD64'; Expected = 'amd64' },
        @{ Process = 'x86'; Native = 'ARM64'; Expected = 'arm64' }
    )
    foreach ($case in $cases) {
        $env:PROCESSOR_ARCHITECTURE = $case.Process
        $env:PROCESSOR_ARCHITEW6432 = $case.Native
        # Match the public irm ... | iex command, without making a network request.
        Get-Content -Raw $installer | Invoke-Expression
        if ((Get-Content -Raw $installed) -ne "latest $($case.Expected)") {
            throw "Incorrect binary for $($case.Process) / $($case.Native)"
        }
    }
    $env:PROCESSOR_ARCHITECTURE = 'AMD64'
    $env:PROCESSOR_ARCHITEW6432 = $null
    if (Test-Path $selection) { throw 'The 0.1.8 installer tried to use update.' }
    & ([ScriptBlock]::Create((Get-Content -Raw $installer))) -Channel test
    if ((Get-Content -Raw $installed) -ne 'test amd64' -or (Get-Content $selection) -ne 'test') {
        throw 'The test channel was not installed or recorded.'
    }
    & ([ScriptBlock]::Create((Get-Content -Raw $installer))) -Channel stable
    if ((Get-Content -Raw $installed) -ne 'test amd64' -or (Get-Content $selection) -ne 'stable') {
        throw 'Returning to stable must record the preference and preserve the newer binary.'
    }
    $rejected = $false
    try { & $installer -Channel unknown } catch { $rejected = $true }
    if (!$rejected) { throw 'An unknown channel was accepted.' }
    'wrong checksum' | Set-Content (Join-Path $env:MET_TEST_FIXTURE 'latest/myeasytoolkit-windows-amd64.exe.sha256')
    $rejected = $false
    try { Get-Content -Raw $installer | Invoke-Expression } catch { $rejected = $true }
    if (!$rejected) { throw 'An invalid checksum was accepted.' }
    $env:PROCESSOR_ARCHITECTURE = 'x86'
    # Invoke-Expression shares this scope: no name here may be one of the installer's.
    $refusals = @{
        'fr-CA' = 'Architecture non prise en charge'
        'en-US' = 'Unsupported architecture'
        'de-DE' = 'Unsupported architecture'
    }
    foreach ($culture in @($refusals.Keys)) {
        [Globalization.CultureInfo]::CurrentUICulture = $culture
        $rejected = $false
        try { Get-Content -Raw $installer | Invoke-Expression } catch {
            if ($_.Exception.Message -notmatch $refusals[$culture]) { throw }
            $rejected = $true
        }
        if (!$rejected) { throw 'An unsupported architecture was accepted.' }
    }
} finally {
    [Globalization.CultureInfo]::CurrentUICulture = $previousCulture
    [Environment]::SetEnvironmentVariable('Path', $previousPath, 'User')
    $env:Path = $previousProcessPath
    $env:LOCALAPPDATA = $previousAppData
    $env:PROCESSOR_ARCHITECTURE = $previousArchitecture
    $env:PROCESSOR_ARCHITEW6432 = $previousNativeArchitecture
    Remove-Item Env:MET_TEST_FIXTURE -ErrorAction SilentlyContinue
    Remove-Item -Recurse -Force $workDir
}

# La CI construit le binaire avant ce test. Vérifier ses importations PE évite
# de masquer une dépendance au redistribuable préinstallé sur les runners.
$release = Join-Path $PSScriptRoot '../target/release/myeasytoolkit.exe'
if (Test-Path $release) {
    & "$PSScriptRoot/check-windows-runtime.ps1" -Executable $release
    # Un faux import MSVCR doit être détecté, même sur un runner ayant déjà le runtime.
    $bytes = [IO.File]::ReadAllBytes((Resolve-Path $release))
    $text = [Text.Encoding]::ASCII.GetString($bytes)
    # Le nom peut également apparaître dans des chaînes de code, avant la table
    # d'importation. Remplacer toutes les occurrences de même longueur garantit
    # que le nom référencé par la table PE fait partie de la fixture modifiée.
    $fakeImport = [Text.Encoding]::ASCII.GetBytes('MSVCR120.dll')
    $offset = $text.IndexOf('KERNEL32.dll', [StringComparison]::OrdinalIgnoreCase)
    if ($offset -lt 0) { throw 'Import système KERNEL32.dll introuvable dans le binaire de test.' }
    while ($offset -ge 0) {
        [Array]::Copy($fakeImport, 0, $bytes, $offset, $fakeImport.Length)
        $offset = $text.IndexOf('KERNEL32.dll', $offset + $fakeImport.Length, [StringComparison]::OrdinalIgnoreCase)
    }
    $fakePe = Join-Path ([IO.Path]::GetTempPath()) ([IO.Path]::GetRandomFileName())
    try {
        [IO.File]::WriteAllBytes($fakePe, $bytes)
        $rejected = $false
        try { & "$PSScriptRoot/check-windows-runtime.ps1" -Executable $fakePe } catch { $rejected = $true }
        if (!$rejected) { throw 'Un import dynamique MSVCR aurait dû être refusé.' }
    } finally {
        Remove-Item -Force $fakePe -ErrorAction SilentlyContinue
    }
} elseif ($env:GITHUB_ACTIONS -eq 'true') {
    throw 'Binaire Windows de publication introuvable pour le contrôle PE.'
}
