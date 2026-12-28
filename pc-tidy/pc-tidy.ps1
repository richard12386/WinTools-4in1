$scriptDir = Split-Path -Parent $MyInvocation.MyCommand.Path
if ($env:PYTHONPATH) {
    $env:PYTHONPATH = "$scriptDir;$env:PYTHONPATH"
} else {
    $env:PYTHONPATH = $scriptDir
}
python -m pc_tidy @args
exit $LASTEXITCODE
