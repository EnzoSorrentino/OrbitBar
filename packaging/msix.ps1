# Executar no PowerShell após cargo build --release para Windows x64.
param(
    [switch]$ApenasPreparar,
    [string]$Publicador = "CN=OrbitBar",
    [string]$MakeAppx = "MakeAppx.exe"
)
$ErrorActionPreference = "Stop"
$raiz = Split-Path -Parent $PSScriptRoot
$exe = Join-Path $raiz "target/release/orbitbar.exe"
if (!(Test-Path -LiteralPath $exe)) { throw "Execute cargo build --release antes de empacotar." }
$leitor = [IO.BinaryReader]::new([IO.File]::OpenRead($exe))
try {
    $leitor.BaseStream.Position = 60
    $leitor.BaseStream.Position = 4 + $leitor.ReadUInt32()
    if ($leitor.ReadUInt16() -ne 0x8664) { throw "O manifesto requer orbitbar.exe para Windows x64." }
} finally { $leitor.Dispose() }

# Um diretório novo a cada execução evita incluir arquivos pessoais, INI ou artefatos antigos.
$saida = Join-Path $raiz ("target/msix-" + [guid]::NewGuid().ToString("N"))
$pasta = Join-Path $saida "pacote"
$assets = Join-Path $pasta "Assets"
New-Item -Path $assets -ItemType Directory -Force | Out-Null
Copy-Item -LiteralPath $exe -Destination $pasta
$manifesto = [xml][IO.File]::ReadAllText((Join-Path $PSScriptRoot "AppxManifest.xml"))
$manifesto.Package.Identity.Publisher = $Publicador
$manifesto.Save((Join-Path $pasta "AppxManifest.xml"))

Add-Type -AssemblyName System.Drawing
foreach ($item in @{"Square44" = 44; "Square150" = 150; "StoreLogo" = 50}.GetEnumerator()) {
    $n = $item.Value
    $bmp = [Drawing.Bitmap]::new($n, $n)
    $g = [Drawing.Graphics]::FromImage($bmp)
    $anel = [Drawing.Pen]::new([Drawing.Color]::FromArgb(113, 233, 203), ($n * 0.065))
    try {
        $g.SmoothingMode = [Drawing.Drawing2D.SmoothingMode]::AntiAlias
        $g.FillEllipse([Drawing.Brushes]::Black, 0, 0, $n, $n)
        $g.DrawEllipse($anel, [single]($n * 0.2), [single]($n * 0.2), [single]($n * 0.6), [single]($n * 0.6))
        $g.FillEllipse([Drawing.Brushes]::White, [single]($n * 0.62), [single]($n * 0.20), [single]($n * 0.18), [single]($n * 0.18))
        $bmp.Save((Join-Path $assets ($item.Key + ".png")), [Drawing.Imaging.ImageFormat]::Png)
    } finally { $anel.Dispose(); $g.Dispose(); $bmp.Dispose() }
}
if ($ApenasPreparar) { Write-Output $pasta; return }
$arquivo = Join-Path $saida "OrbitBar.msix"
& $MakeAppx pack /d $pasta /p $arquivo
if ($LASTEXITCODE -ne 0) { throw "O Windows SDK não conseguiu criar o pacote." }
Write-Output $arquivo
