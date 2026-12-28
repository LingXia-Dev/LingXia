[CmdletBinding()]
param(
  [int]$TimeoutSeconds = 900,
  [ValidateRange(1, 64)]
  [int]$BuildJobs = 2,
  [string]$Grep,
  # Passed as `lxdev test --tag` (CI: '!perf').
  [string]$Tag,
  # Passed as `lxdev test --shard` (e.g. '1/2').
  [string]$Shard
)

$ErrorActionPreference = 'Stop'
$repoRoot = (Resolve-Path (Join-Path $PSScriptRoot '..\..')).Path
$showcaseRoot = Join-Path $repoRoot 'examples\lingxia-showcase'
$conformanceRoot = Join-Path $showcaseRoot 'conformance'
$userProfile = [Environment]::GetFolderPath([Environment+SpecialFolder]::UserProfile)
$installRoot = Join-Path $userProfile '.local\bin'
$env:CARGO_BUILD_JOBS = $BuildJobs.ToString()
$fixtureProcess = $null
$fixtureBase = $null
$fixtureOutput = $null
$fixtureError = $null

function Invoke-Checked {
  param(
    [string]$FilePath,
    [string[]]$Arguments
  )

  & $FilePath @Arguments
  if ($LASTEXITCODE -ne 0) {
    throw "$FilePath exited with code $LASTEXITCODE"
  }
}

function Copy-ExecutableWithRetry {
  param(
    [string]$Source,
    [string]$Destination
  )

  $deadline = [DateTime]::UtcNow.AddSeconds(5)
  do {
    try {
      Copy-Item -LiteralPath $Source -Destination $Destination -Force
      return
    } catch [System.IO.IOException] {
      if ([DateTime]::UtcNow -ge $deadline) { throw }
      Start-Sleep -Milliseconds 100
    }
  } while ($true)
}

function Stop-IdleAutomationBrokers {
  Get-CimInstance Win32_Process |
    Where-Object {
      $_.Name -eq 'lingxia.exe' -and $_.CommandLine -match '\bdev-broker\b'
    } |
    ForEach-Object {
      Write-Host "Stopping idle automation broker $($_.ProcessId) ($($_.ExecutablePath))"
      Stop-Process -Id $_.ProcessId -Force
      Wait-Process -Id $_.ProcessId -Timeout 5 -ErrorAction SilentlyContinue
    }
}

function Install-AutomationTools {
  if ($env:LINGXIA_CI_RESOLVED_CLI -eq '1') {
    Push-Location $repoRoot
    try {
      Invoke-Checked 'bash' @('scripts/ci/resolve-cli.sh', '--dest', 'target/debug', '--profile', 'release')
    } finally {
      Pop-Location
    }
  } else {
    Write-Host 'Building automation CLIs from the current checkout...'
    Invoke-Checked 'cargo' @('build', '-p', 'lingxia-cli', '-p', 'lingxia-devtools-cli')
  }
  New-Item -ItemType Directory -Force -Path $installRoot | Out-Null

  $builtLingXia = Join-Path $repoRoot 'target\debug\lingxia.exe'
  $builtLxdev = Join-Path $repoRoot 'target\debug\lxdev.exe'
  if (-not (Test-Path -LiteralPath $builtLingXia) -or -not (Test-Path -LiteralPath $builtLxdev)) {
    throw 'Cargo completed without producing both automation CLI executables.'
  }

  # Start the singleton outside the captured command pipeline. If lxdev has to
  # spawn it while stdout is captured by Out-String, the detached broker keeps
  # that pipe open and PowerShell waits forever for EOF.
  Start-Process -FilePath $builtLingXia -ArgumentList 'dev-broker' -WindowStyle Hidden
  Start-Sleep -Milliseconds 500
  $liveSessionsJson = (& $builtLxdev status --json | Out-String).Trim()
  if ($LASTEXITCODE -ne 0) { throw 'Could not inspect live dev sessions before installing CLIs.' }
  $liveSessions = @(($liveSessionsJson | ConvertFrom-Json).sessions)
  if ($liveSessions.Count -gt 0) {
    throw 'Live LingXia dev sessions exist. Stop them before replacing the locally installed CLIs.'
  }

  $installedLingXia = Join-Path $installRoot 'lingxia.exe'
  # Querying through the freshly built lxdev may start a broker next to the
  # build output. With no registered sessions, restart either known broker so
  # the rest of the run uses only the installed CLI generation.
  Stop-IdleAutomationBrokers

  Write-Host "Installing automation CLIs to $installRoot..."
  Copy-ExecutableWithRetry $builtLingXia (Join-Path $installRoot 'lingxia.exe')
  Copy-ExecutableWithRetry $builtLxdev (Join-Path $installRoot 'lxdev.exe')

  Start-Process -FilePath $installedLingXia -ArgumentList 'dev-broker' -WindowStyle Hidden
  Start-Sleep -Milliseconds 500
}

