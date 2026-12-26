param(
    [ValidateSet("x64", "x86", "all")]
    [string]$Arch = "all",
    [string]$SignPfxPath = "",
    [string]$SignPfxPassword = ""
)

$ErrorActionPreference = "Stop"
$Version = (Get-Content -Path "VERSION" -Raw).Trim()
New-Item -ItemType Directory -Force -Path "dist" | Out-Null

function Build-Arch {
    param([string]$Target, [string]$ArchLabel)

    Write-Host "Building Sparrow Browser v$Version for $Target ($ArchLabel)..."
    rustup target add $Target | Out-Null
    cargo build --release --target $Target --bin sparrow-browser

    $ExePath = "target\$Target\release\sparrow-browser.exe"
    if (!(Test-Path $ExePath)) {
        throw "Missing compiled binary at $ExePath"
    }

    # Portable unsigned
    $PortableDir = "dist\portable-$ArchLabel"
    Remove-Item -Recurse -Force -ErrorAction SilentlyContinue $PortableDir
    New-Item -ItemType Directory -Force -Path "$PortableDir\locales" | Out-Null
    Copy-Item $ExePath "$PortableDir\sparrow-browser.exe"
    Copy-Item "locales\*.json" "$PortableDir\locales\"
    New-Item -ItemType File -Force -Path "$PortableDir\portable.flag" | Out-Null

    $PortableZip = "dist\SparrowBrowser-Portable-$ArchLabel.zip"
    Remove-Item -Force -ErrorAction SilentlyContinue $PortableZip
    Compress-Archive -Path "$PortableDir\*" -DestinationPath $PortableZip

    # Installer unsigned (if Inno Setup is installed)
    $Iscc = Get-Command "iscc.exe" -ErrorAction SilentlyContinue
    if (!$Iscc -and (Test-Path "C:\Program Files (x86)\Inno Setup 6\ISCC.exe")) {
        $Iscc = "C:\Program Files (x86)\Inno Setup 6\ISCC.exe"
    }
    if ($Iscc) {
        & $Iscc "/DAppVersion=$Version" "/DArchLabel=$ArchLabel" "/DTargetTriple=$Target" "scripts\installer.iss"
    }

    # Signed builds
    if ($SignPfxPath -and (Test-Path $SignPfxPath)) {
        $Signtool = Get-ChildItem "C:\Program Files (x86)\Windows Kits\10\bin\*\x64\signtool.exe" -ErrorAction SilentlyContinue | Select-Object -First 1
        if ($Signtool) {
            $SignedDir = "dist\portable-$ArchLabel-signed"
            Remove-Item -Recurse -Force -ErrorAction SilentlyContinue $SignedDir
            Copy-Item -Recurse $PortableDir $SignedDir
            & $Signtool.FullName sign /f $SignPfxPath /p $SignPfxPassword /fd SHA256 /tr http://timestamp.digicert.com /td SHA256 "$SignedDir\sparrow-browser.exe"
            $SignedZip = "dist\SparrowBrowser-Portable-$ArchLabel-signed.zip"
            Remove-Item -Force -ErrorAction SilentlyContinue $SignedZip
            Compress-Archive -Path "$SignedDir\*" -DestinationPath $SignedZip

            $UnsignedSetup = "dist\SparrowBrowser-Setup-$ArchLabel.exe"
            if (Test-Path $UnsignedSetup) {
                $SignedSetup = "dist\SparrowBrowser-Setup-$ArchLabel-signed.exe"
                Copy-Item $UnsignedSetup $SignedSetup
                & $Signtool.FullName sign /f $SignPfxPath /p $SignPfxPassword /fd SHA256 /tr http://timestamp.digicert.com /td SHA256 $SignedSetup
            }
        }
    }
}

if ($Arch -eq "all" -or $Arch -eq "x64") {
    Build-Arch -Target "x86_64-pc-windows-msvc" -ArchLabel "x64"
}
if ($Arch -eq "all" -or $Arch -eq "x86") {
    Build-Arch -Target "i686-pc-windows-msvc" -ArchLabel "x86"
}

Get-FileHash dist\*.zip, dist\*.exe -Algorithm SHA256 -ErrorAction SilentlyContinue | Format-Table -AutoSize
