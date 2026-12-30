!ifndef MUELLE_PRIVACY_PAGE_INCLUDED
!define MUELLE_PRIVACY_PAGE_INCLUDED
!include nsDialogs.nsh

Var MuellePrivacyCheckbox

LangString MuellePrivacyTitle 1033 "Privacy"
LangString MuellePrivacyTitle 2052 "隐私设置"
LangString MuellePrivacyTitle 1034 "Privacidad"
LangString MuellePrivacyTitle 1036 "Confidentialité"
LangString MuellePrivacySubtitle 1033 "Optional connections and your preferences"
LangString MuellePrivacySubtitle 2052 "选择是否启用联网功能"
LangString MuellePrivacySubtitle 1034 "Conexiones opcionales y tus preferencias"
LangString MuellePrivacySubtitle 1036 "Connexions facultatives et préférences"
LangString MuellePrivacyBody 1033 "MAC-Flavor Windows has no analytics or telemetry. Updates contact GitHub. AI usage reads client credentials locally and authenticates only with its provider.$\r$\n$\r$\nWeather is enabled by default and needs a city or Windows location permission. Approximate coordinates go to Open-Meteo, or MET Norway as a backup; city lookup may use BigDataCloud. Selected wallpapers download from GitHub. These services see your IP.$\r$\n$\r$\nPreferences and caches stay on your PC. Optional connections can be disabled in Settings. Updates preserve existing choices."
LangString MuellePrivacyBody 2052 "MAC-Flavor Windows 不收集使用统计。更新检查会连接 GitHub。AI 额度从本机读取客户端凭据，向对应服务查询。$\r$\n$\r$\n天气默认开启，需指定城市或授权 Windows 定位。大致坐标会发送给 Open-Meteo 或备用服务 MET Norway。城市查询可能使用 BigDataCloud。所选壁纸从 GitHub 下载。联网服务可以看到你的 IP。$\r$\n$\r$\n设置和缓存保存在本机。你可以在设置中关闭这些功能，升级时会保留已有选择。"
LangString MuellePrivacyBody 1034 "MAC-Flavor Windows no tiene analítica ni telemetría. Las actualizaciones consultan GitHub. El uso de IA lee credenciales locales y se autentica solo con su proveedor.$\r$\n$\r$\nEl clima está activo por defecto y necesita una ciudad o permiso de ubicación de Windows. Envía coordenadas aproximadas a Open-Meteo, o MET Norway como respaldo; buscar la ciudad puede usar BigDataCloud. Los fondos elegidos se descargan de GitHub. Estos servicios reciben tu IP.$\r$\n$\r$\nAjustes y cachés quedan en tu PC. Puedes desactivar estas conexiones en Ajustes. Las actualizaciones conservan tus preferencias."
LangString MuellePrivacyBody 1036 "MAC-Flavor Windows n'a ni analyse ni télémétrie. Les mises à jour consultent GitHub. L'usage IA lit les identifiants locaux et s'authentifie uniquement auprès du fournisseur concerné.$\r$\n$\r$\nLa météo est activée par défaut et nécessite une ville ou l'autorisation de localisation Windows. Les coordonnées approximatives vont à Open-Meteo, ou MET Norway en secours ; la ville peut être recherchée via BigDataCloud. Les fonds choisis viennent de GitHub. Ces services voient votre IP.$\r$\n$\r$\nRéglages et caches restent sur votre PC. Ces connexions se désactivent dans Paramètres. Les choix existants sont conservés."
LangString MuellePrivacyLink 1033 "Full privacy policy and service policies"
LangString MuellePrivacyLink 2052 "查看完整隐私说明和相关服务政策"
LangString MuellePrivacyLink 1034 "Política completa y políticas de los servicios"
LangString MuellePrivacyLink 1036 "Politique complète et politiques des services"
LangString MuellePrivacyOfflineLabel 1033 "Disable update checks, AI usage and weather on first launch"
LangString MuellePrivacyOfflineLabel 2052 "首次启动时关闭更新检查、AI 额度和天气"
LangString MuellePrivacyOfflineLabel 1034 "Desactivar consultas de actualizaciones, uso de IA y clima al iniciar"
LangString MuellePrivacyOfflineLabel 1036 "Désactiver les recherches de mises à jour, l'usage IA et la météo au démarrage"
LangString MuellePrivacyExisting 1033 "An existing configuration was found. Change these choices in Settings."
LangString MuellePrivacyExisting 2052 "已找到现有配置。可在应用的设置中调整这些选项。"
LangString MuellePrivacyExisting 1034 "Ya existe una configuración. Cambia estas opciones desde Ajustes."
LangString MuellePrivacyExisting 1036 "Une configuration existe déjà. Modifiez ces choix dans Paramètres."

Function MuellePrivacyPage
  IfSilent 0 +2
    Abort
  ${If} $PassiveMode = 1
  ${OrIf} $UpdateMode = 1
    Abort
  ${EndIf}
  !insertmacro MUI_HEADER_TEXT "$(MuellePrivacyTitle)" "$(MuellePrivacySubtitle)"
  nsDialogs::Create 1018
  Pop $R0
  ${If} $R0 == error
    Abort
  ${EndIf}
  ${NSD_CreateLabel} 0 0 100% 58% "$(MuellePrivacyBody)"
  Pop $R0
  ${NSD_CreateLink} 0 62% 100% 8% "$(MuellePrivacyLink)"
  Pop $R0
  ${NSD_OnClick} $R0 MuelleOpenPrivacyPolicy
  ${NSD_CreateCheckbox} 0 74% 100% 12% "$(MuellePrivacyOfflineLabel)"
  Pop $MuellePrivacyCheckbox
  ${If} ${FileExists} "$APPDATA\Muelle\config.json"
    EnableWindow $MuellePrivacyCheckbox 0
    ${NSD_CreateLabel} 0 87% 100% 12% "$(MuellePrivacyExisting)"
    Pop $R0
  ${ElseIf} $MuellePrivacyOffline = 1
    ${NSD_SetState} $MuellePrivacyCheckbox ${BST_CHECKED}
  ${EndIf}
  nsDialogs::Show
FunctionEnd

Function MuellePrivacyLeave
  ${NSD_GetState} $MuellePrivacyCheckbox $MuellePrivacyOffline
FunctionEnd

Function MuelleOpenPrivacyPolicy
  Pop $R0
  ExecShell "open" "https://github.com/Dy1an-Zou/MAC-Flavor-Windows/blob/flavor-mac/docs/flavor-mac/PRIVACY.md"
FunctionEnd
!endif
