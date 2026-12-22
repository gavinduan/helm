; Helm 安装包 —— NSIS 3 + Modern UI 2，直接由 build-installer.mjs 调 makensis 编译。
;
; 为什么不用 tauri build 自带的 NSIS 打包：它的模板依赖 nsis_tauri_utils.dll，
; 这个 DLL（nsis_tauri_utils-v0.6.1.zip）在本机被 Windows Defender 判为威胁并当场隔离
; （ThreatID 2147927547），打包器下完包就失败。这里的脚本只用 NSIS 3 自带的插件
; （nsExec / System / FileFunc），不碰那个 DLL，也能装出同样的东西。
;
; 由 build-installer.mjs 传入的宏：
;   VERSION     版本号，如 0.37.0
;   ARCH_TAG    PE 架构：arm64 / x64
;   APP_EXE     release 目录下 helm.exe 的绝对路径
;   OUT_FILE    生成的安装包绝对路径
;   ICON_FILE   icons\icon.ico 的绝对路径
;   ART_DIR     installer 目录（header.bmp / welcome.bmp 在这里）

Unicode true
ManifestDPIAware true
SetCompressor /SOLID lzma
RequestExecutionLevel user
BrandingText "Helm v${VERSION} · 个人 PC 控制中心"

!define PRODUCT "Helm"
!define IDENTIFIER "app.helm.desktop"
!define UNINST_KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\${IDENTIFIER}"
!define INST_KEY "Software\Helm\Installer"

!include "MUI2.nsh"
!include "LogicLib.nsh"
!include "FileFunc.nsh"

Name "${PRODUCT}"
Caption "安装 Helm v${VERSION}"
Icon "${ICON_FILE}"
OutFile "${OUT_FILE}"
InstallDir "$LOCALAPPDATA\Programs\Helm"
InstallDirRegKey HKCU "${INST_KEY}" "InstallDir"
ShowInstDetails show
ShowUninstDetails show
VIProductVersion "${VERSION}.0"
VIAddVersionKey /LANG=2052 "ProductName" "Helm"
VIAddVersionKey /LANG=2052 "ProductVersion" "${VERSION}"
VIAddVersionKey /LANG=2052 "FileVersion" "${VERSION}"
VIAddVersionKey /LANG=2052 "FileDescription" "Helm 安装程序"
VIAddVersionKey /LANG=2052 "CompanyName" "Helm"
VIAddVersionKey /LANG=2052 "LegalCopyright" "Helm"
VIAddVersionKey /LANG=2052 "OriginalFilename" "Helm_${VERSION}_${ARCH_TAG}-setup.exe"

; ---------- 界面 ----------
!define MUI_ABORTWARNING
!define MUI_ICON "${ICON_FILE}"
!define MUI_UNICON "${ICON_FILE}"
!define MUI_HEADERIMAGE
!define MUI_HEADERIMAGE_BITMAP "${ART_DIR}\header.bmp"
!define MUI_WELCOMEFINISHPAGE_BITMAP "${ART_DIR}\welcome.bmp"
!define MUI_UNWELCOMEFINISHPAGE_BITMAP "${ART_DIR}\welcome.bmp"

!define MUI_WELCOMEPAGE_TITLE "欢迎安装 Helm"
!define MUI_WELCOMEPAGE_TEXT "Helm 是你的个人 PC 控制中心：开机第一屏、速记、待办、速达、日历、剪贴板与 Agent 都在这里。$\r$\n$\r$\n这是 v${VERSION}（Windows ${ARCH_TAG} 预览版）。$\r$\n$\r$\n安装只需要当前用户权限，几分钟就好。"
!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES

!define MUI_FINISHPAGE_TITLE "Helm 已经装好"
!define MUI_FINISHPAGE_TEXT "Helm v${VERSION} 已安装到：$\r$\n$INSTDIR$\r$\n$\r$\n第一次启动会跑一遍引导；你的笔记、待办和设置都存在 %APPDATA%\\Helm，卸载时不会动它们。"
!define MUI_FINISHPAGE_RUN "$INSTDIR\helm.exe"
!define MUI_FINISHPAGE_RUN_TEXT "现在启动 Helm"
!insertmacro MUI_PAGE_FINISH

!define MUI_UNCONFIRMPAGE_TEXT_TOP "卸载 Helm v${VERSION}"
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES

