param(
    [switch]$RebuildApps,
    [string]$ProjectsRoot = (Split-Path -Parent $PSScriptRoot),
    [string]$RustCmdExeOverride = "",
    [string]$RustPsExeOverride = ""
)

$ErrorActionPreference = "Stop"
$scriptDir = Split-Path -Parent $MyInvocation.MyCommand.Path
Push-Location $scriptDir
try {
    $rustCmdDir = Join-Path $ProjectsRoot "rust-cmd"
    $rustPsDir  = Join-Path $ProjectsRoot "rust-ps"

    $rustCmdExe = if ($RustCmdExeOverride) { $RustCmdExeOverride } else { Join-Path $rustCmdDir "target\release\rust-cmd.exe" }
    $rustPsExe  = if ($RustPsExeOverride)  { $RustPsExeOverride }  else { Join-Path $rustPsDir "target\release\rust-ps.exe" }

    if ($RebuildApps -or -not (Test-Path $rustCmdExe)) {
        Write-Host "[1/5] Building rust-cmd (release)..."
        cargo build --release --manifest-path (Join-Path $rustCmdDir "Cargo.toml")
        if ($LASTEXITCODE -ne 0) { throw "Failed to build rust-cmd" }
    }
    if ($RebuildApps -or -not (Test-Path $rustPsExe)) {
        Write-Host "[1/5] Building rust-ps (release)..."
        cargo build --release --manifest-path (Join-Path $rustPsDir "Cargo.toml")
        if ($LASTEXITCODE -ne 0) { throw "Failed to build rust-ps" }
    }

    foreach ($bin in @($rustCmdExe, $rustPsExe)) {
        if (-not (Test-Path $bin)) {
            throw "Required binary not found: $bin"
        }
    }

    Write-Host "[2/5] Generating installer icon..."
    $installerIco = Join-Path $scriptDir "assets\installer.ico"
    python (Join-Path $scriptDir "make_icon.py")
    if ($LASTEXITCODE -ne 0) { throw "Failed to generate installer.ico" }

    Write-Host "[3/5] Staging offline payload (rust-cmd & rust-ps only)..."
    $buildDir   = Join-Path $scriptDir "build"
    $stageDir   = Join-Path $buildDir "stage"
    $payloadZip = Join-Path $buildDir "payload.zip"
    $distDir    = Join-Path $scriptDir "dist"

    if (Test-Path $buildDir) { Remove-Item -Recurse -Force $buildDir }
    New-Item -ItemType Directory -Force -Path `
        (Join-Path $stageDir "apps\rust-cmd"), `
        (Join-Path $stageDir "apps\rust-ps"), `
        (Join-Path $stageDir "icons"), `
        $distDir | Out-Null

    Copy-Item $rustCmdExe (Join-Path $stageDir "apps\rust-cmd\rust-cmd.exe")
    Copy-Item $rustPsExe  (Join-Path $stageDir "apps\rust-ps\rust-ps.exe")

    $rustCmdIco      = Join-Path $rustCmdDir "assets\rust-cmd.ico"
    $rustCmdAdminIco = Join-Path $rustCmdDir "assets\rust-cmd-admin.ico"
    $rustPsIco       = Join-Path $rustPsDir "assets\rust-ps.ico"
    $rustPsAdminIco  = Join-Path $rustPsDir "assets\rust-ps-admin.ico"

    Copy-Item $installerIco    (Join-Path $stageDir "icons\installer.ico")
    Copy-Item $rustCmdAdminIco (Join-Path $stageDir "icons\rust-cmd-admin.ico")
    Copy-Item $rustPsAdminIco  (Join-Path $stageDir "icons\rust-ps-admin.ico")

    Write-Host "[4/5] Compressing payload.zip..."
    Add-Type -AssemblyName System.IO.Compression.FileSystem
    [System.IO.Compression.ZipFile]::CreateFromDirectory(
        $stageDir,
        $payloadZip,
        [System.IO.Compression.CompressionLevel]::Optimal,
        $false
    )
    $zipSize = (Get-Item $payloadZip).Length
    Write-Host "      payload.zip created ($([math]::Round($zipSize / 1KB, 1)) KB)"

    Write-Host "[5/5] Compiling WinTools-4in1-Setup.exe..."
    $fx  = "C:\Windows\Microsoft.NET\Framework64\v4.0.30319"
    $csc = Join-Path $fx "csc.exe"
    if (-not (Test-Path $csc)) { throw "C# compiler not found: $csc" }

    $sourcesJson = Join-Path $scriptDir "sources.json"
    $outExe      = Join-Path $distDir "WinTools-4in1-Setup.exe"

    $srcFiles = @(
        (Join-Path $scriptDir "src\Models.cs"),
        (Join-Path $scriptDir "src\Localization.cs"),
        (Join-Path $scriptDir "src\ShellLink.cs"),
        (Join-Path $scriptDir "src\PathManager.cs"),
        (Join-Path $scriptDir "src\InstallerEngine.cs"),
        (Join-Path $scriptDir "src\MainForm.cs"),
        (Join-Path $scriptDir "src\Program.cs")
    )

    $cscArgs = @(
        "/nologo",
        "/target:winexe",
        "/optimize+",
        "/platform:x64",
        "/win32icon:$installerIco",
        "/r:System.Windows.Forms.dll",
        "/r:System.Drawing.dll",
        "/r:$fx\System.IO.Compression.dll",
        "/r:$fx\System.IO.Compression.FileSystem.dll",
        "/r:$fx\System.Web.Extensions.dll",
        "/res:$payloadZip,payload.zip",
        "/res:$sourcesJson,sources.json",
        "/res:$installerIco,installer.ico",
        "/res:$rustCmdIco,rust-cmd.ico",
        "/res:$rustCmdAdminIco,rust-cmd-admin.ico",
        "/res:$rustPsIco,rust-ps.ico",
        "/res:$rustPsAdminIco,rust-ps-admin.ico",
        "/out:$outExe"
    ) + $srcFiles

    & $csc @cscArgs
    if ($LASTEXITCODE -ne 0) {
        throw "csc.exe failed with exit code $LASTEXITCODE"
    }

    $exeItem = Get-Item $outExe
    $hash = (Get-FileHash $outExe -Algorithm SHA256).Hash
    Write-Host ""
    Write-Host "Build succeeded!"
    Write-Host "  Output : $($exeItem.FullName)"
    Write-Host "  Size   : $([math]::Round($exeItem.Length / 1MB, 2)) MB ($($exeItem.Length) bytes)"
    Write-Host "  SHA256 : $hash"
} finally {
    Pop-Location
}
