param(
    [switch]$RebuildApps,
    [string]$ProjectsRoot = (Split-Path -Parent $PSScriptRoot)
)

$ErrorActionPreference = "Stop"
$scriptDir = Split-Path -Parent $MyInvocation.MyCommand.Path
Push-Location $scriptDir
try {
    $rustCmdDir    = Join-Path $ProjectsRoot "rust-cmd"
    $rustPsDir     = Join-Path $ProjectsRoot "rust-ps"
    $fastlaunchDir = Join-Path $ProjectsRoot "fastlaunch"
    $pcTidyDir     = Join-Path $ProjectsRoot "pc-tidy"

    $rustCmdExe    = Join-Path $rustCmdDir "target\release\rust-cmd.exe"
    $rustPsExe     = Join-Path $rustPsDir "target\release\rust-ps.exe"
    $fastlaunchExe = Join-Path $fastlaunchDir "target\release\fastlaunch.exe"
    $pcTidyExe     = Join-Path $pcTidyDir "PC-Tidy.exe"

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
    if ($RebuildApps -or -not (Test-Path $fastlaunchExe)) {
        Write-Host "[1/5] Building fastlaunch (release)..."
        cargo build --release --manifest-path (Join-Path $fastlaunchDir "Cargo.toml")
        if ($LASTEXITCODE -ne 0) { throw "Failed to build fastlaunch" }
    }
    if ($RebuildApps -or -not (Test-Path $pcTidyExe)) {
        Write-Host "[1/5] Building PC-Tidy.exe..."
        & (Join-Path $pcTidyDir "build-exe.ps1")
        if ($LASTEXITCODE -ne 0) { throw "Failed to build PC-Tidy" }
    }

    # Verify all binaries exist
    foreach ($bin in @($rustCmdExe, $rustPsExe, $fastlaunchExe, $pcTidyExe)) {
        if (-not (Test-Path $bin)) {
            throw "Required binary not found: $bin"
        }
    }

    Write-Host "[2/5] Generating installer icon..."
    $installerIco = Join-Path $scriptDir "assets\installer.ico"
    python (Join-Path $scriptDir "make_icon.py")
    if ($LASTEXITCODE -ne 0) { throw "Failed to generate installer.ico" }

    Write-Host "[3/5] Staging 4-in-1 offline payload..."
    $buildDir = Join-Path $scriptDir "build"
    $stageDir = Join-Path $buildDir "stage"
    $payloadZip = Join-Path $buildDir "payload.zip"
    $distDir = Join-Path $scriptDir "dist"

    if (Test-Path $buildDir) { Remove-Item -Recurse -Force $buildDir }
    New-Item -ItemType Directory -Force -Path `
        (Join-Path $stageDir "apps\rust-cmd"), `
        (Join-Path $stageDir "apps\rust-ps"), `
        (Join-Path $stageDir "apps\fastlaunch"), `
        (Join-Path $stageDir "apps\pc-tidy\pc_tidy"), `
        (Join-Path $stageDir "apps\pc-tidy\assets"), `
        (Join-Path $stageDir "icons"), `
        $distDir | Out-Null

    Copy-Item $rustCmdExe (Join-Path $stageDir "apps\rust-cmd\rust-cmd.exe")
    Copy-Item $rustPsExe (Join-Path $stageDir "apps\rust-ps\rust-ps.exe")
    Copy-Item $fastlaunchExe (Join-Path $stageDir "apps\fastlaunch\fastlaunch.exe")

    # PC-Tidy files (excluding __pycache__, .pc-tidy runtime db, tests)
    Copy-Item $pcTidyExe (Join-Path $stageDir "apps\pc-tidy\PC-Tidy.exe")
    Copy-Item (Join-Path $pcTidyDir "pc-tidy.cmd") (Join-Path $stageDir "apps\pc-tidy\pc-tidy.cmd")
    Copy-Item (Join-Path $pcTidyDir "pc-tidy.ps1") (Join-Path $stageDir "apps\pc-tidy\pc-tidy.ps1")
    $pcTidyLogo = Join-Path $pcTidyDir "assets\logo.png"
    if (Test-Path $pcTidyLogo) {
        Copy-Item $pcTidyLogo (Join-Path $stageDir "apps\pc-tidy\assets\logo.png")
    }

    $pcTidyPkgSrc = Join-Path $pcTidyDir "pc_tidy"
    $pcTidyPkgDst = Join-Path $stageDir "apps\pc-tidy\pc_tidy"
    Get-ChildItem $pcTidyPkgSrc -Recurse -File | Where-Object {
        $_.FullName -notmatch '\\__pycache__\\' -and $_.Extension -ne '.pyc'
    } | ForEach-Object {
        $rel = $_.FullName.Substring($pcTidyPkgSrc.Length).TrimStart('\')
        $dest = Join-Path $pcTidyPkgDst $rel
        $destParent = Split-Path -Parent $dest
        if (-not (Test-Path $destParent)) { New-Item -ItemType Directory -Force -Path $destParent | Out-Null }
        Copy-Item $_.FullName $dest
    }

    # Icons inside payload for installed shortcuts
    Copy-Item $installerIco (Join-Path $stageDir "icons\installer.ico")
    $rustCmdAdminIco = Join-Path $rustCmdDir "assets\rust-cmd-admin.ico"
    $rustPsAdminIco  = Join-Path $rustPsDir "assets\rust-ps-admin.ico"
    if (Test-Path $rustCmdAdminIco) { Copy-Item $rustCmdAdminIco (Join-Path $stageDir "icons\rust-cmd-admin.ico") }
    if (Test-Path $rustPsAdminIco)  { Copy-Item $rustPsAdminIco  (Join-Path $stageDir "icons\rust-ps-admin.ico") }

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
    $fx = "C:\Windows\Microsoft.NET\Framework64\v4.0.30319"
    $csc = Join-Path $fx "csc.exe"
    if (-not (Test-Path $csc)) { throw "C# compiler not found: $csc" }

    $rustCmdIco    = Join-Path $rustCmdDir "assets\rust-cmd.ico"
    $rustPsIco     = Join-Path $rustPsDir "assets\rust-ps.ico"
    $fastlaunchIco = Join-Path $fastlaunchDir "assets\fastlaunch.ico"
    $pcTidyIco     = Join-Path $pcTidyDir "launcher\pc_tidy.ico"
    $sourcesJson   = Join-Path $scriptDir "sources.json"
    $outExe        = Join-Path $distDir "WinTools-4in1-Setup.exe"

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
        "/res:$rustPsIco,rust-ps.ico",
        "/res:$fastlaunchIco,fastlaunch.ico",
        "/res:$pcTidyIco,pc_tidy.ico",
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
