@echo off
rem Runs once as SYSTEM during setup: network driver, SSH server, firewall rule. ASCII only.
call :main > "%SystemRoot%\Temp\janus-specialize.log" 2>&1
exit /b 0

:main
rem No BitLocker: this disk image is thrown away on every reset.
reg add HKLM\SYSTEM\CurrentControlSet\Control\BitLocker /v PreventDeviceEncryption /t REG_DWORD /d 1 /f
rem The virtual clock is UTC, whatever time zone the Mac is in.
reg add HKLM\SYSTEM\CurrentControlSet\Control\TimeZoneInformation /v RealTimeIsUniversal /t REG_DWORD /d 1 /f
pnputil /add-driver "%~dp0netkvm\*.inf" /install
msiexec /i "%~dp0openssh.msi" /qn /norestart
mkdir "%ProgramData%\ssh\keys"
copy /y "%~dp0sshd_config" "%ProgramData%\ssh\sshd_config"
copy /y "%~dp0id.pub" "%ProgramData%\ssh\keys\vmadmin"
icacls "%ProgramData%\ssh\keys" /inheritance:r /grant "*S-1-5-18:(OI)(CI)F" "*S-1-5-32-544:(OI)(CI)F"
icacls "%ProgramData%\ssh\keys\vmadmin" /reset
netsh advfirewall firewall add rule name="Janus SSH" dir=in action=allow protocol=TCP localport=22
sc config sshd start= auto
net stop sshd
net start sshd
exit /b 0
