# Je reproduis les signaux du parent sur le seul paquet du banc d'essai.
# Le programme enfant conserve son parcours d'ouverture normal dans un profil neuf.
param(
    [Parameter(Mandatory=$true)]
    [ValidatePattern('^installer-[0-9a-f]{24}$')][string]$Pilote
)
$ErrorActionPreference='Stop'
$root=Split-Path -Parent $PSScriptRoot
$diag=Join-Path $root 'target\diagnostics'
$bench=Join-Path $diag $Pilote
$names=ConvertFrom-StringData -StringData (Get-Content -Raw -Encoding UTF8 -LiteralPath (Join-Path $root 'tools\edition.txt'))
$receipt=Get-Content -Encoding UTF8 -Raw -LiteralPath (Join-Path $bench 'resultat.json') | ConvertFrom-Json
if (!$receipt.ok) { throw 'Installation pilote incomplète.' }
$files=@(Get-ChildItem -LiteralPath $bench -Recurse -File | Where-Object { $_.Name -ceq $names.APPLICATION -and $_.Directory.Name -ceq 'application' })
if ($files.Count -ne 1) { throw 'Il faut une seule application dans ce banc.' }
$exe=$files[0].FullName
$dir=$files[0].Directory.FullName
$candidate=Join-Path (Join-Path $root 'target\candidat') $names.APPLICATION
if ((Get-FileHash -LiteralPath $exe).Hash -ne (Get-FileHash -LiteralPath $candidate).Hash) { throw 'Candidat différent.' }
$profile=Get-Content -Encoding UTF8 -Raw -LiteralPath (Join-Path $dir 'qualification.json') | ConvertFrom-Json
if ($profile.model -ne 'small' -or $profile.edition -ne $names.EDITION -or !(Test-Path -LiteralPath (Join-Path $dir 'modele-local.txt'))) { throw 'Banc réservé au 9B emprunté.' }
if (Get-Process -Name 'llama-server' -ErrorAction SilentlyContinue) { throw 'Moteur déjà occupé.' }
$id=[Guid]::NewGuid().ToString('N').Substring(0,24)
$new=$false
$guard=[System.Threading.Mutex]::new($false,'Local\DonjDev-IssouAI-session',[ref]$new)
$oldData=$env:LOCALAPPDATA
$oldModels=$env:ISSOU_MODELS
try {
    if (!$new) { throw 'Session Issou.AI déjà ouverte. Aucun lancement.' }
    $ready=[System.Threading.EventWaitHandle]::new($false,'ManualReset',"Local\DonjDev-IssouAI-$id-pret",[ref]$new)
    if (!$new) { throw 'Signal prêt déjà utilisé.' }
    $failed=[System.Threading.EventWaitHandle]::new($false,'ManualReset',"Local\DonjDev-IssouAI-$id-erreur",[ref]$new)
    if (!$new) { throw 'Signal erreur déjà utilisé.' }
    $env:LOCALAPPDATA=Join-Path $diag "ouverture-$id"
    [void][IO.Directory]::CreateDirectory($env:LOCALAPPDATA)
    $env:ISSOU_MODELS=$null
    $watch=[Diagnostics.Stopwatch]::StartNew()
    $app=Start-Process -FilePath $exe -WorkingDirectory $dir -WindowStyle Hidden -ArgumentList '--depuis-installateur',$id -PassThru
    do {
        if ($app.HasExited -or $failed.WaitOne(0)) { throw 'Arrêt avant confirmation.' }
        if ($watch.Elapsed.TotalSeconds -ge 300) { throw 'Délai de lancement dépassé.' }
    } until ($ready.WaitOne(120))
    if ($app.HasExited -or $failed.WaitOne(0)) { throw 'Signaux incohérents.' }
    $database=Join-Path $env:LOCALAPPDATA 'IssouAI\issou.sqlite3'
    if (!(Test-Path -LiteralPath $database)) { throw 'Profil isolé absent.' }
    $result=[ordered]@{pilote=$Pilote; edition=$profile.edition; modele=$profile.model; contexte=$profile.context; pret_ms=$watch.ElapsedMilliseconds; application_sha256=(Get-FileHash -LiteralPath $exe).Hash}
    $app.Refresh()
    if (!$app.CloseMainWindow() -or !$app.WaitForExit(15000) -or $app.ExitCode -ne 0) { throw 'Fermeture de la fenêtre non confirmée.' }
    $result | ConvertTo-Json | Set-Content -Encoding utf8 -LiteralPath (Join-Path $env:LOCALAPPDATA 'relais.json')
    $result | ConvertTo-Json
} finally {
    if ($app -and !$app.HasExited) { $app.Kill(); [void]$app.WaitForExit(5000) }
    if ($app) { $app.Dispose() }
    $env:LOCALAPPDATA=$oldData
    $env:ISSOU_MODELS=$oldModels
    if ($ready) { $ready.Dispose() }
    if ($failed) { $failed.Dispose() }
    $guard.Dispose()
}
