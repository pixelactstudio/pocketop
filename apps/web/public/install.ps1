# Installs Pocketop on Windows, or upgrades it. In PowerShell as administrator:
#
#   irm https://pocketop.damnlabs.com/install.ps1 | iex
#
# With options:
#
#   & ([scriptblock]::Create((irm https://pocketop.damnlabs.com/install.ps1))) -Nightly
#
#   -Nightly  the newest build of main instead of the latest release
#   -Cli      only the program, for you alone. No agent, no administrator
#   -From     another address of the files, for tests
#
# Source: https://github.com/pixelactstudio/pocketop
param([switch]$Nightly, [switch]$Cli, [string]$From)

# In a block of its own, so that nothing of this stays in the session.
& {
    $ErrorActionPreference = 'Stop'
    # It makes downloads in Windows PowerShell many times slower.
    $ProgressPreference = 'SilentlyContinue'
    [Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12

    $releases = 'https://github.com/pixelactstudio/pocketop/releases'
    # Not from the environment, which programs without the rights of an administrator can change.
    $from = if ($From) { $From } elseif ($Nightly) { "$releases/download/nightly" } else { "$releases/latest/download" }

    $user = [Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()
    if (-not $Cli -and -not $user.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)) {
        throw 'Installing the agent needs an administrator. Open PowerShell with "Run as administrator" and try again. With -Cli, you get the program without the agent.'
    }

    $directory = Join-Path ([IO.Path]::GetTempPath()) "pocketop-$([Guid]::NewGuid())"
    New-Item -ItemType Directory $directory | Out-Null
    try {
        $sums = Join-Path $directory 'SHA256SUMS'
        Invoke-WebRequest -UseBasicParsing "$from/SHA256SUMS" -OutFile $sums
        $hashes = @{}
        foreach ($line in Get-Content $sums) {
            $hash, $file = $line -split '\s+\*?', 2
            $hashes[$file] = $hash
        }

        # A 32-bit PowerShell only says in the second one what the machine is.
        $processor = if ($env:PROCESSOR_ARCHITEW6432) { $env:PROCESSOR_ARCHITEW6432 } else { $env:PROCESSOR_ARCHITECTURE }
        $name = 'pocketop-aarch64-pc-windows-msvc'
        # Windows on ARM also runs the other one, and not every release has both.
        if ($processor -ne 'ARM64' -or -not $hashes["$name.zip"]) { $name = 'pocketop-x86_64-pc-windows-msvc' }

        Write-Host "Downloading $name"
        $archive = Join-Path $directory "$name.zip"
        Invoke-WebRequest -UseBasicParsing "$from/$name.zip" -OutFile $archive
        if ((Get-FileHash $archive -Algorithm SHA256).Hash -ne $hashes["$name.zip"]) {
            throw 'The checksum of the download is wrong. Nothing was installed.'
        }
        Expand-Archive $archive $directory
        $program = Join-Path $directory "$name\pocketop.exe"

        if ($Cli) {
            $target = Join-Path $env:LOCALAPPDATA 'Programs\pocketop'
            New-Item -ItemType Directory -Force $target | Out-Null
            Copy-Item -Force $program $target
            Write-Host "Installed in $target. Run: & '$target\pocketop.exe'"
        }
        else {
            & $program install
            if ($LASTEXITCODE -ne 0) { throw 'pocketop install did not succeed. See above.' }
            Write-Host 'Do you use Claude Code, Codex or another AI agent? One line lets it look things up here:'
            Write-Host 'https://pocketop.damnlabs.com/docs/ai-agents'
        }
    }
    finally {
        Remove-Item -Recurse -Force $directory
    }
}
