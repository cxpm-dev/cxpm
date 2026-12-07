# Install cxpm on Windows (PowerShell):
#
#   irm https://cxpm.dev/install.ps1 | iex
#
# Downloads the prebuilt cxpm into %USERPROFILE%\.cxpm\bin and adds that
# folder to your user PATH. Run it again to update.
#
# Settings (environment variables):
#   CXPM_INSTALL    install folder (default %USERPROFILE%\.cxpm)
#   CXPM_DOWNLOAD   where release files are (default: the latest GitHub release)
#   CXPM_NO_MODIFY_PATH=1   don't change the user PATH
$ErrorActionPreference = 'Stop'

$download = if ($env:CXPM_DOWNLOAD) { $env:CXPM_DOWNLOAD } else { 'https://github.com/cxpm-dev/cxpm/releases/latest/download' }
$install = if ($env:CXPM_INSTALL) { $env:CXPM_INSTALL } else { Join-Path $env:USERPROFILE '.cxpm' }
$bin = Join-Path $install 'bin'

$arch = $env:PROCESSOR_ARCHITECTURE
if ($arch -ne 'AMD64') { throw "no prebuilt cxpm for $arch Windows yet; build it from source (see README)" }
$file = 'cxpm-x86_64-pc-windows-msvc.zip'

$tmp = Join-Path ([IO.Path]::GetTempPath()) ([Guid]::NewGuid())
New-Item -ItemType Directory $tmp | Out-Null
try {
    Write-Host "Downloading cxpm for Windows..."
    $zip = Join-Path $tmp $file
    # curl.exe ships with Windows 10+ and, unlike Invoke-WebRequest, reads file:// URLs.
    curl.exe -fsSL "$download/$file" -o $zip
    if ($LASTEXITCODE -ne 0) { throw "could not download $download/$file" }
    # Silent (no -S): on Windows PowerShell 5.1, error output would stop the script.
    curl.exe -fsL "$download/$file.sha256" -o "$zip.sha256"
    if ($LASTEXITCODE -eq 0) {
        $expected = ((Get-Content "$zip.sha256" -Raw) -split '\s+')[0]
        $actual = (Get-FileHash $zip -Algorithm SHA256).Hash
        if ($expected -ne $actual) { throw "checksum mismatch for $file" }
    }
    Expand-Archive $zip -DestinationPath $tmp -Force
    New-Item -ItemType Directory -Force $bin | Out-Null
    Move-Item -Force (Join-Path $tmp 'cxpm.exe') (Join-Path $bin 'cxpm.exe')
} finally {
    Remove-Item -Recurse -Force $tmp
}
$exe = Join-Path $bin 'cxpm.exe'
Write-Host "Installed $(& $exe --version) to $exe"

if ($env:CXPM_NO_MODIFY_PATH -eq '1') {
    Write-Host "Add $bin to your PATH to use cxpm."
} else {
    $userPath = [Environment]::GetEnvironmentVariable('Path', 'User')
    $parts = @($userPath -split ';' | Where-Object { $_ })
    if ($parts -notcontains $bin) {
        [Environment]::SetEnvironmentVariable('Path', (@($bin) + $parts) -join ';', 'User')
        Write-Host "Added $bin to your user PATH"
    }
}

# What cxpm still needs from the system.
$missing = @()
if (-not (Get-Command clang++ -ErrorAction SilentlyContinue)) { $missing += 'LLVM (clang++)' }
foreach ($t in 'git', 'cmake') { if (-not (Get-Command $t -ErrorAction SilentlyContinue)) { $missing += $t } }
if ($missing) {
    Write-Host ""
    Write-Host "cxpm also needs: $($missing -join ', '), and Visual Studio (or its Build Tools)"
    Write-Host "with the 'Desktop development with C++' workload. For example:"
    Write-Host "  winget install LLVM.LLVM Git.Git Kitware.CMake"
}

Write-Host ""
Write-Host "Open a new terminal, then:"
Write-Host "  cxpm init hello; cd hello; cxpm run"
