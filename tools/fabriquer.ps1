# Je compile d'abord le chat, puis j'embarque le paquet vérifié dans l'installateur.
[CmdletBinding()]
param(
    [string]$Moteur,
    [string]$Redist,
    [switch]$HorsLigne,
    [switch]$Candidat
)
$ErrorActionPreference='Stop'
$root=Split-Path -Parent $PSScriptRoot
Push-Location -LiteralPath $root
$before=$env:CARGO_ENCODED_RUSTFLAGS
try{
    # Comme dans l'application, je garde le chemin du moteur sur le poste de développement.
    if(!$Moteur){$Moteur=$env:ISSOU_MODELS}
    $profil=Join-Path $root 'resources\developpement.txt'
    if(!$Moteur -and (Test-Path -LiteralPath $profil -PathType Leaf)){
        $relatif=([string](Get-Content -LiteralPath $profil -Raw -Encoding UTF8)).Trim()
        if(!$relatif -or [IO.Path]::IsPathRooted($relatif) -or $relatif -match '(^|[\\/])\.\.([\\/]|$)'){
            throw 'Chemin relatif attendu dans resources/developpement.txt.'
        }
        $Moteur=Join-Path (Split-Path $root -Parent) $relatif
    }
    if(!$Moteur -or !(Test-Path -LiteralPath (Join-Path $Moteur 'moteur') -PathType Container)){
        throw 'Indiquez avec -Moteur ou ISSOU_MODELS le dossier qui contient moteur et licences.'
    }
    if(!$Redist){
        $dirs=Get-ChildItem 'C:\Program Files*\Microsoft Visual Studio\2022\*\VC\Redist\MSVC\*\x64\Microsoft.VC143.CRT' -Directory
        $expected=((Get-Content 'resources/vc143.sha256' -First 1) -split ' ')[0]
        $Redist=($dirs|Where-Object {(Get-FileHash -LiteralPath (Join-Path $_.FullName 'msvcp140.dll')).Hash -eq $expected}|Select-Object -First 1).FullName
    }
    if(!$Redist){throw 'Dossier des bibliothèques redistribuables VC143 manquant.'}
    $py=[IO.Path]::GetFullPath((Join-Path $root 'target\python-3.14.11-amd64.zip'))
    if(!(Test-Path -LiteralPath $py)){
        if($HorsLigne){throw 'Archive Python privée absente.'}
        [void][IO.Directory]::CreateDirectory((Split-Path $py -Parent))
        curl.exe --max-filesize 60000000 --max-time 180 --proto '=https' --fail --silent --show-error --output "$py.part" "https://www.python.org/ftp/python/3.14.11/python-3.14.11-amd64.zip"
        if($LASTEXITCODE -ne 0 -or (Get-FileHash -LiteralPath "$py.part").Hash -ne '3cc72b5a42e613a1927f9fcf8c595760164fb488ec86db37bda4d6c6f0e75d6e'){throw 'Contrôle Python en échec.'}
        Move-Item -LiteralPath "$py.part" -Destination $py
    }
    $env:CARGO_ENCODED_RUSTFLAGS=((-join @('--remap-path-prefix=',[IO.Path]::GetFullPath($HOME),'=~/')),'-Ctarget-feature=+crt-static' -join [char]31)
    # Je sérialise la compilation de livraison pour limiter la mémoire et éviter les liens avant la fin des bibliothèques.
    $arguments=@('build','--release','--locked','-j','1')
    if($HorsLigne){$arguments+='--offline'}
    cargo @arguments --bin IssouAI
    if($LASTEXITCODE){throw 'Compilation du chat en échec.'}
    # Une compilation, même sans option, ne publie jamais un couple de binaires non testé.
    $destination='target\candidat'
    $noms=ConvertFrom-StringData -StringData (Get-Content -Raw -Encoding UTF8 -LiteralPath 'tools\edition.txt')
    py -3 -B tools/paquet.py "$Moteur" "$Redist" --candidat
    if($LASTEXITCODE){throw 'Inventaire du paquet en échec.'}
    $env:ISSOU_PACKAGE=(Resolve-Path -LiteralPath 'target\issou-package.zip').Path
    $env:ISSOU_PACKAGE_SHA256=(Get-FileHash -LiteralPath $env:ISSOU_PACKAGE).Hash.ToLowerInvariant()
    cargo @arguments --features bundle --bin IssouInstaller
    if($LASTEXITCODE){throw 'Compilation de l''installateur en échec.'}
    $sorties=[ordered]@{'IssouAI.exe'=$noms.APPLICATION; 'IssouInstaller.exe'=$noms.INSTALLATEUR}
    foreach($name in $sorties.Keys){
        Copy-Item -LiteralPath (Join-Path 'target\release' $name) -Destination (Join-Path $destination $sorties[$name]) -Force
    }
    Copy-Item -LiteralPath 'resources\Composants.txt' -Destination (Join-Path $destination 'Composants.txt') -Force
    $sums=foreach($name in $noms.APPLICATION,$noms.INSTALLATEUR,'Inventaire.json','Composants.txt'){
        $hash=(Get-FileHash -LiteralPath (Join-Path $destination $name)).Hash.ToLowerInvariant()
        "$hash  $name"
    }
    [io.file]::WriteAllLines((Join-Path (Join-Path $root $destination) 'SHA256SUMS.txt'),[string[]]$sums)
    # Seuls les doublons stricts de dist provenant de l’ancienne compilation sont écartés.
    foreach($name in $sorties.Keys){
        $ancien=Join-Path $destination $name
        $livre=Join-Path 'dist' $name
        if(Test-Path -LiteralPath $ancien){
            if(!(Test-Path -LiteralPath $livre) -or (Get-FileHash -LiteralPath $ancien).Hash -ne (Get-FileHash -LiteralPath $livre).Hash){
                throw "Ancien candidat distinct à conserver : $ancien"
            }
            Remove-Item -LiteralPath $ancien -ErrorAction Stop
        }
    }
    py -3 -B tools/verifier_livraison.py --candidat
    if($LASTEXITCODE){throw 'Le paquet candidat est incomplet ou non conforme.'}
    Get-ChildItem -LiteralPath $destination|Select-Object Name,Length
} finally {
    $env:CARGO_ENCODED_RUSTFLAGS=$before
    $env:ISSOU_PACKAGE=$null
    $env:ISSOU_PACKAGE_SHA256=$null
    Pop-Location
}