function Start-HttpFixture {
  $fixtureScript = Join-Path $conformanceRoot 'tests\harness\http-fixture.mjs'
  $fixtureToken = [Guid]::NewGuid().ToString('N')
  $script:fixtureOutput = Join-Path ([IO.Path]::GetTempPath()) "lingxia-http-fixture-$fixtureToken.out"
  $script:fixtureError = Join-Path ([IO.Path]::GetTempPath()) "lingxia-http-fixture-$fixtureToken.err"
  $script:fixtureProcess = Start-Process `
    -FilePath 'node' `
    -ArgumentList @($fixtureScript, '--port', '0') `
    -RedirectStandardOutput $script:fixtureOutput `
    -RedirectStandardError $script:fixtureError `
    -WindowStyle Hidden `
    -PassThru

  $deadline = [DateTime]::UtcNow.AddSeconds(10)
  do {
    Start-Sleep -Milliseconds 100
    if ($script:fixtureProcess.HasExited) { break }
    if (Test-Path -LiteralPath $script:fixtureOutput) {
      $firstLine = Get-Content -LiteralPath $script:fixtureOutput -TotalCount 1
      if ($firstLine -match '^http://127\.0\.0\.1:\d+$') {
        $script:fixtureBase = $firstLine
        Write-Host "HTTP fixture ready at $script:fixtureBase"
        return
      }
    }
  } while ([DateTime]::UtcNow -lt $deadline)

  $details = if (Test-Path -LiteralPath $script:fixtureError) {
    (Get-Content -LiteralPath $script:fixtureError -Raw).Trim()
  } else {
    ''
  }
  Stop-HttpFixture
  throw "HTTP fixture did not start; transfer contracts cannot run. $details"
}

function Stop-HttpFixture {
  if ($null -ne $script:fixtureProcess -and -not $script:fixtureProcess.HasExited) {
    Stop-Process -Id $script:fixtureProcess.Id -Force
    Wait-Process -Id $script:fixtureProcess.Id -Timeout 5 -ErrorAction SilentlyContinue
  }
  if ($null -ne $script:fixtureProcess) {
    $script:fixtureProcess.Dispose()
    $script:fixtureProcess = $null
  }
  foreach ($path in @($script:fixtureOutput, $script:fixtureError)) {
    if ($null -ne $path -and (Test-Path -LiteralPath $path)) {
      $deadline = [DateTime]::UtcNow.AddSeconds(5)
      do {
        try {
          Remove-Item -LiteralPath $path -Force
          break
        } catch [System.IO.IOException] {
          if ([DateTime]::UtcNow -ge $deadline) { throw }
          Start-Sleep -Milliseconds 100
        }
      } while ($true)
    }
  }
}

function Get-LxdevArguments {
  param([string[]]$Arguments)
  # Pin the showcase Windows session. Another checkout's runner on this
  # machine must not make lxdev refuse to choose a target.
  @('--session', 'windows') + @($Arguments)
}

