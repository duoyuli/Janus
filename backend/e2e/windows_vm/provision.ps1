# 装好 Windows 后由 winvm.py 以管理员身份跑一次；标准输入两行：普通用户的密码、管理员的新密码。
$ErrorActionPreference = 'Stop'
$password = [Console]::In.ReadLine()
$adminPassword = [Console]::In.ReadLine()
$user = 'tester'

# 普通用户：只在 Users 组里。
$secure = ConvertTo-SecureString $password -AsPlainText -Force
if (-not (Get-LocalUser $user -ErrorAction SilentlyContinue)) {
    New-LocalUser $user -Password $secure -PasswordNeverExpires -AccountNeverExpires | Out-Null
    Add-LocalGroupMember -SID 'S-1-5-32-545' -Member $user
}
Set-LocalUser $user -Password $secure
# 换掉应答文件里的一次性密码。
Set-LocalUser vmadmin -Password (ConvertTo-SecureString $adminPassword -AsPlainText -Force) -PasswordNeverExpires $true
Copy-Item C:\ProgramData\ssh\keys\vmadmin "C:\ProgramData\ssh\keys\$user"

# 开机自动登录普通用户。密码存成 LSA 机密，不以明文写进注册表。
Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
public static class Lsa {
    [StructLayout(LayoutKind.Sequential)] struct Str { public ushort Length, Max; public IntPtr Buffer; }
    [StructLayout(LayoutKind.Sequential)] struct Attr { public int Length; public IntPtr Root, Name; public uint Flags; public IntPtr Sd, Qos; }
    [DllImport("advapi32")] static extern uint LsaOpenPolicy(IntPtr system, ref Attr attr, uint access, out IntPtr policy);
    [DllImport("advapi32")] static extern uint LsaStorePrivateData(IntPtr policy, ref Str key, ref Str data);
    [DllImport("advapi32")] static extern uint LsaClose(IntPtr policy);
    static Str Make(string s) { return new Str { Length = (ushort)(s.Length * 2), Max = (ushort)(s.Length * 2 + 2), Buffer = Marshal.StringToHGlobalUni(s) }; }
    public static void Store(string key, string value) {
        var attr = new Attr(); IntPtr policy;
        uint code = LsaOpenPolicy(IntPtr.Zero, ref attr, 0x20, out policy);
        if (code != 0) throw new Exception("LsaOpenPolicy " + code.ToString("x"));
        Str k = Make(key), v = Make(value);
        code = LsaStorePrivateData(policy, ref k, ref v);
        LsaClose(policy);
        if (code != 0) throw new Exception("LsaStorePrivateData " + code.ToString("x"));
    }
}
'@
[Lsa]::Store('DefaultPassword', $password)
$winlogon = 'HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion\Winlogon'
Set-ItemProperty $winlogon AutoAdminLogon '1'
Set-ItemProperty $winlogon DefaultUserName $user
Set-ItemProperty $winlogon DefaultDomainName $env:COMPUTERNAME
Remove-ItemProperty $winlogon DefaultPassword -ErrorAction SilentlyContinue

# 首次登录不问隐私设置；不自动更新，免得空闲时占 CPU、每次还原后又重下一遍。
function Policy($key, $name, $value) {
    New-Item $key -Force | Out-Null
    Set-ItemProperty $key $name $value -Type DWord
}
Policy 'HKLM:\SOFTWARE\Policies\Microsoft\Windows\OOBE' DisablePrivacyExperience 1
Policy 'HKLM:\SOFTWARE\Policies\Microsoft\Windows\WindowsUpdate\AU' NoAutoUpdate 1

# 不睡眠、不关屏、不留休眠文件。
powercfg /hibernate off
powercfg /change standby-timeout-ac 0
powercfg /change monitor-timeout-ac 0

# 显卡驱动：没有它画面最高 1024×768。
pnputil /add-driver C:\Windows\Temp\viogpudo\viogpudo.inf /install | Out-Null
# 259：重跑时驱动已经在了。
if ($LASTEXITCODE -notin 0, 259) { throw "viogpudo: $LASTEXITCODE" }
Remove-Item C:\Windows\Temp\viogpudo -Recurse -Force

$git = Start-Process C:\Windows\Temp\git.exe '/VERYSILENT /NORESTART /SUPPRESSMSGBOXES /SP-' -Wait -PassThru
if ($git.ExitCode) { throw "Git setup: $($git.ExitCode)" }
Remove-Item C:\Windows\Temp\git.exe

# 安装程序留下的应答文件。
Remove-Item C:\Windows\Panther\unattend*.xml, C:\Windows\Panther\Unattend\*.xml, C:\Windows\System32\Sysprep\unattend.xml -ErrorAction SilentlyContinue
Write-Output 'provisioned'
