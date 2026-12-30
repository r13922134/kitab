# SPDX-License-Identifier: AGPL-3.0-or-later
# Every file given must carry an Authenticode signature. A release signature
# must also be trusted by Windows; a test one (-AllowUntrusted) never is, but
# the file must still match it.
param([Parameter(Mandatory)][string[]]$Files, [switch]$AllowUntrusted)
$bad = 0
foreach ($f in $Files) {
    $s = Get-AuthenticodeSignature -LiteralPath $f
    $signed = $null -ne $s.SignerCertificate -and $s.Status -notin 'NotSigned', 'HashMismatch'
    $ok = $signed -and ($AllowUntrusted -or $s.Status -eq 'Valid')
    "{0}  {1}  {2}  {3}" -f $(if ($ok) { 'ok ' } else { 'BAD' }), $f, $s.Status, $s.SignerCertificate.Subject
    if (-not $ok) { $bad++ }
}
exit $bad