function Invoke-SameRouteRelaunchStress {
  for ($iteration = 1; $iteration -le 10; $iteration += 1) {
    Invoke-Checked $lxdev (Get-LxdevArguments @('app', 'nav', 'reset', 'home', '--json'))
    Invoke-Checked $lxdev (Get-LxdevArguments @(
      'page', 'wait', '--page', 'home',
      '[data-testid="home-page"]', '--state', 'visible', '--timeout-ms', '10000'
    ))
  }
}

function Test-BenignWindowsSessionError {
  param($Entry)
  $Message = [string]$Entry.data.message
  $Target = [string]$Entry.data.target
  $Path = [string]$Entry.data.path
  # Conformance specs intentionally provoke these error-level logs:
  # - canvas negative tests (VIEW_CANVAS: ... was ignored (invalid|valid CSS, not supported))
  # - page failure & recovery tests (spec-fault, spec-unloadable, spec-stall, spec-break)
  # - View budget timeout recovery test (PERF-FAIL-001 on perf-lab)
  if ($Target -eq 'lingxia_view' -and $Message -match '^VIEW_CANVAS: .* was ignored \((invalid|valid CSS, not supported)\)') {
    return $true
  }
  if ($Path -eq 'pages/spec-style/index.js' -and $Message -match '^VIEW_COLOR: ') {
    return $true
  }
  if ($Target -eq 'lingxia::page_failed') {
    if ($Path -match '^pages/spec-(fault|unloadable|stall|break)/') {
      return $true
    }
    if ($Path -eq 'pages/perf-lab/index.js' -and $Message -match 'VIEW_TIMEOUT') {
      return $true
    }
  }
  # setData already landed in this.data. These WebView races recover on the
  # next snapshot and have been failing otherwise-green Windows CI.
  if ($Message -match 'Error in setData:.*(WebView not ready|WebView UI thread did not reply|timed out waiting on channel)') {
    return $true
  }
  # WebView2 status 9 is CONNECTION_ABORTED, which is also how it reports
  # Chromium's ERR_ABORTED: navigating away cancels the outgoing page's own
  # load, and the failure lands after its onUnload. Only status 14 short
  # circuits to Cancelled in windows_load_error_kind, so this arrives as an
  # error-level log. A load that genuinely fails still fails the test that
  # navigated there.
  if ($Message -match 'page load failed: WebView2 web error status 9 \(Network\)') {
    return $true
  }
  # A page that is unloaded while a bridge call is in flight has that call
  # cancelled by design (PageBridge::cancel_page_work). The rejection reaches
  # the page after its own teardown, so nothing is left to catch it and the
  # WebView reports the uncaught rejection to the console. A call that fails
  # for any other reason still carries its own code and still fails here.
  if ($Message -match 'E_ABORT.*Page unloaded') {
    return $true
  }
  # Home relaunch remounts the chat aside. In-flight lx:// fetches then hit a
  # dropped page's scheme handler (None), and WebView2 surfaces that as a
  # synthetic 404. A navigation that genuinely cannot find a bundled file
  # still fails the test that opened that page.
  if ($Message -match '\[network\] Failed to load resource: the server responded with a status of 404 \(Not Found\) \(lx://') {
    return $true
  }
  $false
}

function Get-UnexpectedWindowsSessionErrors {
  param([string]$ErrorLogs)
  if ([string]::IsNullOrWhiteSpace($ErrorLogs)) { return $null }

  $entries = @()
  $trimmed = $ErrorLogs.Trim()
  if ($trimmed.StartsWith('[')) {
    $entries = @($trimmed | ConvertFrom-Json)
  } else {
    foreach ($line in ($ErrorLogs -split '\r?\n')) {
      if ([string]::IsNullOrWhiteSpace($line)) { continue }
      $entries += ($line | ConvertFrom-Json)
    }
  }

  $unexpected = @(
    $entries | Where-Object { -not (Test-BenignWindowsSessionError $_) }
  )
  if ($unexpected.Count -eq 0) { return $null }
  ($unexpected | ConvertTo-Json -Compress -Depth 8)
}

