# Confere de que DLLs depende um executável do motor do Whisper (dumpbin /dependents):
#  - o de processador NÃO pode ligar a vulkan-1.dll (senão não arrancava em PCs sem driver Vulkan);
#  - nenhum pode ligar ao OpenMP (era mais uma DLL para instalar);
#  - o runtime de C++ do Visual Studio só avisa (com o CRT estático não devia aparecer).
param(
  [Parameter(Mandatory)][string]$Exe,
  [Parameter(Mandatory)][ValidateSet('cpu', 'vulkan')][string]$Variante
)
$ErrorActionPreference = 'Stop'

$vswhere = Join-Path ${env:ProgramFiles(x86)} 'Microsoft Visual Studio\Installer\vswhere.exe'
$vs = & $vswhere -latest -products * -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath
if (-not $vs) { throw 'Não encontrei o Visual Studio (vswhere).' }
$dumpbin = Get-ChildItem -Path (Join-Path $vs 'VC\Tools\MSVC') -Recurse -Filter dumpbin.exe -ErrorAction SilentlyContinue |
  Where-Object { $_.FullName -like '*Hostx64*x64*' } | Select-Object -First 1
if (-not $dumpbin) { throw 'Não encontrei o dumpbin.exe.' }

$saida = & $dumpbin.FullName /nologo /dependents $Exe
if ($LASTEXITCODE -ne 0) { throw "O dumpbin falhou (código $LASTEXITCODE)." }
$deps = @($saida | Where-Object { $_ -match '^\s+\S+\.dll\s*$' } | ForEach-Object { $_.Trim().ToLower() })

Write-Host "Dependências de $(Split-Path $Exe -Leaf):"
$deps | ForEach-Object { Write-Host "  $_" }

$falhas = @()
if ($Variante -eq 'cpu' -and ($deps -contains 'vulkan-1.dll')) {
  $falhas += 'o motor de processador liga a vulkan-1.dll'
}
if ($Variante -eq 'vulkan' -and -not ($deps -contains 'vulkan-1.dll')) {
  $falhas += 'o motor Vulkan não liga a vulkan-1.dll: foi compilado sem Vulkan?'
}
$omp = @($deps | Where-Object { $_ -match '^(vcomp|libomp|libgomp)' })
if ($omp.Count -gt 0) { $falhas += "liga a uma DLL do OpenMP: $($omp -join ', ')" }

$crt = @($deps | Where-Object { $_ -match '^(vcruntime|msvcp|concrt|api-ms-win-crt)' })
if ($crt.Count -gt 0) {
  Write-Host "::warning::O motor $Variante depende do runtime do Visual Studio ($($crt -join ', ')): o CRT não ficou estático."
}

if ($falhas.Count -gt 0) {
  $falhas | ForEach-Object { Write-Host "::error::$_" }
  exit 1
}
Write-Host "Dependências do motor ${Variante}: bem."