!insertmacro MUI_LANGUAGE "SimpChinese"
!insertmacro MUI_LANGUAGE "English"

; ---------- 工具 ----------
; 正在运行的 Helm 会锁住 helm.exe：先礼貌地让它退出，等一会儿还在就强制结束。
; 走 cmd.exe 的 taskkill（系统自带），不依赖第三方插件。
!macro StopHelm
  nsExec::ExecToStack 'cmd.exe /c taskkill /IM helm.exe /T >NUL 2>&1'
  Pop $0
  Pop $1
  Sleep 900
  nsExec::ExecToStack 'cmd.exe /c taskkill /IM helm.exe /F /T >NUL 2>&1'
  Pop $0
  Pop $1
  Sleep 500
!macroend

; ---------- 安装 ----------
Section "Helm" SecMain
  SectionIn RO
  DetailPrint "正在关闭正在运行的 Helm…"
  !insertmacro StopHelm

  SetOutPath "$INSTDIR"
  SetOverwrite on
  File /oname=helm.exe "${APP_EXE}"

  WriteUninstaller "$INSTDIR\uninstall.exe"

  ; 开始菜单快捷方式（当前用户）
  SetShellVarContext current
  CreateDirectory "$SMPROGRAMS"
  CreateShortcut "$SMPROGRAMS\Helm.lnk" "$INSTDIR\helm.exe" "" "$INSTDIR\helm.exe" 0 SW_SHOWNORMAL "" "Helm · 个人 PC 控制中心"

  ; 卸载程序在「设置 · 应用」里显示的信息
  WriteRegStr HKCU "${UNINST_KEY}" "DisplayName" "Helm"
  WriteRegStr HKCU "${UNINST_KEY}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${UNINST_KEY}" "Publisher" "Helm"
  WriteRegStr HKCU "${UNINST_KEY}" "DisplayIcon" "$INSTDIR\helm.exe,0"
  WriteRegStr HKCU "${UNINST_KEY}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${UNINST_KEY}" "UninstallString" '"$INSTDIR\uninstall.exe"'
  WriteRegStr HKCU "${UNINST_KEY}" "QuietUninstallString" '"$INSTDIR\uninstall.exe" /S'
  WriteRegDWORD HKCU "${UNINST_KEY}" "NoModify" 1
  WriteRegDWORD HKCU "${UNINST_KEY}" "NoRepair" 1
  WriteRegStr HKCU "${UNINST_KEY}" "Comments" "Helm 个人 PC 控制中心 · Windows ${ARCH_TAG}"

  ; 记住安装目录，下次升级默认装回原处
  WriteRegStr HKCU "${INST_KEY}" "InstallDir" "$INSTDIR"

  ; 占用大小（KB）——GetSize 单位 K，只统计有内容的文件
  ${GetSize} "$INSTDIR" "/S=0K /G=0" $0 $1 $2
  WriteRegDWORD HKCU "${UNINST_KEY}" "EstimatedSize" "$0"
SectionEnd

; ---------- 卸载 ----------
Function un.onInit
  ; 以报名为准：卸载器被移动过也能找到安装目录
  ReadRegStr $0 HKCU "${INST_KEY}" "InstallDir"
  ${If} $0 != ""
    StrCpy $INSTDIR $0
  ${EndIf}
FunctionEnd

Section "Uninstall"
  DetailPrint "正在关闭正在运行的 Helm…"
  !insertmacro StopHelm

  SetShellVarContext current
  Delete "$SMPROGRAMS\Helm.lnk"

  ; 只删程序本体；%APPDATA%\Helm 里的数据库、回收站、导出文件都留着。
  Delete "$INSTDIR\helm.exe"
  Delete "$INSTDIR\uninstall.exe"
  RMDir "$INSTDIR"

  ; 如果开机启动指向的是这份安装，一并清掉；指向别处（比如开发目录）的别动。
  ReadRegStr $0 HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "Helm"
  ${If} $0 == '"$INSTDIR\helm.exe"'
    DeleteRegValue HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "Helm"
    DetailPrint "已移除开机启动项"
  ${EndIf}

  DeleteRegKey HKCU "${UNINST_KEY}"
  DeleteRegKey HKCU "${INST_KEY}"
  DetailPrint "程序已移除；你的数据还在 %APPDATA%\\Helm。"
SectionEnd