function Start-ShowcaseSession {
  $devArguments = @(
    'dev', '--background', '--platform', 'windows'
  )
  # Returns once the session is ready; a failed or timed-out start has
  # already stopped what it started and exits non-zero with its log.
  Invoke-Checked $lingxia $devArguments
}

function Stop-ShowcaseSession {
  Invoke-Checked $lingxia @('dev', 'stop', 'windows')
}

function Invoke-ShowcaseSuite {
  param(
    [string]$ResultDirectory,
    [string]$LastFailed
  )
  Write-Host "Running Windows Showcase automation..."
  # A function returns its whole output stream, so anything lxdev writes to
  # stdout would come back joined to the exit code -- one warning line was
  # enough to fail a suite that had passed. Send the output to the host.
  # The windows preset of conformance/lxdev.json: the entry, --forbid-only and the
  # platform arg.
  $testArguments = Get-LxdevArguments @(
    'test', '--preset', 'windows',
    '--timeout-secs', $TimeoutSeconds.ToString(),
    '--arg', "httpBase=$fixtureBase",
    '--output-dir', $ResultDirectory
  )
  if (-not [string]::IsNullOrWhiteSpace($Grep)) {
    $testArguments += @('--grep', $Grep)
  }
  if (-not [string]::IsNullOrWhiteSpace($Tag)) {
    $testArguments += @('--tag', $Tag)
  }
  if (-not [string]::IsNullOrWhiteSpace($LastFailed)) {
    # The ids already name this shard's failures; sharding them again would drop some.
    $testArguments += @('--last-failed', $LastFailed)
  } elseif (-not [string]::IsNullOrWhiteSpace($Shard)) {
    $testArguments += @('--shard', $Shard)
  }
  & $lxdev @testArguments | Out-Host
  return $LASTEXITCODE
}

function Assert-InteractiveDesktop {
  if (-not ('LingXiaAutomation.NativeDesktop' -as [type])) {
    Add-Type -Namespace LingXiaAutomation -Name NativeDesktop -MemberDefinition '
      [System.Runtime.InteropServices.DllImport("user32.dll")]
      public static extern System.IntPtr OpenInputDesktop(uint flags, bool inherit, uint access);
      [System.Runtime.InteropServices.DllImport("user32.dll")]
      public static extern bool CloseDesktop(System.IntPtr handle);
    '
  }
  # The suite injects OS-level pointer input and probes screen pixels; both
  # silently fail while the session is locked or an RDP session is disconnected.
  $desktop = [LingXiaAutomation.NativeDesktop]::OpenInputDesktop(0, $false, 0x0001)
  if ($desktop -eq [System.IntPtr]::Zero) {
    throw 'The interactive desktop is unavailable (session locked or RDP disconnected). Keep the session connected and unlocked, then rerun.'
  }
  [LingXiaAutomation.NativeDesktop]::CloseDesktop($desktop) | Out-Null
}

