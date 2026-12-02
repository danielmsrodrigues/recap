# Instala o Recap, abre-o, transcreve uma aula pequena com ele, instala por cima como faz uma atualização e desinstala.
# Só no Actions: mexe nas pastas a sério do utilizador (%USERPROFILE%\Aulas e as do Recap).
#
# A aula entra pelo caminho de sempre: fica na fila como se o Recap se tivesse fechado a meio, e ele retoma-a ao abrir.
param(
  [Parameter(Mandatory)][string]$Instalador,
  [Parameter(Mandatory)][string]$Modelo,
  [Parameter(Mandatory)][string]$Audio,
  [string]$Imagem = 'janela.png'
)
$ErrorActionPreference = 'Stop'
if ($env:GITHUB_ACTIONS -ne 'true') { throw 'Este teste só corre no GitHub Actions.' }

$app = Join-Path $env:LOCALAPPDATA 'Recap'
$definicoes = Join-Path $env:APPDATA 'Recap'
$aulas = Join-Path $env:USERPROFILE 'Aulas'
$exe = Join-Path $app 'recap.exe'
foreach ($p in $app, $definicoes, $aulas) { if (Test-Path $p) { throw "Já existe $p." } }

function Esperar([string]$porQue, [int]$segundos, [scriptblock]$condicao) {
  $fim = (Get-Date).AddSeconds($segundos)
  while (-not (& $condicao)) {
    if ((Get-Date) -gt $fim) { throw "Ao fim de $segundos s ainda não: $porQue." }
    Start-Sleep -Milliseconds 500
  }
  Write-Host "OK: $porQue"
}

# Sem o -Wait do Start-Process, que também esperava pelo Recap que o instalador abre.
function Correr([string]$programa, [string[]]$argumentos) {
  $p = Start-Process -FilePath $programa -ArgumentList $argumentos -PassThru
  $null = $p.Handle
  if (-not $p.WaitForExit(180000)) { throw "$programa não acabou em 3 minutos." }
  if ($p.ExitCode -ne 0) { throw "$programa acabou com o código $($p.ExitCode)." }
}

function Janela { Get-Process -Name recap -ErrorAction SilentlyContinue | Where-Object { $_.MainWindowHandle -ne 0 -and $_.MainWindowTitle -eq 'Recap' } }

function Fechar {
  $null = (Janela).CloseMainWindow()
  Esperar 'o Recap fechou-se pela janela' 30 { -not (Get-Process -Name recap, recap-motor-cpu, recap-motor-vulkan -ErrorAction SilentlyContinue) }
}

function Retrato([string[]]$pastas) {
  $ficheiros = Get-ChildItem -Path $pastas -Recurse -File -Force
  if (-not $ficheiros) { throw "Não há ficheiros em $pastas." }
  ($ficheiros | Sort-Object FullName | ForEach-Object { "$((Get-FileHash $_.FullName).Hash) $($_.FullName)" }) -join "`n"
}

Write-Host '== Instalar em silêncio'
Correr $Instalador @('/S')
foreach ($f in 'recap.exe', 'recap-motor-cpu.exe', 'uninstall.exe') { if (-not (Test-Path (Join-Path $app $f))) { throw "Falta $f em $app." } }

Write-Host '== Deixar uma aula na fila'
$aula = Join-Path $aulas 'Discursos\2026-12-02_Discurso'
New-Item -ItemType Directory -Force $aula, $definicoes, "$app\modelos" | Out-Null
$som = Join-Path $env:USERPROFILE 'discurso ção.wav'
Copy-Item $Audio $som
Copy-Item $Modelo "$app\modelos\"
$dados = Join-Path $PSScriptRoot '..\tests\dados\instalado'
$sitios = @{ 'cadeira.json' = "$aulas\Discursos"; 'aula.json' = $aula; 'fila.json' = $app; 'definicoes.json' = $definicoes }
foreach ($f in $sitios.Keys) {
  $texto = (Get-Content -Raw -Encoding utf8 (Join-Path $dados $f)).Replace('{AULA}', $aula.Replace('\', '\\')).Replace('{AUDIO}', $som.Replace('\', '\\'))
  Set-Content -Encoding utf8 -NoNewline -Path (Join-Path $sitios[$f] $f) -Value $texto
}

Write-Host '== Abrir'
Start-Process -FilePath $exe
Start-Sleep -Seconds 10
if (-not (Janela)) { throw 'Ao fim de 10 s não há nenhuma janela do Recap.' }
Write-Host 'OK: a janela existe ao fim de 10 s'
try {
  # Só para se ver como ficou: não falhar por isto.
  Add-Type -AssemblyName System.Windows.Forms, System.Drawing
  $ecra = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
  $b = [System.Drawing.Bitmap]::new($ecra.Width, $ecra.Height)
  [System.Drawing.Graphics]::FromImage($b).CopyFromScreen($ecra.Location, [System.Drawing.Point]::Empty, $ecra.Size)
  $b.Save((Join-Path $PWD $Imagem))
} catch { Write-Host "::warning::Sem imagem do ecrã: $_" }

Write-Host '== Transcrever'
Esperar 'a aula ficou transcrita' 300 { Test-Path "$aula\transcricao.json" }
if ((Get-Content -Raw -Encoding utf8 "$aula\transcricao.json") -notmatch 'country') { throw 'A transcrição não tem a palavra "country".' }
Esperar 'a fila ficou vazia' 30 { (Get-Content -Raw "$app\fila.json") -match '"jobs": \[\]' }
Fechar

Write-Host '== Instalar por cima, com os argumentos do updater'
$antes = Retrato @($aulas)
Correr $Instalador @('/P', '/UPDATE', '/R', '/ARGS')
Esperar 'o Recap voltou a abrir sozinho' 60 { Janela }
Start-Sleep -Seconds 5
Fechar
if ((Retrato @($aulas)) -ne $antes) { throw 'Instalar por cima mudou as aulas.' }

Write-Host '== Desinstalar'
$deles = @($aulas, $definicoes, "$app\modelos", "$app\fila.json")
$antes = Retrato $deles
# O desinstalador passa o trabalho a uma cópia dele e acaba logo.
Correr (Join-Path $app 'uninstall.exe') @('/S')
Esperar 'o programa saiu' 60 { -not (Test-Path $exe) -and -not (Test-Path "$app\uninstall.exe") -and -not (Test-Path "$app\recap-motor-cpu.exe") }
Start-Sleep -Seconds 3
if ((Retrato $deles) -ne $antes) { throw 'Desinstalar mudou ou apagou aulas, definições ou modelos.' }
Write-Host 'OK: as aulas, as definições, a fila e o modelo ficaram como estavam'
