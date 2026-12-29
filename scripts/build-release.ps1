# Run from a PowerShell session with the x64 MSVC tools available.
[CmdletBinding()]
param(
    [Parameter(Mandatory)]
    [string] $TauriCli
)

$ErrorActionPreference = 'Stop'
$repo = (Resolve-Path -LiteralPath (Join-Path $PSScriptRoot '..')).Path
$cli = (Resolve-Path -LiteralPath $TauriCli).Path
$package = Get-Content -LiteralPath (Join-Path $repo 'src-tauri/tauri.conf.json') -Raw | ConvertFrom-Json
$version = $package.version
if ($version -notmatch '^\d+\.\d+\.\d+$') { throw 'Set a stable numeric release version.' }

$vault = Join-Path ([Environment]::GetFolderPath('LocalApplicationData')) 'SCClientForkSigning'
$key = Join-Path $vault 'updater.key'
$publicKey = Join-Path $vault 'updater.key.pub'
$passwordFile = Join-Path $vault 'updater-password.dpapi'
if (!$package.plugins.updater.requireSignedVersion -or
    (Get-Content -LiteralPath $publicKey -Raw).Trim() -cne $package.plugins.updater.pubkey) {
    throw 'Use the existing update key and require signatures bound to the released version.'
}
$sid = [Security.Principal.WindowsIdentity]::GetCurrent().User
$vaultAcl = Get-Acl -LiteralPath $vault
foreach ($path in @($vault, $key, $passwordFile)) {
    if ((Get-Item -LiteralPath $path).Attributes -band [IO.FileAttributes]::ReparsePoint) {
        throw 'Signing paths cannot be reparse points.'
    }
    $acl = Get-Acl -LiteralPath $path
    $rules = $acl.GetAccessRules($true, $true, [Security.Principal.SecurityIdentifier])
    if ($acl.GetOwner([Security.Principal.SecurityIdentifier]) -ne $sid -or
        $rules.Count -ne 1 -or $rules[0].IdentityReference -ne $sid) {
        throw 'Signing storage must be restricted to the current user.'
    }
}
if (!$vaultAcl.AreAccessRulesProtected) { throw 'Signing folder ACL must be protected.' }
foreach ($name in 'TAURI_SIGNING_PRIVATE_KEY','TAURI_SIGNING_PRIVATE_KEY_PATH','TAURI_SIGNING_PRIVATE_KEY_PASSWORD') {
    if ([Environment]::GetEnvironmentVariable($name, 'Process')) {
        throw 'Start in a shell without preloaded signing credentials.'
    }
}

$triple = 'x86_64-pc-windows-msvc'
$target = Join-Path $repo "src-tauri/target/v$version-updater"
$output = Join-Path $target 'release-assets'
if (Test-Path -LiteralPath $output) { throw 'Release assets already exist. Verify or archive the existing staging directory first.' }

$previousTarget = $env:CARGO_TARGET_DIR
$previousOffline = $env:CARGO_NET_OFFLINE
Push-Location $repo
try {
    $env:CARGO_TARGET_DIR = $target
    $env:CARGO_NET_OFFLINE = 'true'
    & $cli tauri build --target $triple --no-bundle --ci -- --locked --offline --jobs 3
    if ($LASTEXITCODE -ne 0) { throw 'Tauri application build failed.' }

    # Only the official bundler process receives the signing environment. Cargo build
    # scripts and the PowerShell process environment never receive the password.
    Add-Type -AssemblyName System.Security.Cryptography.ProtectedData
    $secret = [Security.Cryptography.ProtectedData]::Unprotect(
        [IO.File]::ReadAllBytes($passwordFile), $null, 'CurrentUser')
    $processInfo = [Diagnostics.ProcessStartInfo]::new()
    $processInfo.FileName = $cli
    $processInfo.WorkingDirectory = $repo
    $processInfo.UseShellExecute = $false
    $processInfo.RedirectStandardOutput = $true
    $processInfo.RedirectStandardError = $true
    foreach ($arg in @('tauri', 'bundle', '--target', $triple, '--bundles', 'nsis', '--ci')) {
        $processInfo.ArgumentList.Add($arg)
    }
    try {
        if ($secret.Length -ne 32) { throw 'Unexpected signing credential format.' }
        $processInfo.Environment['TAURI_SIGNING_PRIVATE_KEY'] = $key
        $processInfo.Environment['TAURI_SIGNING_PRIVATE_KEY_PASSWORD'] = [Convert]::ToBase64String($secret)
        $bundler = [Diagnostics.Process]::Start($processInfo)
    } finally {
        [void] $processInfo.Environment.Remove('TAURI_SIGNING_PRIVATE_KEY')
        [void] $processInfo.Environment.Remove('TAURI_SIGNING_PRIVATE_KEY_PASSWORD')
        [Array]::Clear($secret, 0, $secret.Length)
    }
    try {
        $stdout = $bundler.StandardOutput.ReadToEndAsync()
        $stderr = $bundler.StandardError.ReadToEndAsync()
        $bundler.WaitForExit()
        [void] $stdout.GetAwaiter().GetResult()
        [void] $stderr.GetAwaiter().GetResult()
        if ($bundler.ExitCode -ne 0) {
            throw "Tauri NSIS bundling or signing failed (exit $($bundler.ExitCode))."
        }
    } finally { $bundler.Dispose() }

    $nsisDirectory = Join-Path $target "$triple/release/bundle/nsis"
    $source = Join-Path $nsisDirectory "$($package.productName)_${version}_x64-setup.exe"
    if (!(Test-Path -LiteralPath $source -PathType Leaf) -or !(Test-Path -LiteralPath "$source.sig" -PathType Leaf)) {
        throw 'Signed NSIS installer and its detached signature are both required.'
    }
    $signature = (Get-Content -LiteralPath "$source.sig" -Raw).Trim()
    if ($signature -notmatch '^[A-Za-z0-9+/=]+$') { throw 'Invalid signature file encoding.' }

    $name = "sc-client-fork_${version}_x64-setup.exe"
    $manifest = [ordered]@{
        version = $version
        platforms = [ordered]@{
            'windows-x86_64' = [ordered]@{
                signature = $signature
                url = "https://github.com/l0nca/sc-client-fork-for-windows/releases/download/v$version/$name"
            }
        }
    }
    # Stage on the same volume and rename only when the full release set is present.
    $staging = Join-Path $target ('release-assets-staging-' + [Guid]::NewGuid().ToString('N'))
    New-Item -ItemType Directory -Path $staging | Out-Null
    Copy-Item -LiteralPath $source -Destination (Join-Path $staging $name)
    Copy-Item -LiteralPath "$source.sig" -Destination (Join-Path $staging "$name.sig")
    $manifest | ConvertTo-Json -Depth 5 | Set-Content -LiteralPath (Join-Path $staging 'latest.json') -Encoding utf8
    $checksums = foreach ($file in @($name, "$name.sig", 'latest.json')) {
        $hash = (Get-FileHash -LiteralPath (Join-Path $staging $file) -Algorithm SHA256).Hash.ToLowerInvariant()
        "$hash  $file"
    }
    $checksums | Set-Content -LiteralPath (Join-Path $staging 'SHA256SUMS.txt') -Encoding ascii
    [IO.Directory]::Move($staging, $output)
    Get-ChildItem -LiteralPath $output | Select-Object Name,Length
} finally {
    Pop-Location
    $env:CARGO_TARGET_DIR = $previousTarget
    $env:CARGO_NET_OFFLINE = $previousOffline
}
