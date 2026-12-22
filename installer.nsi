# -*- coding: utf-8 -*-
Unicode true
Name "VT Audio Check"
Icon "assets\branding\app.ico"
UninstallIcon "assets\branding\app.ico"
OutFile "dist\VT-Audio-Check-0.6.0-Setup.exe"
InstallDir "$LOCALAPPDATA\Programs\VT Audio Check"
RequestExecutionLevel user
SetCompressor /SOLID lzma
SetCompressorDictSize 64
SetFont "Segoe UI" 9
!include "MUI2.nsh"
!include "nsDialogs.nsh"
!include "LogicLib.nsh"
Var FinishDialog
Var StartShortcut
Var DesktopShortcut
Var LaunchApp
Var ChoiceLaunch
Var OpenGuide
Var ChoiceStart
Var ChoiceDesktop
Var ChoiceGuide
!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_LICENSE "dist\portable\LICENSE"
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
Page custom CompletionPage CompletionLeave
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "English"
VIProductVersion "0.6.0.0"
VIAddVersionKey /LANG=1033 "ProductName" "VT Audio Check"
VIAddVersionKey /LANG=1033 "FileDescription" "VT Audio Check per-user installer"
VIAddVersionKey /LANG=1033 "FileVersion" "0.6.0"
VIAddVersionKey /LANG=1033 "LegalCopyright" "Copyright (c) 2026 Vong Tình Tán Nhân (VPP Đặng Ngoan)"

Function CompletionPage
  !insertmacro MUI_HEADER_TEXT "Cài đặt hoàn tất" "Chọn lối tắt, mở hướng dẫn hoặc khởi động ứng dụng."
  nsDialogs::Create 1018
  Pop $FinishDialog
  ${If} $FinishDialog == error
    Abort
  ${EndIf}
  ${NSD_CreateLabel} 0 0 100% 30u "VT Audio Check đã được cài đặt. Bấm Hoàn tất để áp dụng các lựa chọn bên dưới."
  Pop $0
  ${NSD_CreateCheckbox} 0 28u 100% 16u "Tạo lối tắt trong Start Menu"
  Pop $StartShortcut
  ${NSD_Check} $StartShortcut
  ${NSD_CreateCheckbox} 0 48u 100% 16u "Tạo lối tắt trên Desktop"
  Pop $DesktopShortcut
  ${NSD_CreateCheckbox} 0 68u 100% 16u "Mở hướng dẫn và giới thiệu"
  Pop $OpenGuide
  ${NSD_Check} $OpenGuide
  ${NSD_CreateCheckbox} 0 88u 100% 16u "Khởi động VT Audio Check ngay"
  Pop $LaunchApp
  ${NSD_Check} $LaunchApp
  ${NSD_CreateLabel} 0 110u 100% 24u "Viết bởi Vong Tình Tán Nhân (VPP Đặng Ngoan)$\r$\nhttp://vppdangngoan.shop"
  Pop $0
  GetDlgItem $0 $HWNDPARENT 1
  SendMessage $0 ${WM_SETTEXT} 0 "STR:Hoàn tất"
  nsDialogs::Show
FunctionEnd

Function CompletionLeave
  SetShellVarContext current
  ${NSD_GetState} $StartShortcut $ChoiceStart
  ${NSD_GetState} $DesktopShortcut $ChoiceDesktop
  ${NSD_GetState} $OpenGuide $ChoiceGuide
  ${NSD_GetState} $LaunchApp $ChoiceLaunch
  ${If} $ChoiceStart == ${BST_CHECKED}
    CreateDirectory "$SMPROGRAMS\VT Audio Check"
    CreateShortcut "$SMPROGRAMS\VT Audio Check\VT Audio Check.lnk" "$INSTDIR\VT Audio Check.exe"
    CreateShortcut "$SMPROGRAMS\VT Audio Check\Hướng dẫn.lnk" "$INSTDIR\HUONG_DAN.html"
    CreateShortcut "$SMPROGRAMS\VT Audio Check\Uninstall.lnk" "$INSTDIR\Uninstall.exe"
  ${EndIf}
  ${If} $ChoiceDesktop == ${BST_CHECKED}
    CreateShortcut "$DESKTOP\VT Audio Check.lnk" "$INSTDIR\VT Audio Check.exe"
  ${EndIf}
  ${If} $ChoiceGuide == ${BST_CHECKED}
    ExecShell "open" "$INSTDIR\HUONG_DAN.html"
  ${EndIf}
  ${If} $ChoiceLaunch == ${BST_CHECKED}
    ExecShell "open" "$INSTDIR\VT Audio Check.exe"
  ${EndIf}
FunctionEnd