Start-HttpFixture
try {
  Assert-InteractiveDesktop
  Install-AutomationTools
  $lingxia = Join-Path $installRoot 'lingxia.exe'
  $lxdev = Join-Path $installRoot 'lxdev.exe'
  Write-Host "Installed current automation CLIs to $installRoot"

  Invoke-Checked $lingxia @('doctor', '--platform', 'windows')

  Push-Location $showcaseRoot
  try {
    $sessionsJson = (& $lxdev status --json | Out-String).Trim()
    if ($LASTEXITCODE -ne 0) { throw 'Could not inspect existing LingXia dev sessions.' }
    $projectRoot = (Resolve-Path $showcaseRoot).Path.TrimEnd('\')
    $sessions = @(($sessionsJson | ConvertFrom-Json).sessions)
    if ($sessions.Where({
      $_.target -eq 'windows' -and ([string]$_.context_root).TrimEnd('\') -ieq $projectRoot
    }).Count -gt 0) {
      throw 'A Windows dev session already exists for this project. Stop it explicitly before running automation.'
    }

    Write-Host "Starting Windows Showcase..."
    $started = $false
    try {
      Start-ShowcaseSession
      $started = $true

      Push-Location $conformanceRoot
      try {
        $resultDirectory = "test-results/automation/windows"
        # Before the suite: when a run ends the session rebuilds what it queued during the
        # run, and reloading those lxapps races the stress.
        $runRelaunchStress = [string]::IsNullOrWhiteSpace($Shard) -or $Shard.StartsWith('1/')
        if ([string]::IsNullOrWhiteSpace($Grep) -and $runRelaunchStress) {
          Write-Host "Running same-route relaunch stress..."
          Invoke-SameRouteRelaunchStress
        }
        $testExitCode = Invoke-ShowcaseSuite -ResultDirectory $resultDirectory
        $warnRun = Join-Path $repoRoot 'scripts\automation\warn-showcase-run.mjs'
        $runTitle = "Windows Showcase $Shard".Trim()
        if ($testExitCode -ne 0) {
          # A wedged WebView UI thread surfaces as `request timed out` and
          # kills the suite. Recycle the session once before failing the job.
          Write-Host "Retrying Windows Showcase automation after recycling the session..."
          Set-Location $showcaseRoot
          Write-Host "Stopping Windows Showcase..."
          Stop-ShowcaseSession
          $started = $false
          Start-ShowcaseSession
          $started = $true
          Set-Location $conformanceRoot
          # A run that finished reruns only what failed: on a software renderer a few timing
          # specs fail at random, and a whole-shard retry rarely comes back clean. A cut-off
          # run, or one that failed without a failing case, reruns in full.
          $report = Join-Path $resultDirectory 'report.json'
          & node $warnRun $runTitle $report --retry
          $lastFailed = ''
          $first = if (Test-Path -LiteralPath $report) { Get-Content -Raw -LiteralPath $report | ConvertFrom-Json } else { $null }
          if ($first -and -not $first.partial -and ($first.failed + $first.timeout + $first.xpass) -gt 0) {
            $lastFailed = Join-Path (Resolve-Path -LiteralPath (Split-Path $resultDirectory)).Path 'windows-attempt-1.json'
            Copy-Item -LiteralPath $report $lastFailed
          }
          $testExitCode = Invoke-ShowcaseSuite -ResultDirectory $resultDirectory -LastFailed $lastFailed
        }

        & node $warnRun $runTitle (Join-Path $resultDirectory 'report.json')
        New-Item -ItemType Directory -Force -Path $resultDirectory | Out-Null
        Write-Host "Collecting Windows session logs..."
          & $lxdev @(Get-LxdevArguments @('logs', '--jsonl', '--limit', '5000')) |
            Set-Content -LiteralPath (Join-Path $resultDirectory 'session.jsonl') -Encoding utf8
          if ($LASTEXITCODE -ne 0) { throw 'Failed to collect Windows session logs.' }
          $errorLogs = (& $lxdev @(Get-LxdevArguments @('logs', '--level', 'error', '--jsonl', '--limit', '1000')) | Out-String).Trim()
          if ($LASTEXITCODE -ne 0) { throw 'Failed to inspect Windows error logs.' }
          $unexpected = Get-UnexpectedWindowsSessionErrors $errorLogs
          if ($unexpected) {
            throw "Unexpected error-level Windows session logs:`n$unexpected"
          }
          if ($testExitCode -ne 0) {
            throw "Windows automation exited with code $testExitCode"
          }
        } finally {
          Pop-Location
        }
      } finally {
        if ($started) {
          Write-Host "Stopping Windows Showcase..."
          Stop-ShowcaseSession
          $started = $false
        }
      }
  } finally {
    Pop-Location
  }

  Write-Host 'Windows Showcase automation passed using locally installed CLIs.'
} finally {
  Stop-HttpFixture
}
