# Windows equivalent of the Makefile: builds the Rust crate as a static
# library, repacks it for the Arduino linker script, then PlatformIO compiles
# the Arduino core and links everything (see platformio.ini).
#
# Usage: .\build.ps1 [build|upload|monitor|test|legacy|legacy-upload|clean] [-DisplaysOnDuringSleep] [-U8g2Fonts]
#
# Build options (features in Cargo.toml):
#   -DisplaysOnDuringSleep  keep the OLEDs lit through deep sleep
#   -U8g2Fonts              use the original firmware's U8g2 fonts
#
# The simulator benchmark (make bench) needs a POSIX shell, git and a C++
# compiler for the original firmware; on Windows run it from WSL or Git Bash.

param(
    [ValidateSet("build", "upload", "monitor", "test", "legacy", "legacy-upload", "clean")]
    [string]$Task = "build",

    [switch]$DisplaysOnDuringSleep,

    [switch]$U8g2Fonts
)

$ErrorActionPreference = "Stop"
Set-Location $PSScriptRoot

$Target = "xtensa-esp8266-none-elf"
$RustLib = Join-Path $PSScriptRoot "target/$Target/release/libenvmonitor.a"
$FlashDir = Join-Path $PSScriptRoot "target/flash"
$PioSrc = Join-Path $PSScriptRoot "target/pio"
$XtensaBin = Join-Path $HOME ".platformio/packages/toolchain-xtensa/bin"
$ExeSuffix = if ($IsWindows -or $env:OS -eq "Windows_NT") { ".exe" } else { "" }
$XtensaAr = Join-Path $XtensaBin "xtensa-lx106-elf-ar$ExeSuffix"
$FeatureList = @()
if ($DisplaysOnDuringSleep) { $FeatureList += "displays-on-during-sleep" }
if ($U8g2Fonts) { $FeatureList += "u8g2-fonts" }
$Features = if ($FeatureList) { @("--features", ($FeatureList -join ",")) } else { @() }

function Invoke-Checked([string]$Exe, [string[]]$Arguments) {
    & $Exe @Arguments
    if ($LASTEXITCODE -ne 0) {
        throw "$Exe $Arguments failed with exit code $LASTEXITCODE"
    }
}

function Build-Rust {
    # The ESP8266 GCC toolchain (for ar) comes with the PlatformIO platform.
    if (-not (Test-Path $XtensaAr)) {
        Invoke-Checked pio @("pkg", "install")
    }

    # The ESP8266 has no prebuilt Rust target, so core is built from source
    # for the custom target spec (build-std).
    Invoke-Checked cargo (@("build", "--release", "--lib") + $Features + @("-Z", "build-std=core", "-Z", "json-target-spec", "--target", "$Target.json"))

    # The Arduino linker script places code in flash (irom0) only for *.c.o,
    # *.cpp.o and a few named libraries; everything else goes to the 32 KB
    # IRAM. Renaming the Rust objects to *.c.o puts their code in flash.
    Remove-Item -Recurse -Force $FlashDir -ErrorAction SilentlyContinue
    $objects = New-Item -ItemType Directory -Force (Join-Path $FlashDir "objects")
    Push-Location $objects
    try {
        Invoke-Checked $XtensaAr @("x", $RustLib)
        foreach ($obj in @(Get-ChildItem -Filter *.o)) {
            Rename-Item $obj.FullName ($obj.BaseName + ".c.o")
        }
        $members = @(Get-ChildItem -Filter *.c.o | ForEach-Object Name)
        Invoke-Checked $XtensaAr (@("rcs", "../libenvmonitor_flash.a") + $members)
    }
    finally {
        Pop-Location
    }

    # PlatformIO won't run without a source file of its own, so it gets a
    # placeholder assembly file with nothing in it (src_dir in platformio.ini).
    New-Item -ItemType Directory -Force $PioSrc | Out-Null
    Set-Content -Path (Join-Path $PioSrc "placeholder.S") `
        -Value "/* Empty: the firmware is the Rust library linked by platformio.ini. */"
}

switch ($Task) {
    "build" { Build-Rust; Invoke-Checked pio @("run") }
    "upload" { Build-Rust; Invoke-Checked pio @("run", "-t", "upload") }
    "monitor" { Invoke-Checked pio @("device", "monitor") }
    "test" { Invoke-Checked cargo (@("+stable", "test") + $Features) }
    # The original C++ firmware in legacy/, a PlatformIO project of its own.
    "legacy" { Invoke-Checked pio @("run", "-d", "legacy") }
    "legacy-upload" { Invoke-Checked pio @("run", "-d", "legacy", "-t", "upload") }
    "clean" { Invoke-Checked cargo @("clean"); Invoke-Checked pio @("run", "-t", "clean") }
}
