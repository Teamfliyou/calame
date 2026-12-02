# Lit les carnets OneNote ouverts dans OneNote (version de bureau) et exporte chaque page en PDF.
# Lancé par Calame (onenote_import.rs) ; la sortie est lue ligne par ligne, champs séparés par
# des tabulations :
#   T  total                       nombre de pages trouvées
#   C  profondeur  nom             carnet (0), groupe de sections ou section (1 et plus)
#   P  profondeur  id  nom  pdf    page exportée dans le fichier pdf
#   S  profondeur  nom             page déjà importée, ignorée
#   F  profondeur  nom  message    page dont l'export a échoué
#   E  code                        erreur qui arrête tout (onenote-missing, onenote-hierarchy)
#   D                              terminé
# Rien n'est modifié dans OneNote : le script ne fait que lire et publier vers le dossier -Out.
param(
    [Parameter(Mandatory = $true)][string]$Out,
    [string]$Known = '',
    [int]$Limit = 0
)
$ErrorActionPreference = 'Stop'
[Console]::OutputEncoding = New-Object System.Text.UTF8Encoding($false)

function Clean([string]$s) { ($s -replace '[\t\r\n]+', ' ').Trim() }
function Emit([string[]]$fields) { [Console]::Out.WriteLine(($fields -join "`t")); [Console]::Out.Flush() }

try {
    $one = New-Object -ComObject OneNote.Application
} catch {
    Emit 'E', 'onenote-missing'
    exit 2
}

$knownIds = @{}
if ($Known -and (Test-Path $Known)) {
    foreach ($line in [IO.File]::ReadAllLines($Known)) { if ($line) { $knownIds[$line] = $true } }
}

$raw = ''
try {
    # 4 = hsPages : tous les carnets, avec leurs sections et leurs pages.
    $one.GetHierarchy('', 4, [ref]$raw)
} catch {
    Emit 'E', 'onenote-hierarchy'
    exit 3
}
$xml = New-Object System.Xml.XmlDocument
$xml.LoadXml($raw)

function CountPages($node) {
    $n = 0
    foreach ($c in $node.ChildNodes) {
        if ($c.LocalName -eq 'Page') { $n++ }
        elseif ($c.LocalName -in 'Notebook', 'SectionGroup', 'Section', 'UnfiledNotes') {
            if ($c.isRecycleBin -ne 'true') { $n += CountPages $c }
        }
    }
    $n
}

New-Item -ItemType Directory -Force -Path $Out | Out-Null
$script:seq = 0
$script:done = 0

function Walk($node, [int]$depth) {
    foreach ($c in $node.ChildNodes) {
        switch ($c.LocalName) {
            { $_ -in 'Notebook', 'SectionGroup', 'Section' } {
                if ($c.isRecycleBin -eq 'true') { continue }
                Emit 'C', $depth, (Clean $c.name)
                Walk $c ($depth + 1)
            }
            'UnfiledNotes' {
                Emit 'C', $depth, 'Notes rapides'
                Walk $c ($depth + 1)
            }
            'Page' {
                $name = Clean $c.name
                if (-not $name) { $name = 'Sans titre' }
                if ($knownIds.ContainsKey($c.ID)) { Emit 'S', $depth, $name; continue }
                if ($Limit -gt 0 -and $script:done -ge $Limit) { continue }
                $script:done++
                $script:seq++
                $pdf = Join-Path $Out ('{0:D5}.pdf' -f $script:seq)
                try {
                    $one.Publish($c.ID, $pdf, 3, '')
                    if (Test-Path $pdf) { Emit 'P', $depth, $c.ID, $name, $pdf }
                    else { Emit 'F', $depth, $name, 'aucun fichier produit' }
                } catch {
                    Emit 'F', $depth, $name, (Clean $_.Exception.Message)
                }
            }
        }
    }
}

Emit 'T', (CountPages $xml.DocumentElement)
Walk $xml.DocumentElement 0
Emit 'D'
