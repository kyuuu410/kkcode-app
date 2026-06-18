param(
	[Parameter(ValueFromRemainingArguments = $true)]
	[string[]] $OpenPaths
)

$ErrorActionPreference = 'Stop'

$root = Split-Path -Parent $MyInvocation.MyCommand.Path
$exe = Join-Path $root '.build\electron\KKcode.exe'

if (-not (Test-Path -LiteralPath $exe)) {
	Write-Error "KKcode 실행 파일을 찾을 수 없습니다: $exe"
	exit 1
}

$env:NODE_ENV = 'development'
$env:VSCODE_DEV = '1'
$env:VSCODE_CLI = '1'
$env:ELECTRON_ENABLE_LOGGING = '0'
$env:ELECTRON_ENABLE_STACK_DUMPING = '0'

$userDataDir = Join-Path $env:APPDATA 'KKcode'
if (-not (Test-Path -LiteralPath $userDataDir)) {
	New-Item -ItemType Directory -Path $userDataDir | Out-Null
}

$logDir = Join-Path $userDataDir 'logs'
if (-not (Test-Path -LiteralPath $logDir)) {
	New-Item -ItemType Directory -Path $logDir | Out-Null
}

$argvHomes = @(
	$userDataDir,
	(Join-Path $env:USERPROFILE '.kkcode-ide'),
	(Join-Path $env:USERPROFILE '.kkcode-ide-dev')
)

foreach ($argvHome in $argvHomes) {
	if (-not (Test-Path -LiteralPath $argvHome)) {
		New-Item -ItemType Directory -Path $argvHome | Out-Null
	}

	$argvPath = Join-Path $argvHome 'argv.json'
	$argvJson = @'
{
	"locale": "ko"
}
'@
	[System.IO.File]::WriteAllText($argvPath, $argvJson, [System.Text.UTF8Encoding]::new($false))
}

$settingsDir = Join-Path $userDataDir 'User'
if (-not (Test-Path -LiteralPath $settingsDir)) {
	New-Item -ItemType Directory -Path $settingsDir | Out-Null
}

$settingsPath = Join-Path $settingsDir 'settings.json'
$settings = [ordered]@{}
if (Test-Path -LiteralPath $settingsPath) {
	try {
		$existingSettings = Get-Content -Raw -Encoding UTF8 $settingsPath | ConvertFrom-Json
		foreach ($property in $existingSettings.PSObject.Properties) {
			$settings[$property.Name] = $property.Value
		}
	} catch {
		$backupPath = "$settingsPath.bak"
		Copy-Item -LiteralPath $settingsPath -Destination $backupPath -Force
	}
}

$settings['security.workspace.trust.enabled'] = $false
$settings['security.workspace.trust.startupPrompt'] = 'never'
$settings['security.workspace.trust.untrustedFiles'] = 'open'
$settings['security.workspace.trust.emptyWindow'] = $false

$settingsJson = $settings | ConvertTo-Json -Depth 20
[System.IO.File]::WriteAllText($settingsPath, $settingsJson, [System.Text.UTF8Encoding]::new($false))

Get-Process -Name 'KKcode', 'Code - OSS' -ErrorAction SilentlyContinue |
	Where-Object { $_.Path -like "$root*" } |
	Stop-Process -Force

$coreRoot = Join-Path (Split-Path -Parent $root) 'kkcode-core'
$coreExe = Join-Path $coreRoot 'target\debug\kkcode-core-host.exe'
$coreProcess = Get-Process -Name 'kkcode-core-host' -ErrorAction SilentlyContinue |
	Where-Object { $_.Path -eq $coreExe } |
	Select-Object -First 1
$coreStartedByLauncher = $false

if (-not $coreProcess) {
	$coreOutLog = Join-Path $logDir 'kkcode-core-host.out.log'
	$coreErrLog = Join-Path $logDir 'kkcode-core-host.err.log'
	$env:KKCODE_CORE_HOST_PORT = '47851'

	if (Test-Path -LiteralPath $coreExe) {
		$coreProcess = Start-Process -FilePath $coreExe `
			-ArgumentList @('serve') `
			-WorkingDirectory $coreRoot `
			-WindowStyle Hidden `
			-RedirectStandardOutput $coreOutLog `
			-RedirectStandardError $coreErrLog `
			-PassThru
		$coreStartedByLauncher = $true
	} else {
		$cargo = Get-Command cargo.exe -ErrorAction SilentlyContinue
		if ($cargo) {
			$coreProcess = Start-Process -FilePath $cargo.Source `
				-ArgumentList @('run', '--bin', 'kkcode-core-host', '--quiet', '--', 'serve') `
				-WorkingDirectory $coreRoot `
				-WindowStyle Hidden `
				-RedirectStandardOutput $coreOutLog `
				-RedirectStandardError $coreErrLog `
				-PassThru
			$coreStartedByLauncher = $true
		}
	}
}

$arguments = @(
	$root,
	'--locale=ko',
	"--user-data-dir=$userDataDir",
	'--disable-extension=vscode.vscode-api-tests',
	'--disable-extension=GitHub.copilot-chat',
	'--disable-extension=GitHub.copilot'
)

foreach ($openPath in $OpenPaths) {
	if (-not [string]::IsNullOrWhiteSpace($openPath)) {
		$arguments += $openPath
	}
}

$appProcess = Start-Process -FilePath $exe -WorkingDirectory $root -ArgumentList $arguments -PassThru

try {
	$appProcess.WaitForExit()
} finally {
	if ($coreStartedByLauncher -and $coreProcess -and -not $coreProcess.HasExited) {
		Stop-Process -Id $coreProcess.Id -Force -ErrorAction SilentlyContinue
	}
}
