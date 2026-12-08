<#
.SYNOPSIS
    Build, package (.deb), and deploy CPZ Cat (KuroCat 2D + BLE HID Keyboard)
    from Windows directly onto the Cardputer Zero (HIBIKI).

.DESCRIPTION
    1. Validates local Python scripts and refreshes KuroCat icons (100x100 & 256x256).
    2. Syncs cpzcat Rust source, cpzbtkbd.py, icon-100.png, and packaging/make_package.py
       to ~/cpzcat on the device.
    3. Compiles ARM64 cpzcat (unless -SkipBuild) and builds ~/cpzcat_1.0.0_arm64.deb.
    4. Pulls cpzcat_1.0.0_arm64.deb back to the repository root.
    5. Installs the .deb with sudo -S (reading password silently from ..\.device_pass
       or $env:SUDO_PASS; password is never echoed or placed on remote command lines),
       which also removes the legacy btkbd.desktop / btkbd.png entry.
    6. Restarts APPLaunch.service so the new CPZ Cat icon appears immediately.
#>
param(
    [string]$Dev = "cpz",
    [string]$Version = "1.3.1",
    [switch]$SkipBuild,
    [switch]$NoInstall,
    [switch]$NoRestartLauncher
)

$ErrorActionPreference = "Stop"

$Dir = Split-Path -Parent $MyInvocation.MyCommand.Path
$RepoRoot = Split-Path -Parent $Dir
$DebName = "cpzcat_${Version}_arm64.deb"

Write-Host "== 1/5 Local syntax & icon check =="
python -m py_compile "$Dir\cpzbtkbd.py" "$Dir\mkicon.py" "$Dir\packaging\make_package.py"
if ($LASTEXITCODE -ne 0) { throw "py_compile failed" }

if (-not (Test-Path "$Dir\icon-100.png") -or
    (Get-Item "$Dir\mkicon.py").LastWriteTime -gt (Get-Item "$Dir\icon-100.png").LastWriteTime) {
    python "$Dir\mkicon.py"
    if ($LASTEXITCODE -ne 0) { throw "mkicon.py failed" }
}

Write-Host "== 2/5 Sync sources to ${Dev}:~/cpzcat =="
ssh $Dev "mkdir -p ~/cpzcat/src ~/cpzcat/packaging"
if ($LASTEXITCODE -ne 0) { throw "ssh mkdir failed" }

scp -q `
    "$Dir\cpzcat\Cargo.toml" `
    "$Dir\cpzcat\build.rs" `
    "$Dir\cpzbtkbd.py" `
    "$Dir\icon-100.png" `
    "${Dev}:~/cpzcat/"
if ($LASTEXITCODE -ne 0) { throw "scp root files failed" }

scp -q `
    "$Dir\cpzcat\src\main.rs" `
    "$Dir\cpzcat\src\audio.rs" `
    "$Dir\cpzcat\src\typing_sounds.bin" `
    "$Dir\cpzcat\src\cat2d.rs" `
    "$Dir\cpzcat\src\cat3d.rs" `
    "$Dir\cpzcat\src\hud.rs" `
    "$Dir\cpzcat\src\hw.rs" `
    "$Dir\cpzcat\src\skin.rs" `
    "${Dev}:~/cpzcat/src/"
if ($LASTEXITCODE -ne 0) { throw "scp src files failed" }

scp -q "$Dir\packaging\make_package.py" "${Dev}:~/cpzcat/packaging/make_package.py"
if ($LASTEXITCODE -ne 0) { throw "scp make_package.py failed" }

Write-Host "== 3/5 Build ARM64 binary & package $DebName on $Dev =="
$buildStep = if ($SkipBuild) {
    "echo 'Skipping cargo build (-SkipBuild)'"
} else {
    "cd ~/cpzcat && ~/.cargo/bin/cargo build --release --offline"
}

$remoteBuild = @"
set -euo pipefail
$buildStep
python3 ~/cpzcat/packaging/make_package.py \
    --version $Version \
    --bin ~/cpzcat/target/release/cpzcat \
    --btkbd ~/cpzcat/cpzbtkbd.py \
    --icon ~/cpzcat/icon-100.png \
    --out ~/$DebName
