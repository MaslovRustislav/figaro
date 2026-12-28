# Build the per-user x64 installer with Rust and Inno Setup 6.
$ErrorActionPreference = 'Stop'
$app = (Resolve-Path (Join-Path $PSScriptRoot '..\..\app')).Path
Push-Location $app
$previousVersion = $env:FIGARO_VERSION
try {
    $metadata = (cargo metadata --format-version 1 --no-deps | ConvertFrom-Json)
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
    $version = ($metadata.packages | Where-Object name -eq 'figaro').version
    $env:FIGARO_VERSION = $version
    $target = 'x86_64-pc-windows-msvc'
    $build = Join-Path $metadata.target_directory 'release'
    # On native x64 use the same build cache as scripts/dev.ps1.
    if ((rustc -vV) -contains "host: $target") {
        cargo build --release --locked --features local-whisper
    } else {
        cargo build --release --locked --features local-whisper --target $target
        $build = Join-Path $metadata.target_directory "$target\release"
    }
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
    # what turns speech into text without a download; the release workflow may have made it already
    if (!(Test-Path (Join-Path $build 'figaro-hear.exe')) -or !(Test-Path (Join-Path $build 'hearing\silero-vad.onnx'))) {
        $hearing = Join-Path $app '..\hearing'
        cargo build --release --locked --target $target --target-dir (Join-Path $hearing 'target') --manifest-path (Join-Path $hearing 'Cargo.toml')
        if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
        Copy-Item (Join-Path $hearing "target\$target\release\figaro-hear.exe") $build
        $bash = @("$env:ProgramFiles\Git\bin\bash.exe", (Get-Command bash.exe -ErrorAction SilentlyContinue).Source) | Where-Object { $_ -and (Test-Path -LiteralPath $_) } | Select-Object -First 1
        if (!$bash) { throw 'Install Git for Windows: its bash runs hearing/models.sh.' }
        & $bash (Join-Path $hearing 'models.sh').Replace('\', '/') (Join-Path $build 'hearing').Replace('\', '/')
        if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
        Copy-Item (Join-Path $hearing 'LICENSE'), (Join-Path $hearing 'README.md') (Join-Path $build 'hearing')
    }
    rustc --edition 2021 --target $target -C target-feature=+crt-static -O (Join-Path $PSScriptRoot 'desktop.rs') -o (Join-Path $build 'Figaro Desktop.exe')
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
    # Figaro's face for the shortcuts and the installer: an .ico that holds one PNG
    $png = Join-Path $build 'icon.png'
    & (Join-Path $build 'figaro.exe') --make-icon $png | Out-Null
    if (!(Test-Path -LiteralPath $png)) { throw 'The icon was not made.' }
    Add-Type -AssemblyName System.Drawing
    $large = [Drawing.Image]::FromFile($png)
    $small = New-Object Drawing.Bitmap $large, 256, 256
    $data = New-Object IO.MemoryStream
    $small.Save($data, [Drawing.Imaging.ImageFormat]::Png)
    $large.Dispose(); $small.Dispose()
    # one image, 256 by 256 (written as 0), 32 bits a pixel, its size and where it begins
    [byte[]]$head = 0, 0, 1, 0, 1, 0, 0, 0, 0, 0, 1, 0, 32, 0
    $head += [BitConverter]::GetBytes([uint32]$data.Length) + [BitConverter]::GetBytes([uint32]22)
    [IO.File]::WriteAllBytes((Join-Path $build 'figaro.ico'), [byte[]]($head + $data.ToArray()))
    $iscc = (Get-Command ISCC.exe -ErrorAction SilentlyContinue).Source
    if (!$iscc) {
        $iscc = @($env:LOCALAPPDATA + '\Programs\Inno Setup 6\ISCC.exe'
                  ${env:ProgramFiles(x86)} + '\Inno Setup 6\ISCC.exe') | Where-Object { Test-Path -LiteralPath $_ } | Select-Object -First 1
    }
    if (!$iscc) { throw 'Install Inno Setup 6 or add ISCC.exe to PATH.' }
    $dist = New-Item -Force -ItemType Directory (Join-Path $app 'dist')
    & $iscc /Qp "/O$($dist.FullName)" "/DVersion=$version" "/DBuildDir=$build" (Join-Path $PSScriptRoot 'figaro.iss')
    exit $LASTEXITCODE
} finally {
    $env:FIGARO_VERSION = $previousVersion
    Pop-Location
}
