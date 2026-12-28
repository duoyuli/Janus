# 在副本里装编译和测试 Janus 要的工具，由 janus_tests.py 以管理员身份跑一次。安装程序已经放在 C:\dev\downloads，SHA-256 在本机核对过。
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
$dev = 'C:\dev'
$from = "$dev\downloads"

function Run($program, $arguments, $accepted = @(0)) {
    $done = Start-Process $program $arguments -Wait -PassThru
    if ($done.ExitCode -notin $accepted) { throw "$program：$($done.ExitCode)" }
}

# 和 GitHub 的机器一样：普通用户能建符号链接，路径不受 260 个字符限制。
$unlock = 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\AppModelUnlock'
New-Item $unlock -Force | Out-Null
Set-ItemProperty $unlock AllowDevelopmentWithoutDevLicense 1 -Type DWord
Set-ItemProperty HKLM:\SYSTEM\CurrentControlSet\Control\FileSystem LongPathsEnabled 1 -Type DWord
# 编译时每个文件都扫一遍会慢很多。
Add-MpPreference -ExclusionPath $dev, C:\janus-run

# C 和 C++ 的编译器：Arm 的给构建脚本，x64 的给 Janus 自己。内容由微软的安装程序下载，它自己核对签名。
$signed = Get-AuthenticodeSignature "$from\vs_BuildTools.exe"
if ($signed.Status -ne 'Valid' -or $signed.SignerCertificate.Subject -notmatch 'O=Microsoft Corporation') { throw 'vs_BuildTools.exe 的签名不对' }
# 3010：装好了，要重启。
Run "$from\vs_BuildTools.exe" '--quiet --wait --norestart --nocache --add Microsoft.VisualStudio.Component.VC.Tools.x86.x64 --add Microsoft.VisualStudio.Component.VC.Tools.ARM64 --add Microsoft.VisualStudio.Component.Windows11SDK.26100' @(0, 3010)

Run "$from\python.exe" "/quiet InstallAllUsers=1 TargetDir=$dev\python Include_launcher=0 Include_test=0 Include_doc=0 Shortcuts=0"
foreach ($name in 'node', 'dotnet', 'pwsh') {
    New-Item "$dev\$name" -ItemType Directory -Force | Out-Null
    tar -xf "$from\$name.zip" -C "$dev\$name" $(if ($name -eq 'node') { '--strip-components=1' })
    if ($LASTEXITCODE) { throw "解不开 $name.zip" }
}

$machine = @{
    RUSTUP_HOME = "$dev\rustup"; CARGO_HOME = "$dev\cargo"; NUGET_PACKAGES = "$dev\nuget"; DOTNET_ROOT = "$dev\dotnet"
    DOTNET_NOLOGO = '1'; DOTNET_CLI_TELEMETRY_OPTOUT = '1'
}
foreach ($name in $machine.Keys) {
    [Environment]::SetEnvironmentVariable($name, $machine[$name], 'Machine')
    Set-Item "env:$name" $machine[$name]
}
$path = [Environment]::GetEnvironmentVariable('Path', 'Machine')
[Environment]::SetEnvironmentVariable('Path', "$dev\python;$dev\cargo\bin;$dev\dotnet;$dev\node;$dev\pwsh;$path", 'Machine')
Run "$from\rustup-init.exe" '-y --no-modify-path --default-toolchain none --default-host aarch64-pc-windows-msvc'

& 'C:\Program Files\Git\cmd\git.exe' config --system core.autocrlf false
& 'C:\Program Files\Git\cmd\git.exe' config --system core.longpaths true
New-Item C:\janus-run -ItemType Directory -Force | Out-Null
# 测试由普通用户跑，它要能往这两个目录里写。
icacls $dev /grant 'tester:(OI)(CI)M' /T /Q | Out-Null
if ($LASTEXITCODE) { throw 'icacls' }
icacls C:\janus-run /grant 'tester:(OI)(CI)M' /T /Q | Out-Null
if ($LASTEXITCODE) { throw 'icacls' }
Remove-Item $from -Recurse -Force
Write-Output 'tools-ready'
