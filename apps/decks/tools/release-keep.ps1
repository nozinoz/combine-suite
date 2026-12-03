<#
.SYNOPSIS
  HV-120: which GitHub releases of Harvesta are kept and which can go. Dot-sourced by
  release.ps1 (-Prune) and by release-keep.tests.ps1.

.DESCRIPTION
  One release line and one update feed. The keep rule (the user, 22 Nov 2026):
    - the Latest release (the update feed) is kept;
    - the release just before it is kept (the rollback target); it is dropped only after the newer one has
      run clean about a week on the Yoga (-NewerRanClean);
    - the final release of each EARLIER major is kept (1.x once 2.0 ships);
    - a release candidate is kept only while it is newer than every final release; older ones go;
    - the "models" release, drafts and any tag this rule cannot read are always kept. Git tags are never touched.
  Nothing is deleted here: the plan only lists (release.ps1 -Prune -Delete does the deleting, after the user's OK).
#>

function ConvertTo-HvVersion([string]$Tag) {
    # v1.0, v1.0.1, v0.5.0-rc.64
    if ($Tag -notmatch '^v(\d+)\.(\d+)(?:\.(\d+))?(?:-rc\.(\d+))?$') { return $null }
    $patch = if ($Matches[3]) { [int]$Matches[3] } else { 0 }
    $pre = if ($Matches[4]) { [int]$Matches[4] } else { $null }
    $rank = if ($null -eq $pre) { 999999 } else { $pre }
    [pscustomobject]@{
        Tag = $Tag; Major = [int]$Matches[1]; Minor = [int]$Matches[2]; Patch = $patch; Pre = $pre
        # sortable as text: a final release sorts after its own candidates
        Key = '{0:D4}.{1:D4}.{2:D4}.{3:D6}' -f [int]$Matches[1], [int]$Matches[2], $patch, $rank
    }
}

<#
  $Releases: objects with tagName, isPrerelease, isLatest, isDraft (gh release list --json).
  $NewerRanClean: the newest release has run clean about a week on the Yoga (the user's word), so the release just
  before it can go. Default $false: it is kept.
  Returns one object per release: Tag, Keep (bool), Why (plain words), in newest-first order. Nothing is deleted
  here: the plan only lists.
#>
function Get-HvKeepPlan($Releases, [bool]$NewerRanClean = $false) {
    $rows = @()
    $parsed = @()
    foreach ($r in $Releases) {
        $v = ConvertTo-HvVersion $r.tagName
        if ($r.isDraft) { $rows += [pscustomobject]@{ Tag = $r.tagName; Keep = $true; Why = 'a draft'; Key = 'zzzz' }; continue }
        if ($r.tagName -eq 'models') { $rows += [pscustomobject]@{ Tag = $r.tagName; Keep = $true; Why = 'the models release (never deleted)'; Key = 'zzzz' }; continue }
        if (-not $v) { $rows += [pscustomobject]@{ Tag = $r.tagName; Keep = $true; Why = 'not a version tag this rule reads'; Key = 'zzzz' }; continue }
        $parsed += [pscustomobject]@{ V = $v; Pre = [bool]$r.isPrerelease -or ($null -ne $v.Pre); Latest = [bool]$r.isLatest }
    }
    $finals = @($parsed | Where-Object { -not $_.Pre } | Sort-Object { $_.V.Key } -Descending)
    if ($finals.Count -eq 0) {
        foreach ($p in $parsed) { $rows += [pscustomobject]@{ Tag = $p.V.Tag; Keep = $true; Why = 'no final release yet'; Key = $p.V.Key } }
        return @($rows | Sort-Object Key -Descending | Select-Object Tag, Keep, Why)
    }
    # the Latest release: the one GitHub marks, else the newest final
    $latest = ($finals | Where-Object Latest | Select-Object -First 1)
    if (-not $latest) { $latest = $finals[0] }
    $latestTag = $latest.V.Tag
    # the rollback target: the final release just before the Latest
    $previous = @($finals | Where-Object { $_.V.Key -lt $latest.V.Key } | Select-Object -First 1)
    $currentMajor = $latest.V.Major
    foreach ($p in $parsed) {
        $v = $p.V
        $keep = $false
        if ($p.Pre) {
            if ($v.Key -gt $finals[0].V.Key) { $keep = $true; $why = 'the candidate for the next release' }
            else { $why = "a release candidate, replaced by $($finals[0].V.Tag)" }
        } elseif ($v.Key -gt $latest.V.Key) {
            $keep = $true; $why = "newer than the Latest release ($latestTag)"
        } elseif ($v.Tag -eq $latestTag) {
            $keep = $true; $why = 'the Latest release (the update feed)'
        } elseif ($previous.Count -eq 1 -and $v.Tag -eq $previous[0].V.Tag -and -not $NewerRanClean) {
            $keep = $true; $why = "the release just before $latestTag (the rollback target, kept until $latestTag has run clean about a week on the Yoga)"
        } elseif ($v.Major -lt $currentMajor) {
            $top = ($finals | Where-Object { $_.V.Major -eq $v.Major } | Select-Object -First 1).V
            if ($top.Tag -eq $v.Tag) { $keep = $true; $why = "the final release of the earlier major $($v.Major)" }
            else { $why = "replaced by $($top.Tag), the final release of major $($v.Major)" }
        } else {
            $why = "older than $latestTag"
        }
        if ($p.Latest -and -not $keep) { $keep = $true; $why = 'marked Latest on GitHub (the update feed)' }
        $rows += [pscustomobject]@{ Tag = $v.Tag; Keep = $keep; Why = $why; Key = $v.Key }
    }
    @($rows | Sort-Object Key -Descending | Select-Object Tag, Keep, Why)
}

# The dry run's list, as written to the plan file and compared before deleting.
function Format-HvDeleteList($Plan) {
    @($Plan | Where-Object { -not $_.Keep } | ForEach-Object { "delete $($_.Tag)" })
}
