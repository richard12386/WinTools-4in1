$ErrorActionPreference = "Stop"
$scriptDir = Split-Path -Parent $MyInvocation.MyCommand.Path
Push-Location $scriptDir
try {
    $iconScript = Join-Path $scriptDir "launcher\make_icon.py"
    $iconFile = Join-Path $scriptDir "launcher\pc_tidy.ico"
    $csFile = Join-Path $scriptDir "launcher\PCTidyLauncher.cs"
    $outExe = Join-Path $scriptDir "PC-Tidy.exe"
    $csc = "C:\Windows\Microsoft.NET\Framework64\v4.0.30319\csc.exe"

    if (-not (Test-Path $csc)) {
        throw "Не найден компилятор C#: $csc"
    }

    if (-not (Test-Path $iconFile)) {
        Write-Host "1/2 Генерация иконки..."
        python $iconScript
        if ($LASTEXITCODE -ne 0) {
            throw "Ошибка генерации иконки (exit $LASTEXITCODE)"
        }
    } else {
        Write-Host "1/2 Используется существующая иконка: $iconFile"
    }

    Write-Host "2/2 Сборка PC-Tidy.exe..."
    & $csc /nologo /target:winexe /optimize+ /platform:x64 `
        "/win32icon:$iconFile" `
        /r:System.Windows.Forms.dll `
        /r:System.Drawing.dll `
        "/out:$outExe" `
        $csFile
    if ($LASTEXITCODE -ne 0) {
        throw "Ошибка компиляции PC-Tidy.exe (exit $LASTEXITCODE)"
    }

    $size = (Get-Item $outExe).Length
    Write-Host "Готово: $outExe ($size байт)"
} finally {
    Pop-Location
}
