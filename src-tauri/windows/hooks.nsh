; O serviço da tela de login fica em Arquivos de Programas e só sai com um administrador. Numa
; atualização, ele fica como está.
!macro NSIS_HOOK_PREUNINSTALL
  ${If} $UpdateMode <> 1
  ${AndIf} ${FileExists} "$PROGRAMFILES64\Sync System Guard\sync-guard.exe"
    ExecShellWait "runas" "$INSTDIR\sync-system.exe" "--guard-remove"
  ${EndIf}
!macroend