dpkg-deb -I ~/$DebName | grep -E 'Package:|Version:|Architecture:'
dpkg-deb -c ~/$DebName
"@ -replace "`r`n", "`n"

$remoteBuild | ssh -T $Dev "tr -d '\r' | bash -s"
if ($LASTEXITCODE -ne 0) { throw "Remote build/package failed" }

scp -q "${Dev}:~/$DebName" "$RepoRoot\$DebName"
if ($LASTEXITCODE -ne 0) { throw "scp .deb back failed" }
$debInfo = Get-Item "$RepoRoot\$DebName"
Write-Host ("Pulled {0} ({1:N0} bytes)" -f $debInfo.FullName, $debInfo.Length)

if ($NoInstall) {
    Write-Host "== Skipped install (-NoInstall) =="
    exit 0
}

Write-Host "== 4/5 Install $DebName on $Dev =="
$PassFile = Join-Path $RepoRoot ".device_pass"
$SudoPass = $env:SUDO_PASS
if ([string]::IsNullOrEmpty($SudoPass) -and (Test-Path $PassFile)) {
    $SudoPass = (Get-Content -Raw -Encoding UTF8 -Path $PassFile).Trim().TrimStart([char]0xFEFF)
}

# Stop running instances cleanly (owned by pi, no sudo needed)
ssh -T $Dev "pkill -TERM -f cpzbtkbd.py 2>/dev/null || true; pkill -TERM -x cpzcat 2>/dev/null || true; sleep 0.3" | Out-Null

if (-not [string]::IsNullOrEmpty($SudoPass)) {
    # Feed password strictly via raw LF stdin to sudo -S -p "" (no CRLF, never on CLI)
    $psi = [System.Diagnostics.ProcessStartInfo]::new("ssh")
    if ($null -ne $psi.ArgumentList) {
        $psi.ArgumentList.Add("-T")
        $psi.ArgumentList.Add($Dev)
        $psi.ArgumentList.Add("sudo -S -p '' dpkg -i /home/pi/$DebName")
    } else {
        $psi.Arguments = "-T $Dev `"sudo -S -p '' dpkg -i /home/pi/$DebName`""
    }
    $psi.UseShellExecute = $false
    $psi.RedirectStandardInput = $true
    $psi.RedirectStandardOutput = $true
    $psi.RedirectStandardError = $true
    $proc = [System.Diagnostics.Process]::Start($psi)
    $outTask = $proc.StandardOutput.ReadToEndAsync()
    $errTask = $proc.StandardError.ReadToEndAsync()
    $pwBytes = [System.Text.Encoding]::UTF8.GetBytes("$SudoPass`n")
    $proc.StandardInput.BaseStream.Write($pwBytes, 0, $pwBytes.Length)
    $proc.StandardInput.BaseStream.Flush()
    $proc.StandardInput.Close()
    $proc.WaitForExit()
    $stdout = $outTask.GetAwaiter().GetResult()
    $stderr = $errTask.GetAwaiter().GetResult()
    if ($stdout) { Write-Host $stdout.TrimEnd() }
    if ($stderr) { Write-Host $stderr.TrimEnd() }
    if ($proc.ExitCode -ne 0) { throw "sudo dpkg -i failed (exit $($proc.ExitCode))" }
} else {
    ssh -T $Dev "sudo -n dpkg -i /home/pi/$DebName"
    if ($LASTEXITCODE -ne 0) {
        throw "sudo needs a password: set SUDO_PASS or create $PassFile"
    }
}

Write-Host "== 5/5 Restart APPLaunch & verify =="
if (-not $NoRestartLauncher) {
    ssh -T $Dev "systemctl --user restart APPLaunch.service && systemctl --user is-active APPLaunch.service"
    if ($LASTEXITCODE -ne 0) { Write-Warning "APPLaunch.service restart returned non-zero" }
}

$verifyScript = @"
set -e
echo "--- dpkg status ---"
dpkg -s cpzcat | grep -E 'Package:|Status:|Version:|Architecture:'
echo "--- installed files ---"
ls -lh /usr/share/APPLaunch/bin/cpzcat /usr/share/APPLaunch/bin/cpzbtkbd /usr/share/APPLaunch/lib/cpzcat/cpzbtkbd.py \
       /usr/share/APPLaunch/applications/cpzcat.desktop \
       /usr/share/APPLaunch/share/images/cpzcat.png
echo "--- legacy btkbd check ---"
if [ -e /usr/share/APPLaunch/applications/btkbd.desktop ] || [ -e /usr/share/APPLaunch/share/images/btkbd.png ]; then
    echo "ERROR: legacy btkbd files still exist" >&2
    exit 1
else
    echo "OK: legacy btkbd.desktop / btkbd.png removed"
fi
md5sum /usr/share/APPLaunch/lib/cpzcat/cpzbtkbd.py /usr/share/APPLaunch/bin/cpzcat
"@ -replace "`r`n", "`n"

$verifyScript | ssh -T $Dev "tr -d '\r' | bash -s"
if ($LASTEXITCODE -ne 0) { throw "Verification failed" }

Write-Host "Done! Open 'CPZ Cat' from the Cardputer Zero launcher."