Section "Application"
  SetOutPath "$INSTDIR"
  File /r /x data "dist\portable\*"
  Delete "$INSTDIR\portable-mode"
  FileOpen $0 "$INSTDIR\vt-audio-install.marker" w
  FileWrite $0 "VT_AUDIO_CHECK_MANAGED_INSTALL_0_2"
  FileClose $0
  WriteUninstaller "$INSTDIR\Uninstall.exe"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\VT Audio Check" "DisplayName" "VT Audio Check"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\VT Audio Check" "DisplayVersion" "0.6.0"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\VT Audio Check" "Publisher" "Vong Tình Tán Nhân (VPP Đặng Ngoan)"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\VT Audio Check" "URLInfoAbout" "http://vppdangngoan.shop"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\VT Audio Check" "UninstallString" '"$INSTDIR\Uninstall.exe"'
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\VT Audio Check" "InstallLocation" "$INSTDIR"
  WriteRegDWORD HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\VT Audio Check" "NoModify" 1
  WriteRegDWORD HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\VT Audio Check" "NoRepair" 1
SectionEnd

Section "Uninstall"
  IfFileExists "$INSTDIR\vt-audio-install.marker" 0 unsafe
  ; Only remove named application artifacts. Preserve user data and unknown files.
  Delete "$INSTDIR\VT Audio Check.exe"
  Delete "$INSTDIR\vt-audio-check-cli.exe"
  Delete "$INSTDIR\tools\ffmpeg.exe"
  Delete "$INSTDIR\tools\ffprobe.exe"
  Delete "$INSTDIR\tools\LICENSE-FFmpeg.txt"
  RMDir "$INSTDIR\tools"
  Delete "$INSTDIR\HUONG_DAN.html"
  Delete "$INSTDIR\README.md"
  Delete "$INSTDIR\LICENSE"
  Delete "$INSTDIR\THIRD_PARTY_NOTICES.md"
  Delete "$INSTDIR\VERIFICATION.md"
  Delete "$INSTDIR\dependency-inventory.json"
  Delete "$INSTDIR\checksums.json"
  !include "dist\uninstall-licenses.nsh"
  Delete "$INSTDIR\vt-audio-install.marker"
  Delete "$INSTDIR\Uninstall.exe"
  Delete "$SMPROGRAMS\VT Audio Check\VT Audio Check.lnk"
  Delete "$DESKTOP\VT Audio Check.lnk"
  Delete "$SMPROGRAMS\VT Audio Check\Hướng dẫn.lnk"
  Delete "$SMPROGRAMS\VT Audio Check\Uninstall.lnk"
  RMDir "$SMPROGRAMS\VT Audio Check"
  RMDir "$INSTDIR"
  ; Optional Explorer context menu added from Settings
  DeleteRegKey HKCU "Software\Classes\SystemFileAssociations\.wav\shell\VTAudioCheck"
  DeleteRegKey HKCU "Software\Classes\SystemFileAssociations\.w64\shell\VTAudioCheck"
  DeleteRegKey HKCU "Software\Classes\SystemFileAssociations\.flac\shell\VTAudioCheck"
  DeleteRegKey HKCU "Software\Classes\SystemFileAssociations\.mp3\shell\VTAudioCheck"
  DeleteRegKey HKCU "Software\Classes\SystemFileAssociations\.mp2\shell\VTAudioCheck"
  DeleteRegKey HKCU "Software\Classes\SystemFileAssociations\.m4a\shell\VTAudioCheck"
  DeleteRegKey HKCU "Software\Classes\SystemFileAssociations\.aac\shell\VTAudioCheck"
  DeleteRegKey HKCU "Software\Classes\SystemFileAssociations\.ogg\shell\VTAudioCheck"
  DeleteRegKey HKCU "Software\Classes\SystemFileAssociations\.oga\shell\VTAudioCheck"
  DeleteRegKey HKCU "Software\Classes\SystemFileAssociations\.opus\shell\VTAudioCheck"
  DeleteRegKey HKCU "Software\Classes\SystemFileAssociations\.aiff\shell\VTAudioCheck"
  DeleteRegKey HKCU "Software\Classes\SystemFileAssociations\.aif\shell\VTAudioCheck"
  DeleteRegKey HKCU "Software\Classes\SystemFileAssociations\.ape\shell\VTAudioCheck"
  DeleteRegKey HKCU "Software\Classes\SystemFileAssociations\.dsf\shell\VTAudioCheck"
  DeleteRegKey HKCU "Software\Classes\SystemFileAssociations\.dff\shell\VTAudioCheck"
  DeleteRegKey HKCU "Software\Classes\SystemFileAssociations\.wv\shell\VTAudioCheck"
  DeleteRegKey HKCU "Software\Classes\SystemFileAssociations\.tta\shell\VTAudioCheck"
  DeleteRegKey HKCU "Software\Classes\SystemFileAssociations\.tak\shell\VTAudioCheck"
  DeleteRegKey HKCU "Software\Classes\SystemFileAssociations\.wma\shell\VTAudioCheck"
  DeleteRegKey HKCU "Software\Classes\SystemFileAssociations\.mka\shell\VTAudioCheck"
  DeleteRegKey HKCU "Software\Classes\SystemFileAssociations\.caf\shell\VTAudioCheck"
  DeleteRegKey HKCU "Software\Classes\SystemFileAssociations\.ac3\shell\VTAudioCheck"
  DeleteRegKey HKCU "Software\Classes\Directory\shell\VTAudioCheck"
  DeleteRegKey HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\VT Audio Check"
  Goto done
  unsafe:
    MessageBox MB_OK "Installation marker missing. No files were removed."
  done:
SectionEnd
